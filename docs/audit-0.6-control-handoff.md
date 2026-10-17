# V0.6 control-owner model handoff and bounded release pacing

## Production changes

The application now takes the model task's non-cloneable single-flight client
exactly once and moves it into the actual `kinetra-motion-control` thread before
that thread announces readiness. A second transfer returns the named
`ClientTransferred` error. The native task and deployment manager are not moved;
only the preallocated request/response endpoint crosses the boundary. Native
qualification fixtures use the same transfer API instead of accessing a retained
private client directly.

The control thread owns the endpoint for its scope. Successful return, control
initialization failure, protocol error or unwinding drops it independently of
egress completion. The model task sees endpoint loss and can unload and seal its
recording; control never joins or waits for that work. The application retains
the join handle and only joins after control exit. If transfer never occurs,
`ModelTask::finish` drops its retained endpoint before joining. Callers of the
internal transfer API must release the transferred endpoint before joining.
An in-flight or hung native call remains non-preemptible; the process supervisor
is still the outer timeout authority.

The prior host pacing incremented a release timestamp by one period every loop.
After an overrun, that allowed repeated immediate iterations until the old
schedule caught up. `ControlSchedule` now computes the first release strictly
after observed completion on the original period grid, using constant-time
checked arithmetic. Missed releases are skipped; no catch-up loop, invented
control iteration or completion-fed watchdog heartbeat is introduced. Completion
exactly at a release chooses the following release. Zero periods, completion
before a release and unrepresentable times are typed errors; failed updates do
not mutate the schedule. Sleep occurs only for the remaining host release delay,
outside the bounded cycle body, not for AI or service readiness.

Critical command processing also changes from `while pop()` to a fixed budget of
two attempts per iteration, matching the configured critical lane capacity. A
concurrent producer can no longer extend that part of the cycle by replenishing
the queue. Both storage and work are bounded before proceeding to heartbeat,
evidence and physical-execution handling. Existing one-item limits on other
lanes are unchanged.

These pacing changes apply to the shared worker application, including the
excluded MuJoCo entrypoint. Native endpoint transfer remains excluded from the
MuJoCo configuration, whose native model composition is not qualified.

## Qualification

Six new timer tests cover zero periods, preserved phase, exact release equality,
a long overrun, failed-update rollback and duration overflow. One new real
control-thread test checks that its transferred model endpoint remains alive
through readiness and is dropped on both normal shutdown and protocol-error
exit. Existing native task/composition tests additionally reject duplicate
transfer and release the moved endpoint before native unload/join. The focused
worker suite passes 45 tests with the qualified native library supplied.

The full workspace passes 879 tests across 26 groups, including seven new tests.
Formatting, all-target check, warning-denying Clippy, Rust 1.85.0 all-target check,
warning-denying rustdoc, the runtime compile-fail doctest, byte-for-byte protocol
generation with libprotoc 35.1, 11-crate architecture metadata, and offline
cargo-deny checks pass. The shared excluded MuJoCo worker passes all-target Clippy
with `DOCS_RS=1`; this does not qualify native MuJoCo execution. The initial
MuJoCo lint run identified the shared startup function's size-review annotation;
the final gate passes with the same explicit review in both build configurations.

The native tests and actual supervisor/worker smoke use ONNX Runtime 1.23.2,
whose SHA-256 was rechecked as
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.
The smoke run retains 48 events, verifies a stationary result (target 0.25 m,
observed 0.255 m), exits `Clean`, and confirms process reaping. The native stream
is complete with exactly two committed lifecycle receipts (load and unload),
with no remaining active deployment. Its physical archive and lifecycle stream
join under generation `93058dce4875084f2a2f7bc98cce0374` and replay to `Completed`
with zero model selections, as expected for the still-rule-driven executable.
Logs and newly reserved artifacts are in
`/tmp/kinetra-control-handoff.0ZjTgS/`.

## Explicit remaining integration

The executable's current `ActiveMotion` still uses deterministic simulation
timestamps. The transferred endpoint is owned but does not yet receive requests
from that fixed-clock demonstration. This change is not learned execution in the
shipped worker; the prior host-clock ONNX/actuation proof remains a separate
component qualification. No model wait from that fixture was copied into control.

Next integration must select the host execution mode explicitly at startup,
prepare its clock-paced device before actuation, and replace virtual admission,
dispatch, observation, cancellation and verification schedules with coherent
host-clock boundaries. The owner then needs bounded inference submission,
once-per-tick collection and late-result retirement tied to its actual phase and
generation-local identities. Repeated learned/rule cycles and normal completion
must be tested along with peer loss, cancellation and recorder pressure. The
current 64-event retained execution budget and finite permits are real limits;
longer host-paced tasks must not silently bypass their controlled-stop reserve.

Host pacing alone does not enforce hard real-time deadlines or add missed-period
telemetry. Runtime supervision still receives its existing source timestamps;
the legacy virtual execution clock is not relabeled as host time. The broader
perception, hardware, SDK, resource and deployment vision remains open.

The Rust skill prompted ownership/size review of the approximately 1,780-line
application module. Startup, control-owner and shutdown responsibilities stay in
their existing boundary, while the private 178-line timer file holds only host
release arithmetic and its tests. Model task lifetime stays in its existing
136-line file. No crate, architectural directory, dependency, wire schema, unsafe
code or mutable global was added.
