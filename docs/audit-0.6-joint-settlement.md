# Settle completed joint supervision without a new physical action

Date: 2026-09-11.

The joint watchdog previously checked current lease expiry even when its primary
explicit Stop had already been acknowledged and verified within the live lease.
A later supervision/cancellation call could consequently queue an unnecessary
reserved Stop and attach a new failure to completed work.

The watchdog now settles as `Completed` when the bound primary flight is Verified
and its verification occurred strictly before session expiry. The first settlement
check also proves that current owner time does not predate verification. Exact
primary/device binding is still checked on subsequent calls. Settled supervision
does not resample clocks, renew the lease, consume the reserve, or produce a new
physical action. An earlier latched fault remains authoritative.

Completion at the lease's exclusive boundary is not accepted as on-time: it still
enters the failure/independent Stop path. A regression test covers verification
immediately before versus at expiry, delayed supervision, late cancellation,
renewal refusal, polling after reserve expiry and absence of extra owner ACKs.

This closes one completion-lifecycle defect. It does not yet supply the normal
position-policy loop, primary admission guard or typed joint event replay.

The initial native-enabled workspace run also exposed an existing fixture race:
parallel native-model tests could obtain the same wall-clock nonce and fail
`create_dir` with `AlreadyExists`. Their shared fixture helper now attempts at
most 32 exclusive suffixed directory names, retries only that collision error,
and never removes/replaces an existing fixture. A deterministic same-nonce test
checks distinct directories and preservation of the original file. This changes
test setup only. Initial failure log: `/tmp/kinetra-joint-settlement-tests.log`.

Final qualification passed formatting, workspace all-target compilation, Clippy
with warnings denied, 12-crate architecture metadata and 985 tests in 28 groups.
Both native-library variables explicitly selected the hash-verified ONNX Runtime
1.23.2 dylib; the uncaptured log contains no `skipped:` diagnostics and all 39
supervised-process cases passed. Final log:
`/tmp/kinetra-joint-settlement-qualified-tests.log`. Excluded MuJoCo and physical
hardware remain outside this qualification.
