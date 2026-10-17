# V0.6 bounded native inference task

## Implemented boundary

Optional native bootstrap now runs on a named `kinetra-model` thread. That
thread creates, validates, owns, runs and unloads the ONNX backend and its
deployment manager. The application owner receives readiness only after the
initial load receipt is durable. It retains a client endpoint and a join handle,
not a model or actuator handle. The actuator thread remains unchanged.

The existing platform SPSC lane implementation now provides a generic
`SingleFlightClient` / `SingleFlightWorker` pair. Startup preallocates one request
slot and one paired-response slot. Both endpoint handles are non-cloneable and
messages are copyable, fixed-size values. The worker retains the request it
actually took and pairs that request with its response; it cannot supply a
different transport request ID when completing work.

There is at most one outstanding request across queued, running and completed
but unread states. Submission returns `Busy` until the response is taken.
Choosing rule fallback locally does not retire the transport flight, cancel
native computation, overwrite the response or authorize another request. The
future control adapter must explicitly drain/discard late results and preserve
generation-local unique inference IDs. The transport is not a domain receipt
validator or an identity allocator.

Control-side submit/poll consists only of bounded lane operations and fixed-size
copies. It does not wait, sleep, perform I/O, call inference or allocate. The
non-control model thread may sleep for 1 ms while idle; this is not a hard
real-time scheduler or a latency guarantee. A final queued response can be read
after worker exit. Poll observes producer exit before reading the final slot,
avoiding a publish/exit race being mistaken for a missing final response.

## Time, evidence and shutdown

The model task calls `ModelDeploymentManager::run_observed` using the same
actual monotonic clock origin and instance as deployment. Foreign/regressed
clock errors remain typed manager errors, not fabricated model outcomes. Entry
deadline checks happen before native inference; successful completion carries
the actual observed completion time and existing eligibility evidence.

The current descriptor has no explicit per-inference resource reservations;
only that case permits the empty `ModelResourceLeaseSet` used here. Adding
resource requirements must also supply real lease evidence, not synthesize it.

After control and egress exit, the application drops the model client. Endpoint
loss is independent of full request/result lanes. Work not yet taken is skipped
on observed client loss; loss racing native entry does not preempt that call.
The model owner finishes unload and seals deployment recording before normal
task join succeeds. Cleanup errors and thread panic are reported, not labeled
clean shutdown. Startup uses a bounded readiness channel and a 32-second local
wait; the supervisor's independent startup deadline can be shorter. A local
startup timeout drops the endpoint and returns failure without waiting on hung
native work. Eventual native return permits cleanup, but does not prove cleanup
occurred before process teardown. Native hangs still require the supervised
process deadline; a separate thread is not native crash isolation.

Deployment recording remains a lifecycle stream. Inference results are returned
to the client and bounded runner retention; they are not newly persisted into
that lifecycle stream. The eventual execution adapter must record selection
through the existing runtime Episode path and define unused-result evidence.

## Qualification

Five deterministic exchange tests cover saturation before/during/after work,
late-result retirement, exact pairing, completion without a request, peer loss,
the final queued response, and a deliberately parked worker whose client remains
nonblocking and can be dropped. One added native ONNX test uses host-clock fixture
state to check foreign clock-kind rejection, queue expiry, actual velocity
output, exact input binding, eligibility and completion time, durable readiness,
and final unload/seal with the initial receipt unchanged. Its one-second request
budget is a functional test, not a five-millisecond latency qualification.

Final sequential qualification passes **800 workspace tests** across 26 groups,
including seven native ONNX-dependent cases and all 37 supervised process tests.
Formatting, all-target compilation, warning-denied Clippy, Rust 1.85.0 checks,
warning-denied API documentation, the runtime compile-fail doctest, byte-for-byte
DTO regeneration with protoc 35.1, 11-crate architecture metadata and offline
dependency checks pass. The excluded MuJoCo worker passes `DOCS_RS=1` Clippy;
no new native MuJoCo or hardware qualification is claimed. Native ONNX uses the
previously qualified macOS arm64 1.23.2 library with SHA-256
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.

Logs and CLI smoke artifacts are retained in
`/tmp/kinetra-model-task-final.TqIgUf/`. The actual supervisor/worker run produced
48 retained events, a verified stationary outcome (target 0.25 m, observed
0.255 m), `Clean` process exit and confirmed reap. Its model stream is complete
with two committed lifecycle receipts (initial load and unload) and no remaining
selection. The physical archive and model stream join under generation
`42dc6cd527ac1cbee499cad03de11f46`; offline replay completes with exactly zero
model selections, as expected for the still-rule-driven physical demo.

Initial compile/lint diagnostics were corrected before qualification. An early
focused filter matched zero tests; the corrected `native_task` filter ran the
new native test successfully, and both complete suites ran it explicitly with
the qualified library configured. The first complete suite passed 799 tests;
the final suite includes the extra outstanding-worker-loss test and final-slot
ordering change. No behavioral test failure was observed in those runs.

## Scope and Rust ownership review

The shipped physical demo still uses rule policy. It does not submit model
requests on its simulation-clock motion timeline. The native test's host-clock
fixture is not a retimestamped simulator observation and is not evidence of
learned actuator execution. Clock-coherent model-to-motion composition remains
the next integration task; no core clock check was relaxed.

No crate, dependency, schema, wire version, unsafe code, mutable global or
actuator access was introduced. Ordinary implementation files extend the
existing approved platform lane and worker model-bootstrap boundaries. The Rust
skill prompted an ownership/size review: the large application module changes
only the startup/shutdown task type; native lifecycle stays in bootstrap and
thread/lane ownership is in its private implementation file. This does not
reorganize existing architecture or claim hard real-time or hardware safety.
