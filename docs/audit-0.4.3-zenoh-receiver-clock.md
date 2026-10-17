# Zenoh candidate independent receiver time

Date: 2026-10-02

## Finding and correction

The candidate subscriber previously used the received descriptor's clock and
`observed_at + 1` as its validation time. That check could accept a reference
which was already expired relative to the receiver's configured timeline, or
one whose timestamps belonged to a different clock domain. It also performed
unchecked addition on a received timestamp.

The subscriber now uses `fixture_check_time()`: independently configured
monotonic clock ID `CLOCK_ID` and check time 11 ns. It does not adopt the
descriptor clock, observation time or validity deadline. All subsequent registry
and receipt checks use this same independent fixture time.

Two explicit, mutually exclusive metadata mutations preserve identity and
payload digest while changing temporal provenance:

- `--expired-reference`: observed at 0, exclusive valid-until 11; the independent
  receiver check at 11 rejects it as `Expired`.
- `--foreign-clock`: unchanged numerical interval in clock ID `CLOCK_ID + 1`;
  the receiver rejects it as `InvalidCheckTime(ClockDomainMismatch { .. })`.

Both mutations are tested with SHM enabled and explicit copy configuration.
All temporal rejection cases require exact child exit statuses and
`payload_inspected=false reader_retained=false` before counting as passed.

## Verification and regression evidence

The new Rust regression first demonstrates that the old reference-derived check
accepts both self-consistent malicious descriptors, then proves the independent
check rejects their encoded/decoded forms. The private option test covers all
five reference mutation flags, including duplicate and competing pairs.
Candidate formatting, check, Clippy with `-D warnings` and all six tests passed.
The root's required four Rust gates and architecture metadata check passed:
1343 workspace tests across 31 groups, no ignored tests, qualified native ONNX
Runtime environment. The actual 22-case macOS matrix completed with exit status
zero. Its four temporal cases each emitted the expected error and both negative
payload/reader markers. Per-process logs:
`/tmp/kinetra-zenoh-qualification.1Ms3Ej`.

Retained logs:

```text
/tmp/kinetra-zenoh-clock-fixture-check.log
/tmp/kinetra-zenoh-clock-fixture-clippy.log
/tmp/kinetra-zenoh-clock-fixture-tests.log
/tmp/kinetra-zenoh-clock-workspace-check.log
/tmp/kinetra-zenoh-clock-workspace-clippy.log
/tmp/kinetra-zenoh-clock-workspace-tests.log
/tmp/kinetra-zenoh-clock-matrix.log
/tmp/kinetra-zenoh-clock-python-tests.log
/tmp/kinetra-zenoh-clock-python-tests-recheck.log
```

The first parallel Python regression run failed two tests because their
0.8-second observation budget expired before interpreter startup/output
completed. The harness correctly rejected those timeouts. The fixture-only
test budget now allows five seconds plus finite cleanup waits and an eight-second
wall-time assertion. The actual qualification helper still uses 35 seconds.
The initial failure log is retained alongside the rerun.
The corrected regression run passed all nine tests in 16.3 seconds.

## Scope

Time 11 ns is a deterministic qualification timeline, not a measurement of
elapsed wall time or physical sensor acquisition. The cross-process test proves
clock provenance and exclusive expiry rejection, not clock synchronization,
handshake qualification, host time mapping or network delay safety. Transport
internals can still receive/map a payload before the application gate.

The private fixture is 992 lines and still serves one candidate qualification
purpose; it introduces no new module, crate, dependency, production domain API
or wire-schema boundary. Production transport selection, SHM permissions,
orphan reclamation, real sensor timestamp qualification and actuator timing
remain open.
