# Zenoh candidate receiver byte bounds

Date: 2026-10-02

## Finding and implementation

The candidate receiver previously copied the received payload into a Vec before
checking its digest, without first checking its length against the descriptor
or a receiver capacity. An overlong sample could therefore cause an unbounded
application copy despite the fixture's fixed 4096-byte payload contract.

The receiver now rejects descriptors outside 1..=4096 bytes before registry
registration and reader retention. For a received payload it checks transport
length against the validated descriptor before calling `to_bytes`, `to_vec`,
or computing a digest. Mismatch releases the reader lease and emits a named
fixture `PayloadBoundsError::LengthMismatch` rejection when that outcome is
explicitly expected. If a length-rejection case receives the correct length,
the fixture fails rather than silently accepting a normal receipt.

Metadata transport length is checked against a fixed 192-byte capacity before
collecting its fragments into contiguous bytes. The private fixture decoder
also enforces the same cap, existing typed descriptor checks and exact consumption.
This metadata format remains qualification-only; no production wire schema
or core domain contract is changed.

Publisher flags `--truncate-payload` and `--oversize-payload` deliberately send
4095 and 4097 bytes, respectively, while preserving the original descriptor and
digest. Each runs with SHM enabled and with explicit copy configuration.
Conflicting or duplicate length mutation flags are rejected. The SHM provider
capacity remains fixed at 16384 bytes; its buffer allocation requests the exact
mutation size. This tests receiver bounds, not provider exhaustion.

## Evidence

The candidate's five Rust tests cover exact lengths, zero and maximum sizes,
descriptor capacity, every metadata truncation, excess metadata capacity,
identity substitutions and mutation option conflicts. Nine existing Python
process-status/deadline regressions also pass.

Retained logs:

```text
/tmp/kinetra-zenoh-bounds-tests.log
/tmp/kinetra-zenoh-bounds-fixture-check.log
/tmp/kinetra-zenoh-bounds-fixture-clippy.log
/tmp/kinetra-zenoh-bounds-python-tests.log
/tmp/kinetra-zenoh-bounds-matrix.log
/tmp/kinetra-zenoh-bounds-workspace-check.log
/tmp/kinetra-zenoh-bounds-workspace-clippy.log
/tmp/kinetra-zenoh-bounds-workspace-tests.log
```

Root formatting, workspace/all-target check, Clippy with `-D warnings` and
workspace/all-target tests completed successfully using the qualified macOS
ONNX Runtime library. Candidate formatting/check/Clippy/tests, shell syntax
validation and the architecture metadata check for 12 crates passed.
The root run passed 1343 tests in 31 test groups, with no ignored tests.
The actual 18-case macOS pair matrix completed with exit status zero. All four
new length scenarios emitted `payload_rejected=LengthMismatch` together with
`payload_inspected=false payload_copied=false reader_released=true`; exact
subscriber and publisher statuses were both zero. Individual process logs are
retained in `/tmp/kinetra-zenoh-qualification.eckzJh`.

## Remaining qualification

Transport internals can receive, allocate or map data before the application
sees a sample; this change only bounds the application's metadata/payload
collection. Expected malformed-payload rejection is private fixture evidence,
not a new replayable domain receipt variant. No production adapter is selected.

Metadata bounds and descriptor capacity have direct unit evidence; the new
cross-process scenarios specifically exercise payload length. Provider capacity
exhaustion, permissions, stale-segment reclamation, real restart, actual sensor
timestamp qualification and production actuator-path timing remain open.

The fixture remains one private candidate test implementation (under 1000
lines), with no new module boundary, dependency or lockfile change. Root
production code remains unchanged.
