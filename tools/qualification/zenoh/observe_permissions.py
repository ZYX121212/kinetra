"""Observe Linux cross-UID SHM access and scan denial in private qualification."""

import argparse
import errno
import json
import os
from pathlib import Path
import signal
import sys
import tempfile

from observe_live_reader import bounded_log, identities
from observe_orphans import require_empty, run_cleanup, run_owned, snapshot
from run_pair import PairFailure, run_pair

PROBE_UID = 65534


def probe(names):
    attempts = []
    if not names or len(names) > 16:
        raise PairFailure("permission probe object budget invalid")
    for name in names:
        path = Path(name)
        if path.name != name or path.suffix != ".zenoh" or not path.stem.isdecimal():
            raise PairFailure("invalid permission probe object name")
        for mode, flags in [("read", os.O_RDONLY), ("read_write", os.O_RDWR)]:
            try:
                descriptor = os.open(Path("/dev/shm") / name, flags)
            except OSError as error:
                attempts.append(dict(name=name, mode=mode, errno=error.errno))
            else:
                os.close(descriptor)
                attempts.append(dict(name=name, mode=mode, errno=0))
    capabilities = next(line.split()[1] for line in Path("/proc/self/status").read_text().splitlines()
                        if line.startswith("CapEff:"))
    return dict(uid=os.getuid(), euid=os.geteuid(), gid=os.getgid(), egid=os.getegid(),
                groups=os.getgroups(), effective_capabilities=capabilities, attempts=attempts)


def validate_probe(data, names):
    if any(data.get(key) != PROBE_UID for key in ("uid", "euid", "gid", "egid")):
        raise PairFailure("permission probe did not use the expected credentials")
    if data.get("groups") != [] or int(data["effective_capabilities"], 16) != 0:
        raise PairFailure("permission probe retained groups or effective capabilities")
    expected = {(name, mode) for name in names for mode in ("read", "read_write")}
    attempts = data.get("attempts", [])
    actual = {(item["name"], item["mode"]) for item in attempts}
    if actual != expected or len(attempts) != len(expected):
        raise PairFailure("permission probe coverage incomplete or duplicated")
    if any(item.get("errno") != errno.EACCES for item in attempts):
        raise PairFailure("permission probe did not prove access denial")


def observe(binary, logs):
    evidence = dict(result="failed", stages=[])

    def record(stage):
        state = snapshot("/dev/shm")
        state["stage"] = stage
        evidence["stages"].append(state)
        return state

    try:
        require_empty(record("baseline"), "baseline")
        statuses = run_pair(binary, "", "", logs / "sub.log", logs / "pub.log")
        if statuses != (0, 0) or "is_shm=true bytes_match=true outcome=Borrowed" not in bounded_log(logs / "sub.log"):
            raise PairFailure("root pair did not produce the expected SHM receipt")
        before = record("root_residuals")
        names = [item["name"] for item in before["objects"]]
        if not names or len(names) > 16 or any(item["uid"] != 0 or item["mode"] != "0o600" for item in before["objects"]):
            raise PairFailure("root residual permission precondition missing")
        probe_log = logs / "access-probe.log"
        run_owned([sys.executable, str(Path(__file__).resolve()), "--probe", *names],
                  probe_log, user=PROBE_UID, group=PROBE_UID)
        data = json.loads(bounded_log(probe_log))
        validate_probe(data, names)
        evidence["access_probe"] = data
        run_cleanup(binary, logs / "unprivileged.cleanup.log", user=PROBE_UID, group=PROBE_UID)
        after = record("after_unprivileged_scan")
        if identities(before) != identities(after):
            raise PairFailure("unprivileged scan changed root object identities")
        evidence["unprivileged_scan_returned_without_reclaiming"] = True
        run_cleanup(binary, logs / "root.cleanup.log")
        require_empty(record("after_root_scan"), "root scan")
        evidence["result"] = "cross_uid_denial_and_cleanup_limitation_observed"
        return evidence
    except (OSError, ValueError, PairFailure) as error:
        evidence["error"] = str(error)
        raise
    finally:
        (logs / "observations.json").write_text(json.dumps(evidence, indent=2))


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "--probe":
        print(json.dumps(probe(sys.argv[2:])))
        return 0
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--isolated-shm", action="store_true", required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or os.geteuid() != 0:
        parser.error("this isolated qualification requires a root Linux container")
    logs = Path(tempfile.mkdtemp(prefix="kinetra-zenoh-permissions-"))
    print(f"permission observations logs={logs}", flush=True)

    def interrupted(signum, _frame):
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise PairFailure(f"permission observation interrupted signal={signum}")

    signal.signal(signal.SIGINT, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        print(json.dumps(observe(args.binary, logs)))
    except (OSError, ValueError, PairFailure) as error:
        print(f"permission observation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
