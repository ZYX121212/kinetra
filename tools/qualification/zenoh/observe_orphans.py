"""Observe Linux candidate restart cleanup in an explicitly isolated SHM namespace.

This observer never unlinks objects. Zenoh itself may scan and clean that private
namespace during the owned fixture's startup and exit.
"""

import argparse
import itertools
import json
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

from run_pair import PairFailure, run_pair


def snapshot(directory):
    """Collect at most 128 entries; object identity includes device and inode."""
    entries = list(itertools.islice(Path(directory).iterdir(), 129))
    if len(entries) > 128:
        raise PairFailure("SHM observation entry budget exceeded")
    objects = []
    for path in sorted(entries):
        if path.suffix != ".zenoh" or not path.stem.isdecimal():
            raise PairFailure("isolated SHM namespace contains unrelated entries")
        info = path.stat()
        objects.append(dict(name=path.name, device=info.st_dev, inode=info.st_ino,
                            bytes=info.st_size, uid=info.st_uid,
                            mode=oct(info.st_mode & 0o777)))
    return dict(observed_monotonic_ns=time.monotonic_ns(), objects=objects)


def require_empty(observation, stage):
    if observation["objects"]:
        raise PairFailure(f"SHM namespace not empty at {stage}")


def run_owned(command, log_path, timeout=35, grace=1, user=None, group=None):
    """Own one qualification child, with finite observation and cleanup waits."""
    if (user is None) != (group is None):
        raise PairFailure("both qualification user and group are required")
    credentials = {} if user is None else dict(user=user, group=group, extra_groups=[])
    with log_path.open("wb") as log:
        child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                                 **credentials)
        try:
            status = child.wait(timeout=timeout)
        except subprocess.TimeoutExpired as error:
            raise PairFailure("cleanup scan deadline exceeded") from error
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=grace)
                except subprocess.TimeoutExpired:
                    child.kill()
                    try:
                        child.wait(timeout=grace)
                    except subprocess.TimeoutExpired as error:
                        raise PairFailure("cleanup scan child could not be reaped") from error
    if status != 0:
        raise PairFailure(f"cleanup scan exit status={status}")
    return status


def run_cleanup(binary, log_path, timeout=35, grace=1, user=None, group=None):
    """Check scan completion only; callers separately prove reclamation."""
    run_owned([str(binary), "cleanup", "--isolated-shm"], log_path,
              timeout, grace, user, group)
    if log_path.stat().st_size > 16384 or "cleanup scan_returned=true" not in log_path.read_text():
        raise PairFailure("cleanup scan completion marker missing")


def observe(binary, log_dir, shm_dir=Path("/dev/shm"), explicit_cleanup=False):
    evidence = dict(stages=[], scenarios=[])

    def record(stage):
        observation = snapshot(shm_dir)
        observation["stage"] = stage
        evidence["stages"].append(observation)
        return observation

    def pair(name, sub_flags, pub_flags, expected):
        sub_log, pub_log = log_dir / f"{name}.sub.log", log_dir / f"{name}.pub.log"
        statuses = run_pair(binary, sub_flags, pub_flags, sub_log, pub_log)
        evidence["scenarios"].append(dict(name=name, statuses=statuses))
        if statuses != expected:
            raise PairFailure(f"unexpected pair statuses {name}: {statuses}")
        # Bound application evidence inspection too; these fixture logs are small.
        if sub_log.stat().st_size > 16384:
            raise PairFailure("subscriber log exceeded observation capacity")
        if "is_shm=true bytes_match=true outcome=Borrowed" not in sub_log.read_text():
            raise PairFailure(f"SHM borrowed receipt missing for {name}")

    try:
        require_empty(record("baseline"), "baseline")
        pair("clean", "", "", (0, 0))
        record("after_clean")
        if explicit_cleanup:
            run_cleanup(binary, log_dir / "clean.cleanup.log")
            require_empty(record("after_clean_explicit_cleanup"), "clean explicit cleanup")
        for role, flags, statuses in [
            ("publisher", ("", "--abort"), (0, 134)),
            ("reader", ("--abort", ""), (134, 0)),
        ]:
            pair(f"{role}_abort", *flags, statuses)
            immediate = record(f"after_{role}_abort")
            # This is a finite observation window, not a reclamation deadline.
            time.sleep(2)
            quiet = record(f"after_{role}_quiet_2s")
            pair(f"{role}_restart", "", "", (0, 0))
            final = record(f"after_{role}_restart")
            old_identity = {(item["name"], item["device"], item["inode"])
                            for item in quiet["objects"]}
            new_identity = {(item["name"], item["device"], item["inode"])
                            for item in final["objects"]}
            evidence["scenarios"].append(dict(
                name=f"{role}_cleanup_observation",
                immediate_objects=len(immediate["objects"]),
                quiet_objects=len(quiet["objects"]),
                restart_objects=len(final["objects"]),
                quiet_object_identities_removed=(old_identity.isdisjoint(new_identity)
                                                 if old_identity else None)))
            if explicit_cleanup:
                run_cleanup(binary, log_dir / f"{role}.cleanup.log")
                final = record(f"after_{role}_explicit_cleanup")
                require_empty(final, f"{role} explicit cleanup")
        evidence["result"] = "observations_completed"
        evidence["namespace_empty_after_restarts"] = not final["objects"]
        return evidence
    except (OSError, PairFailure) as error:
        evidence["result"] = "failed"
        evidence["error"] = str(error)
        raise
    finally:
        (log_dir / "observations.json").write_text(json.dumps(evidence, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--isolated-shm", action="store_true", required=True,
                        help="confirm this is a private disposable Linux IPC namespace")
    parser.add_argument("--explicit-cleanup", action="store_true",
                        help="run a separately owned vendor scan after all pair children exit")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("this qualification requires Linux")
    logs = Path(tempfile.mkdtemp(prefix="kinetra-zenoh-orphans-"))
    print(f"orphan observations logs={logs}", flush=True)

    def interrupted(signum, _frame):
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise PairFailure(f"observer interrupted signal={signum}")

    signal.signal(signal.SIGINT, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        evidence = observe(args.binary, logs, explicit_cleanup=args.explicit_cleanup)
    except (OSError, PairFailure) as error:
        print(f"orphan observation failed: {error}", file=sys.stderr)
        return 1
    print(json.dumps(evidence))
    # Completed observation is distinct from a passing cleanup qualification.
    return 0 if evidence["namespace_empty_after_restarts"] else 1


if __name__ == "__main__":
    sys.exit(main())
