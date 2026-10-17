"""Bound and reap the two directly owned qualification processes."""

import argparse
import math
from pathlib import Path
import shlex
import signal
import subprocess
import sys
import time


class PairFailure(Exception):
    """The pair did not complete normally within its observation budget."""


def shell_status(returncode):
    return returncode if returncode >= 0 else 128 - returncode


def run_pair(binary, subscriber_flags, publisher_flags, subscriber_log,
             publisher_log, timeout=35.0, startup_delay=1.0, cleanup_grace=1.0,
             subscriber_user=None, subscriber_group=None,
             publisher_user=None, publisher_group=None):
    """Return completed child statuses; timeout is always failure, after cleanup.

    Logs go directly to files. Signals target only owned Popen handles. Cleanup
    has finite waits; an uninterruptible kernel task remains an explicit error.
    Optional credentials are paired per peer and clear supplementary groups.
    """
    if (subscriber_user is None) != (subscriber_group is None):
        raise PairFailure("subscriber user and group must be specified together")
    if (publisher_user is None) != (publisher_group is None):
        raise PairFailure("publisher user and group must be specified together")
    subscriber_credentials = {} if subscriber_user is None else dict(
        user=subscriber_user, group=subscriber_group, extra_groups=[])
    publisher_credentials = {} if publisher_user is None else dict(
        user=publisher_user, group=publisher_group, extra_groups=[])
    if (not all(math.isfinite(value) for value in
                (timeout, startup_delay, cleanup_grace))
            or timeout <= 0 or startup_delay < 0 or cleanup_grace <= 0
            or startup_delay >= timeout):
        raise PairFailure("invalid pair timing budget")
    children = []
    deadline = time.monotonic() + timeout
    failure = None
    cleanup_errors = []
    try:
        with Path(subscriber_log).open("wb") as sub_log, \
                Path(publisher_log).open("wb") as pub_log:
            children.append(subprocess.Popen(
                [str(binary), "subscriber", *shlex.split(subscriber_flags)],
                stdout=sub_log, stderr=subprocess.STDOUT, **subscriber_credentials))
            time.sleep(startup_delay)
            if time.monotonic() >= deadline:
                raise PairFailure("pair deadline exceeded before publisher startup")
            children.append(subprocess.Popen(
                [str(binary), "publisher", *shlex.split(publisher_flags)],
                stdout=pub_log, stderr=subprocess.STDOUT, **publisher_credentials))
            for child in children:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise PairFailure("pair deadline exceeded")
                try:
                    child.wait(timeout=remaining)
                except subprocess.TimeoutExpired as error:
                    raise PairFailure("pair deadline exceeded") from error
    except (OSError, ValueError, PairFailure) as error:
        failure = error
    finally:
        # Signal all live peers before waiting for any one of them.
        for child in children:
            if child.poll() is None:
                try:
                    child.terminate()
                except OSError as error:
                    cleanup_errors.append(str(error))
        grace_deadline = time.monotonic() + cleanup_grace
        for child in children:
            try:
                child.wait(timeout=max(0, grace_deadline - time.monotonic()))
            except subprocess.TimeoutExpired:
                try:
                    child.kill()
                except OSError as error:
                    cleanup_errors.append(str(error))
        reap_deadline = time.monotonic() + cleanup_grace
        for child in children:
            try:
                child.wait(timeout=max(0, reap_deadline - time.monotonic()))
            except subprocess.TimeoutExpired:
                cleanup_errors.append(f"child pid={child.pid} could not be reaped")
    if cleanup_errors:
        raise PairFailure(f"{failure or 'cleanup failed'}; {'; '.join(cleanup_errors)}")
    if failure is not None:
        raise PairFailure(str(failure)) from failure
    return tuple(shell_status(child.returncode) for child in children)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("subscriber_log")
    parser.add_argument("publisher_log")
    parser.add_argument("subscriber_flags")
    parser.add_argument("publisher_flags")
    args = parser.parse_args()

    def interrupted(signum, _frame):
        # Ignore repeated termination while finite cleanup runs.
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise PairFailure(f"pair interrupted signal={signum}")

    signal.signal(signal.SIGINT, interrupted)
    signal.signal(signal.SIGTERM, interrupted)
    try:
        statuses = run_pair(args.binary, args.subscriber_flags, args.publisher_flags,
                            args.subscriber_log, args.publisher_log)
    except PairFailure as error:
        print(f"pair failed: {error}", file=sys.stderr)
        return 1
    print(*statuses)
    return 0


if __name__ == "__main__":
    sys.exit(main())
