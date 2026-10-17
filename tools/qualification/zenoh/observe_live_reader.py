"""Linux-only live SHM view qualification in a disposable IPC namespace."""

import argparse
import json
import re
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

from observe_orphans import require_empty, run_cleanup, snapshot
from run_pair import PairFailure


def bounded_log(path):
    with path.open("rb") as stream:
        data = stream.read(16385)
    if len(data) > 16384:
        raise PairFailure("reader evidence exceeded log capacity")
    return data.decode()


def identities(observation):
    return {(item["name"], item["device"], item["inode"])
            for item in observation["objects"]}


def pressure_evidence(text):
    exhausted = re.findall(r"^pressure reader_held=true exhausted=true retained=(\d+) max_alloc_us=(\d+)$", text, re.MULTILINE)
    recovered = re.findall(r"^pressure recovered=true safe_gc=true recovery_us=(\d+)$", text, re.MULTILINE)
    if len(exhausted) != 1 or len(recovered) != 1:
        raise PairFailure("native allocator pressure/recovery evidence missing or ambiguous")
    retained, allocation_us = map(int, exhausted[0])
    recovery_us = int(recovered[0])
    if not 1 <= retained <= 7 or allocation_us > 100000 or recovery_us > 100000:
        raise PairFailure("native allocator pressure/recovery exceeded fixed probe bounds")
    return dict(retained=retained, max_alloc_us=allocation_us, recovery_us=recovery_us)


def observe(binary, logs, pressure=False, kill_held_reader=False):
    evidence = dict(stages=[], result="failed")
    children = []
    deadline = time.monotonic() + 35

    def record(stage):
        state = snapshot("/dev/shm")
        state["stage"] = stage
        evidence["stages"].append(state)
        return state

    try:
        require_empty(record("baseline"), "baseline")
        sub_path = logs / "subscriber.log"
        with sub_path.open("wb") as sub_log, (logs / "publisher.log").open("wb") as pub_log, (logs / "aborted_reader.log").open("wb") as abort_log:
            reader = subprocess.Popen([str(binary), "subscriber", "--hold-reader"],
                                      stdout=sub_log, stderr=subprocess.STDOUT)
            children.append(reader)
            aborted_reader = None
            if kill_held_reader:
                aborted_reader = subprocess.Popen([str(binary), "subscriber", "--hold-reader"],
                                                  stdout=abort_log, stderr=subprocess.STDOUT)
                children.append(aborted_reader)
            time.sleep(1)
            publisher_args = [str(binary), "publisher"] + (["--pressure-gc"] if pressure else [])
            publisher = subprocess.Popen(publisher_args,
                                         stdout=pub_log, stderr=subprocess.STDOUT)
            children.append(publisher)
            marker = "reader_hold_started=true is_shm=true payload_copied=false"
            while (marker not in bounded_log(sub_path) or publisher.poll() is None
                   or (aborted_reader is not None and marker not in bounded_log(logs / "aborted_reader.log"))):
                if reader.poll() is not None:
                    raise PairFailure("reader exited before live scan")
                if aborted_reader is not None and aborted_reader.poll() is not None:
                    raise PairFailure("second reader exited before controlled fault")
                if time.monotonic() >= deadline:
                    raise PairFailure("live reader readiness deadline exceeded")
                time.sleep(0.02)
            if publisher.returncode != 0 or reader.poll() is not None:
                raise PairFailure("live reader or publisher status invalid before scan")
            if pressure:
                pressure_log = bounded_log(logs / "publisher.log")
                evidence["allocator_pressure"] = pressure_evidence(pressure_log)
                evidence["allocator_pressure_and_recovery"] = True
            evidence["publisher_reaped_before_scan"] = True
            before = record("live_before_scan")
            if aborted_reader is not None:
                # Fault injection owns exactly this child. Its sample has not
                # been copied or verified; do not turn its death into a receipt.
                aborted_reader.kill()
                try:
                    abort_status = aborted_reader.wait(timeout=max(0.01, deadline - time.monotonic()))
                except subprocess.TimeoutExpired as error:
                    raise PairFailure("aborted reader reaping deadline exceeded") from error
                if abort_status != -signal.SIGKILL or reader.poll() is not None:
                    raise PairFailure("held-reader fault did not preserve a live survivor")
                evidence["aborted_reader_exit_status"] = abort_status
                evidence["aborted_reader_verified"] = False
                record("after_reader_abort_before_scan")
            run_cleanup(binary, logs / "live.cleanup.log",
                        timeout=max(0.01, deadline - time.monotonic()))
            if reader.poll() is not None:
                raise PairFailure("reader did not remain alive throughout scan")
            after = record("live_after_scan")
            retained = identities(before) & identities(after)
            if not retained:
                raise PairFailure("no live object identity survived cleanup")
            evidence["retained_live_object_identities"] = sorted(retained)
            try:
                status = reader.wait(timeout=max(0.01, deadline - time.monotonic()))
            except subprocess.TimeoutExpired as error:
                raise PairFailure("reader completion deadline exceeded") from error
            evidence["reader_exit_status"] = status
            if status != 0 or "is_shm=true bytes_match=true outcome=Borrowed" not in bounded_log(sub_path):
                raise PairFailure("post-scan SHM bytes/digest receipt missing")
        record("after_reader_release")
        run_cleanup(binary, logs / "final.cleanup.log")
        require_empty(record("after_final_cleanup"), "final cleanup")
        evidence["result"] = "live_view_and_final_cleanup_verified"
        return evidence
    except (OSError, PairFailure) as error:
        evidence["error"] = str(error)
        raise
    finally:
        cleanup_errors = []
        for child in children:
            if child.poll() is None:
                try:
                    child.terminate()
                except OSError as error:
                    cleanup_errors.append(str(error))
        for child in children:
            try:
                child.wait(timeout=1)
            except subprocess.TimeoutExpired:
                try:
                    child.kill()
                    child.wait(timeout=1)
                except (OSError, subprocess.TimeoutExpired) as error:
                    cleanup_errors.append(str(error))
        if cleanup_errors:
            evidence["result"] = "failed"
            evidence["cleanup_errors"] = cleanup_errors
        (logs / "observations.json").write_text(json.dumps(evidence, indent=2))
        if cleanup_errors:
            raise PairFailure("live observation child cleanup failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--isolated-shm", action="store_true", required=True)
    parser.add_argument("--pressure-gc", action="store_true", help="observe bounded allocation exhaustion and safe recovery while the native reader retains its view")
    parser.add_argument("--kill-held-reader", action="store_true", help="kill one of two native-view holders before cleanup and verify the surviving reader")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("live reader observation requires Linux")
    logs = Path(tempfile.mkdtemp(prefix="kinetra-zenoh-live-"))
    print(f"live reader logs={logs}", flush=True)

    def interrupted(signum, _frame):
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise PairFailure(f"live observation interrupted signal={signum}")

    signal.signal(signal.SIGINT, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        print(json.dumps(observe(args.binary, logs, args.pressure_gc, args.kill_held_reader)))
    except (OSError, PairFailure) as error:
        print(f"live reader observation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
