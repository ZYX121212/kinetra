# Zenoh candidate pair observation and cleanup

Date: 2026-10-02

## Problem and change

The qualification matrix checked exact process exit codes, but used plain shell
`wait` without an outer deadline. A native publication or allocation stall could
therefore hang the matrix indefinitely. Its previous exit trap sent termination
signals without proving child reaping.

`tools/qualification/zenoh/run_pair.py` now owns both subprocess handles, writes
logs directly to files, and applies one monotonic 35-second observation deadline
including the one-second subscriber startup delay. After failure it sends TERM
to every live owned child, waits against a shared one-second grace deadline,
then sends KILL to remaining children and waits against a shared one-second
reaping deadline. It reports a cleanup error if a child cannot be reaped. It
never restarts a timed-out process or signals unrelated services.

The runner prints the two shell-compatible statuses only after normal pair
completion. In particular SIGABRT still maps to 134 for intentional abort cases.
Timeout, startup failure and termination of the runner produce nonzero status;
success text already written by a hung child cannot override that failure.
The shell matrix retains its exact status, receipt keyword and pre-payload
identity rejection checks.

## Verification

Nine Python behavioral regressions pass, including real children which ignore
TERM, successful text followed by a stall, a stalled publisher, failure to spawn
the second child, and termination of the runner with both children alive. The
direct-call tests require each owned child to have a terminal return code and
confirm it has already been waited on. The runner termination test confirms both
logged child PIDs no longer exist after the runner exits. Ordinary nonzero exits
and signal status conversion are also covered.

Commands and retained evidence:

```text
python3 -m unittest discover -s tools/qualification/zenoh -p 'test_*.py' -v
sh -n tools/qualification/zenoh/qualify.sh
CARGO_NET_OFFLINE=true sh tools/qualification/zenoh/qualify.sh
```

Regression log: `/tmp/kinetra-zenoh-pair-deadline-tests.log`.
Actual candidate matrix log: `/tmp/kinetra-zenoh-pair-deadline-matrix.log`.
The actual macOS candidate matrix completed with exit status zero and all 14
cases passing. Per-child logs are retained in
`/tmp/kinetra-zenoh-qualification.2VARnB`. Shell syntax validation passed.

## Scope and limitations

These budgets bound ordinary child observation and cleanup waits. Python process
creation, filesystem operations and kernel scheduling do not carry a hard
real-time bound; a process blocked uninterruptibly in the kernel may not be
reaped within the cleanup budget and is explicitly a failure. The helper owns
the two fixture processes, not arbitrary descendants spawned by future fixtures.

This is qualification infrastructure in the already approved candidate boundary.
It does not qualify production SHM permissions, orphan reclamation, actuator
timing, physical safety, or a production transport adapter. No Rust source,
workspace dependency or lockfile is changed by this slice.
