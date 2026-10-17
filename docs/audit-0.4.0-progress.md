# V0.4.0 implementation progress audit

Date: 2026-09-03

Status: **V0.4.0 acceptance complete; publication state is separate**

The approved supervised-process proposal has passed every local technical
acceptance criterion. Kinetra is dual-licensed as `MIT OR Apache-2.0`, and the
locked dependency graph passes the explicit license allowlist. This record does
not claim that an uncommitted workspace is a published release.

## Implemented and tested

- Workspace and crate versions are `0.4.0`.
- `ClockDomain` is `ClockKind + non-zero 128-bit ClockId`; even two monotonic
  clocks with different instance IDs are incomparable.
- Stable runtime, equality-only random generation, and correlation identities
  are explicit and reject zero.
- `kinetra-protocol` validates the fixed 80-byte big-endian header before body
  buffer resize/decode, enforces protocol 1.0, concrete message kinds, exact
  runtime/generation, non-zero correlation, strict sequences, zero reserved
  fields, and a 64 KiB body maximum.
- Direct boundary tests mutate every fixed preamble class and prove wrong magic,
  header version/length, protocol major, unknown kind, flags, zero identities,
  zero/duplicate/skipped sequences, oversized bodies, and reserved bytes fail
  closed before semantic admission. A mismatched concrete kind has no alternate
  schema fallback; truncated bodies remain bounded I/O failures and malformed
  Protobuf is a typed decode failure. Evidence conversion separately rejects a
  missing event payload, missing receipt action evidence, and an unknown clock
  enum rather than accepting proto3 defaults. Manifest tests accept the exact compiled
  evidence-store limit, reject either zero dimension, and retain the exact
  requested/maximum product on over-capacity failure. Missing executables,
  directory-valued executable paths, file-valued working directories, and
  file-valued runtime roots are rejected by typed configuration errors before
  endpoint creation or child spawn.
- `kinetra-platform` creates one exact `0700` generation directory and `0600`
  Unix socket, launches an absolute executable with cleared environment,
  explicit working directory, null standard streams in control mode, and no
  shell.
- The OS `Child` is handed to a private monitor only after its thread exists;
  handshake failure, explicit shutdown, and public `WorkerSession` drop all
  drive termination and reaping paths.
- Injected supervisor entropy failure returns typed `Identity(Entropy)` through
  the public spawn boundary before a generation directory or child exists; the
  all-zero identity cases likewise fail without timestamp or PID fallback.
- The worker samples distinct monotonic-control and simulation clock identities
  plus its session identity before readiness and validates
  challenge, role, runtime, generation, protocol, canonical manifest digest,
  queue budgets, and body bounds.
- Worker endpoint identity is validated before socket connection or runtime and
  device creation. Injected entropy failure, zero control clock, duplicate
  control/simulation clocks, and zero Session each return their exact typed
  pre-ready error even though the configured socket does not exist, proving no
  I/O fallback path was reached. A re-executed integration-test child injects
  the failing identity source, asserts typed `Identity(Entropy)` inside that
  child before socket access, and is waited and reaped by its parent test; the
  production worker exposes no deterministic or failing entropy selector. Real
  dependency-free children independently
  return a wrong challenge, runtime identity, role, and build, or a zero
  `SessionId`; the parent rejects each before readiness, waits for the child,
  and removes the exact generation endpoint. A child that exits before opening
  the private socket is classified as `EarlyExit`; a child that reads `Hello`
  and exits before `HelloAccepted` yields typed EOF startup failure. Both are
  reaped and cleaned before the error returns. A child that instead stalls
  after reading `Hello` reaches the exact handshake deadline, is reported as
  `HandshakeTimeout` rather than generic socket I/O, and is killed, waited, and
  cleaned before the error returns.
- Readiness now includes one bounded typed capability-discovery exchange after
  `HelloAccepted`. The worker ingress admits exactly one `DiscoveryRequest` into
  a preallocated one-slot SPSC lane, the sole egress writer returns the exact
  `DiscoverySnapshot`, and the parent verifies its correlation and digest
  against the handshake declaration before exposing `WorkerSession`. A wrong
  digest or missing response is a reaped pre-ready mismatch/timeout; a duplicate
  request or Move before discovery fails closed without reaching control.
- The discovery digest no longer reuses the handshake configuration digest and
  is no longer trusted merely because a worker repeats it consistently.
  `CapabilityManifest` canonicalizes and bounds the actual capability/skill
  descriptors (64 capabilities, 64 skills, 16 requirements per skill), rejects
  duplicate identities and unknown dependencies, and produces a typed
  `CapabilityDigest`. `ProcessConfig` carries the independently constructed
  expected digest; both `HelloAccepted` and `DiscoverySnapshot` must match it.
  A dependency-free child that consistently advertises and discovers the same
  wrong manifest is rejected and reaped before readiness. Order-independence,
  semantic sensitivity, exact collection limits, and the deterministic worker's
  known SHA-256 value have direct tests.
- The actuator owner uses a private `GenerationIdentityAllocator` that reserves
  `InvocationId` and `ExecutionId` only as one complete pair. A boundary test
  starts at `u128::MAX - 1`, issues the final two distinct identities exactly
  once, and then remains exhausted. Starting at the lone final value returns
  `IdentityExhausted` twice without exposing a partial invocation identity,
  creating runtime/Authority state, or permitting wraparound.
- A named worker control thread owns `MotionControlLoop`, the Skill/runtime
  state, and the simulated device for their complete active lifetimes. A
  reader-only ingress owner and writer-only evidence-egress owner communicate
  through separate preallocated critical, lease, discovery, invocation,
  evidence-credit, evidence-status, response, evidence, and protocol-state SPSC lanes. Socket
  I/O and evidence-ACK processing never run on the actuator-owning thread.
- The SPSC adapter now returns typed `Full` and `Abandoned` push failures and
  rejects a push when its consumer is already abandoned, rather than reporting
  success for an orphaned ring-buffer slot. Exact
  one-slot tests prove critical, lease, discovery, evidence-credit, and evidence-status
  saturation returns `LaneFull` without waiting or overwriting, and an
  abandoned evidence-status consumer terminates egress and closes the process
  boundary. A full ACK-retention status lane also sets one preallocated,
  one-shot atomic fault signal before egress closes the socket. The control
  owner consumes that signal exactly once, distinguishes it from ordinary
  `SessionEnded`, records `RecordingDegraded`, starts bounded fallback, and
  emits no later normal-policy dispatch. A control-level test caught and
  prevents a persistent-level implementation that repeatedly restarted
  fallback until recorder overwrite. Egress owns a
  cloned liveness descriptor guarded across normal return, typed error, and
  panic: it shuts down the socket before returning or resuming a panic, waking
  the blocking ingress owner so no internally failed worker remains falsely
  ready. A mid-cycle egress loss latches `ParentLost` and injects
  `SessionEnded` at most once, preventing repeated fallback restarts and
  recorder overwrite. Coordinator tests distinguish
  early control error from control panic;
  a real worker given a wire-valid but execution-invalid deadline exits with
  its actual code, is reaped, retains no fabricated terminal stream, and cleans
  the generation endpoint.
- One typed `MoveTo` request executes through Skill proposal, Capability,
  Authority, intent safety, Policy, command safety, local device dispatch,
  observation, Verification, and a verified result. The deterministic target
  produces a 45-event physical execution spine. Three accepted session
  renewals add explicit `WatchdogHeartbeat` evidence, yielding 48 real recorder
  events streamed in 17 bounded batches plus a separate verified success
  receipt; no synthetic milestone or terminal event is created.
- The reader timestamps a complete Move or SessionHeartbeat frame in the
  worker's advertised monotonic control clock. Admission and renewal preserve
  that source time while recording the separate simulation-clock application
  time. Replay validates both timelines, the exact current lease deadline,
  strict extension, and the exclusive expiry boundary. A cross-clock dispatch
  fails closed unless its exact execution cycle first consumed a healthy
  external-watchdog check.
- The actuator owner emits a `WorkerHeartbeat` only after every fourth
  completed physical control cycle. The parent accepts only strictly advancing
  counters before its exclusive one-second deadline; evidence traffic alone
  cannot refresh it. Each accepted worker heartbeat causes one parent
  `SessionHeartbeat`, so session ownership is renewed only by observed control
  progress. The normal six-cycle motion proves counters 4, 8, and 12.
- The normal motion path advances one phase-matched `Dispatch`, `Observe`, or
  `Verify` operation per worker cycle and emits only that operation's event
  delta. Cancellation, producer abandonment, and evidence pressure preempt
  normal work and enter runtime-owned controlled-stop paths.
- The V1 schema gives every payload emitted by the deterministic worker an
  explicit closed Protobuf representation. Decode reconstructs typed core
  events, rejects absent fields, zero/wrong-width identities, unknown enums,
  non-finite values, clock substitution, and incoherent constructors.
- Cancellation request, fallback start, fallback verification, terminal event,
  and failed/interrupted/cancelled terminal-receipt DTOs now round-trip through
  the same explicit conversion layer; no opaque failure payload was added.
- The parent binds success evidence to the worker's advertised simulation
  clock, verifies the exact
  deterministic event spine and all six dispatch cycles, copies each bounded
  delta into generation-owned storage, and only then returns a cumulative
  `EvidenceAck` for that exact batch boundary. The final receipt is checked
  against the assembled stream before its ACK. ACKs name the episode, and the
  worker evidence window rejects another episode, regression, a skipped batch
  boundary, or a sequence beyond what was sent.
- The evidence window has an explicit 64-event capacity proof: a 45-event
  physical execution spine, a six-event maximum control-cycle burst, a
  twelve-event controlled-stop and terminal burst, and one recording-degraded
  marker. Session-renewal evidence is emitted and ACKed as its own bounded
  delta during the normal path. Saturation never overwrites an unacknowledged
  transport event. Crossing the 45-event normal-progress
  watermark latches exactly one `RecordingDegraded` trigger, closes admission,
  and leaves the reserved tail available for stop, observation, verification,
  and the recording-stage terminal receipt. A control-boundary test also
  preloads all 64 unacknowledged event credits and proves a coherent 65th event
  returns typed evidence failure without entering the egress lane or changing
  the exact full-window count. A worker motion test constructs the same trusted
  admission path with a deliberately undersized test recorder and proves an
  overwritten, not-yet-exported admission event is detected before any delta
  can be returned.
- Exact dependency candidates are pinned with reviewed features. `prost-build`
  is development-only; ordinary builds run no code generator or downloader.
- The committed `wire.rs` is now the unmodified output of `prost-build 0.14.4`
  driven by exact `libprotoc 35.1`, rather than a manually bootstrapped DTO.
  The explicit `generate` example canonicalizes the supplied executable,
  rejects every other compiler version, generates only into a newly reserved
  temporary directory, and compares output byte-for-byte by default. Updating
  the committed file requires a separate explicit `--write`, followed by the
  non-mutating check. The module boundary skips formatting and generated-only
  Clippy style lints so neither tool silently rewrites the pinned raw output.
- Official v35.1 release-asset SHA-256 values are committed for macOS and Linux
  on ARM64 and x86-64. The current macOS ARM64 archive was downloaded from the
  official GitHub asset API, matched its published
  `193289af0470c6a1aada357d4fba0bbf8d78bfaac8b5e42ca30af2ef75583de2`
  digest, extracted as a native ARM64 executable, and reported exact
  `libprotoc 35.1`. Normal builds neither trust `PATH` nor provision this tool.
- Current tests cover exact handshake, 48-event/17-batch receipt round trips,
  the unchanged 45-event physical spine, three worker heartbeats and three
  dual-clock session renewals, identity, clock, embedded-execution and
  verification-metric tampering, retained evidence
  acknowledgement, exact capability discovery, clean reaping, public-session
  drop cleanup, zero identity
  rejection, frame corruption classes, queue saturation, abandonment, and
  100,000-item SPSC wraparound ordering. New process tests prove that heartbeat
  and cancellation are rejected before acceptance, accepted cancellation emits
  contiguous cancellation/fallback/terminal evidence before ACK-gated drain,
  discovery digest mismatch/timeout never reaches readiness, loss of the parent
  socket during an accepted execution settles through the
  local terminal path before worker exit, and deliberately withheld ACKs cross
  the live-motion watermark without blocking the control loop. The latter
  retains and causally replays the exact recording-degradation marker,
  controlled-stop evidence, and `Recording/RecordingDegraded` terminal receipt
  before accepting deferred ACKs and draining.
- A separately compiled, dependency-free process fixture completes the exact
  handshake, accepts one invocation, reports four completed control cycles,
  and then emits no further bytes. The real supervisor reaches the exclusive
  heartbeat deadline, returns `WorkerHeartbeatTimeout`, classifies the
  generation as `HeartbeatTimeout`, kills and waits for the child, removes the
  private generation directory, and retains the active `ExecutionId`, last
  worker-progress counter, and exact partial inbound/outbound watermarks. The
  failure path now updates these watermarks as frames are validated rather than
  reconstructing them only after successful completion.
- The same real-process fixture separately aborts, panics, or emits a header
  with non-zero flags after the accepted heartbeat has been answered. EOF gets
  one fixed 50 ms child-exit observation window: an already exiting abort is
  `Abnormal`, a Rust panic is `ExitCode(101)`, while a still-live malformed
  sender is `ProtocolFailure` and is forcibly killed. All three paths preserve
  partial progress, fabricate no terminal outcome, clean the generation
  directory, and observe the child reaped.
- Raw process-boundary tests now cover parent disappearance in both lifecycle
  states: an idle worker exits cleanly immediately after its accepted discovery
  socket reaches EOF, while an active worker completes its local verified stop
  and then exits. Neither case relies on a later heartbeat timeout, retry, or
  post-mortem receipt from the dead parent.
- An idle fixture that acknowledges readiness but ignores graceful shutdown is
  killed at the configured 50 ms drain deadline and returns
  `ForcedTermination` with the exact partial protocol sequences. A separate
  development-mode fixture writes 4,096 bytes to each diagnostic stream;
  dedicated drain threads account for the configured 128-byte allowance
  independently, report exactly 3,968 truncated bytes for stdout and stderr,
  and still permit a clean protocol drain. The calculation keeps only bounded
  counters and a fixed 1 KiB read buffer rather than allocating from the
  caller-supplied byte limit; a `usize::MAX` limit has a direct regression test.
  Control-qualified mode remains connected to null.
- An injected panic inside private monitor logic is caught outside the scope
  that owns `Child`; the outer guard kills, waits, retains the actual exit
  status, reports `reaped = true`, and cleans only its exact generation path.
  A real abort-followed-by-restart test then reuses the same runtime root with
  a caller-selected second spawn: generation and parent clock change, the new
  worker samples fresh control/simulation clocks and Session, no invocation is
  replayed automatically, and a reused generation-local `ExecutionId` remains
  separated by runtime-generation provenance.
- A real fault fixture now sends one valid `SkillInvoked` event, waits until the
  parent has emitted the exact cumulative ACK, and then aborts. The resulting
  `WorkerLossReceipt` exposes that bounded event prefix with its runtime and
  generation provenance, exact event/ACK watermarks, and no terminal claim.
  `CausalReplay::replay_interrupted_by_worker_loss` validates the retained
  prefix before returning `EvidenceInterruptedByWorkerLoss`; corruption or a
  missing target execution still returns its more specific replay error. A
  paired adversarial fixture appends an invalid second event to the same batch
  and proves that no event from the rejected, unacknowledged batch enters the
  trusted retained prefix.
- Process reaping is isolated behind a private `ChildOwner` contract. Injected
  kill and wait failures prove that a failed first termination attempt keeps
  the owner alive and retries at a fixed 5 ms interval until an exit status is
  collected. During that interval `WorkerSession::shutdown` can return a
  `SupervisionIndeterminate` receipt with `reaped = false`; the detached private
  monitor continues owning the real `Child`, later reaps it, joins diagnostic
  drains, and only then removes the generation directory. Interim diagnostic
  counts are explicitly marked incomplete so zero cannot be mistaken for a
  final no-truncation claim. Pre-session failure paths instead retain ownership
  synchronously until reaping because no public session exists to receive an
  interim report.
- Endpoint cleanup now returns fixed-size `CleanupDiagnostics` for the exact
  generation socket and directory. `WorkerLossReceipt` uses the closed state
  `CleanupStatus::Pending | Complete`, so an interim supervision report cannot
  present zero flags as completed cleanup. An injected non-file socket path and
  non-empty generation directory prove both failures are retained while the
  original `ForcedTermination` classification and reaped status remain
  unchanged; normal final receipts prove complete zero-failure cleanup. Startup
  failure uses `SpawnError::Cleanup { primary, diagnostics }` only when cleanup
  itself fails, preserving the original typed cause inside the wrapper. A real
  mismatched-handshake child leaves a deliberate directory blocker and proves
  it is reaped while both the primary `HandshakeMismatch` and exact directory
  cleanup failure remain observable.
- Endpoint construction now applies the same bounded cleanup wrapper to socket
  length, bind, permission, and nonblocking-configuration failures after the
  generation directory has been created. Exact-limit tests prove an overlong
  socket path removes only the newly created empty generation directory, while
  a pre-existing generation directory returns typed collision evidence and its
  foreign ownership marker is neither deleted nor reused.
- `WorkerSession::start_move` returns a `PendingMove` whose result can be awaited
  on one caller thread while another owns a cloned, capability-limited
  `MoveCancellationHandle`. Cancellation is a bounded non-blocking enqueue and
  can be requested exactly once across all handle clones. The monitor waits for
  `InvocationAccepted`, binds the queued signal to that exact worker-created
  `InvocationId`, and alone writes the protocol request; callers receive no
  device, policy, permit, socket, or child-process capability.
- The public one-invocation budget is represented by a shared typed
  `Available -> Pending -> Exhausted` slot. A second request while the first is
  queued, accepted, executing, or awaiting its terminal evidence ACK returns
  `Busy` before allocating channels, identity, Authority, permit, or execution
  evidence. Only the monitor that has completed or failed the first transaction
  publishes `Exhausted`; subsequent requests then return `BudgetExhausted`.
  A command that was never queued atomically releases its temporary claim.
- One permanent parent reader owns blocking frame decode and forwards only
  complete frames through an eight-slot bounded queue. This lets the monitor
  poll cancellation at a one-millisecond interval without applying a timeout
  halfway through a frame. A bounded burst window and 100-microsecond full-queue
  retry prevent evidence ACK starvation while an explicit stop flag plus socket
  shutdown guarantees reader teardown cannot strand process ownership. During
  graceful shutdown, already-in-flight heartbeats are accepted only while they
  retain the completed invocation correlation and strictly advance the last
  observed cycle; they never renew the settled execution lease.
- The bounded monitor command queue now holds exactly one invocation and one
  concurrent shutdown request. The monitor polls shutdown during both
  acceptance and active evidence collection. If shutdown wins before
  `InvocationAccepted`, the worker emits `WorkerDraining` without allocating an
  `InvocationId`, `ExecutionId`, Authority, permit, device dispatch, or event;
  the pending caller receives typed `InvocationError::Draining`. If acceptance
  wins, shutdown is bound to the active execution, produces an exact
  `Cancelled/Shutdown` receipt, ACKs its complete terminal stream, and only
  then accepts `WorkerDraining` and a reaped clean exit.
- Worker ingress remains alive in draining state for only the existing
  invocation's lease responses and evidence ACKs. It rejects new moves,
  cancellation changes, and duplicate shutdown. The actuator owner boundedly
  drains its two-slot critical lane before evidence-credit state, so shutdown
  cannot be overtaken by a terminal ACK. Lease replies received after
  cancellation dispatch are consumed without inserting a timestamp-regressing
  heartbeat into the already-timed fallback sequence.
- Once the one-invocation budget reaches zero, both verified and cancelled
  executions now follow the same terminal-ACK-gated automatic drain. The parent
  monitor awaits that exact drain instead of racing it with a second graceful
  shutdown request, and validates `Requested` separately from automatic
  `BudgetExhausted | EvidencePressure`; an unknown enum is a reaped protocol
  failure.
- Real-process tests prove public concurrent cancellation returns a complete
  `Cancelled/CallerRequested` terminal receipt whose retained events pass
  `CausalReplay`; a second handle clone is rejected as already requested. A
  cancellation racing after immutable terminal evidence for the same invocation
  is harmless, while wrong identities remain protocol failures. Success and
  non-success outcomes are distinct typed variants rather than transport
  errors, and terminal evidence is validated and cumulatively ACKed before it is
  exposed.
- Additional real-process tests cover both shutdown races: a dependency-free
  fixture proves pre-accept drain has no execution identity or evidence, while
  a protocol-level test waits for the real worker's exact
  `InvocationAccepted` before sending shutdown and proves replayable shutdown
  terminal evidence, ACK-gated drain, the shutdown correlation, and clean
  reaping without scheduler timing assumptions.
- The runnable `kinetra-supervisor` demo now performs the actual supervised
  vertical slice instead of stopping after readiness: it invokes one typed move,
  waits outside the worker control path for retained events and a verified
  receipt, then drains and reports the reaped generation. Its dependency graph
  remains unchanged and contains no runtime, simulator, model, or device crate.

## Failure-matrix traceability

Every row in the approved proposal's V0.4.0 failure matrix has a named direct
test or a named pair of boundary tests below. “Proven” means the asserted result
matches the proposal row; it does not extend the simulated-device qualification
to real hardware.

| Proposal scenario | Direct evidence | Status |
|---|---|---|
| Supervisor entropy failure or all-zero identity | `supervisor_entropy_failure_is_typed_before_directory_or_child_creation`; `zero_generation_is_a_typed_pre_spawn_failure`; `identity::all_zero_generation_fails_closed` | Proven |
| Worker clock-identity entropy failure | `worker_entropy_failure_is_typed_inside_a_reaped_child`; endpoint zero/duplicate-clock tests | Proven |
| Generation-local ID counter exhaustion | `final_complete_identity_pair_is_issued_once_then_exhausted`; `incomplete_final_pair_exhausts_without_issuing_partial_identity` | Proven |
| Socket path too long or runtime directory collision | `overlong_socket_path_removes_only_newly_created_generation_directory`; `generation_directory_collision_is_typed_and_never_reused_or_deleted` | Proven |
| Exact endpoint cleanup fails | `cleanup_failure_is_bounded_diagnostic_and_preserves_process_outcome`; `failed_handshake_preserves_primary_error_and_bounded_cleanup_diagnostic` | Proven |
| Invocation/event budget product invalid | manifest exact-limit, zero-capacity, and over-capacity tests | Proven |
| Missing executable | `missing_executable_is_rejected_before_other_spawn_configuration`; directory-as-executable test | Proven |
| Child exits before handshake | `child_exit_before_connect_is_typed_reaped_and_cleaned`; `child_exit_before_handshake_is_typed_reaped_and_cleaned` | Proven |
| Wrong challenge/runtime/role/build/capability manifest | `challenge_runtime_role_build_and_session_mismatches_never_become_ready`; self-consistent unexpected-capability process test | Proven |
| Unsupported protocol major | `fixed_preamble_fields_fail_closed` | Proven |
| Wrong magic/header length/flags/reserved bytes | `fixed_preamble_fields_fail_closed`; `oversized_body_and_reserved_bytes_fail_during_header_validation` | Proven |
| Duplicate/skipped/exhausted sequence | duplicate/skipped-sequence tests; `sequence_does_not_wrap` | Proven |
| Unknown header message kind | `fixed_preamble_fields_fail_closed` | Proven |
| Header kind and concrete body disagree | `concrete_body_kind_never_falls_back_to_an_alternate_schema` | Proven |
| Oversized/truncated/malformed frame | exact body-limit, truncated-body, malformed-Protobuf, and live-malformed-child tests | Proven |
| Missing/unknown required body value | `boundary_decoder_rejects_tampered_identity_clock_and_metrics`; `unknown_worker_drain_reason_is_a_reaped_protocol_failure` | Proven |
| Full invocation lane | `invocation_slot_distinguishes_pending_from_consumed_budget`; normal supervised `Busy` assertion | Proven |
| Heartbeat/cancel before acceptance | `heartbeat_and_cancellation_before_acceptance_fail_the_generation` | Proven |
| Shutdown overtakes pending invocation | `shutdown_overtakes_pending_invocation_without_allocating_execution_identity` | Proven |
| Next invocation before prior terminal ACK | typed pending-slot `Busy` test plus terminal-ACK-gated exhaustion in `supervised_worker_handshakes_and_is_reaped` | Proven |
| Critical lane overflow/abandonment | `full_critical_lane_fails_ingress_without_waiting_or_overwriting`; lane abandonment tests | Proven |
| Lease/evidence-credit lane overflow | exact full-lease and full-evidence-credit ingress tests | Proven |
| Evidence-status cannot publish | full/abandoned status-lane tests; `evidence_status_failure_stops_normal_dispatch_and_exits_boundedly` | Proven |
| Evidence crosses normal watermark | `crossing_watermark_requires_stop_but_preserves_the_reserved_tail`; blocked-ACK process test | Proven |
| Evidence reserve is exhausted | `full_window_rejects_another_event_without_overwrite`; `exhausted_evidence_reserve_rejects_unsent_event_without_lane_mutation` | Proven |
| Unsent runtime event is overwritten | `overwritten_unsent_admission_event_fails_before_delta_export`; recorder overwrite/loss tests | Proven |
| Evidence ACK skips/regresses/exceeds sent range | evidence-window acknowledgement boundary tests | Proven |
| Parent cannot retain or stops acknowledging | `blocked_ack_crosses_watermark_and_retains_recording_failure_tail` | Proven |
| Worker heartbeat at exclusive deadline | `worker_heartbeat_deadline_is_exclusive_and_only_progress_renews_it`; stalled-child process test | Proven |
| Session heartbeat at exclusive deadline | `control_clock_watchdog_expires_at_exact_deadline_and_retains_both_clocks` | Proven |
| Parent exits while worker idle | `idle_worker_exits_cleanly_when_its_parent_connection_disappears` | Proven |
| Parent exits during simulated motion | `active_worker_settles_and_exits_after_parent_socket_loss` | Proven |
| Child panic or abort | `child_abort_and_panic_are_distinct_from_protocol_failure_and_are_reaped` | Proven |
| Parent monitor logic panics | `outer_guard_reaps_child_after_monitor_logic_panics` | Proven |
| Worker control/I/O thread panics or returns | worker-thread coordinator and egress liveness tests; real control-owner early-error test | Proven |
| Child ignores graceful shutdown | `child_ignoring_graceful_shutdown_is_killed_and_reaped_at_deadline` | Proven |
| Public session is dropped | `dropping_public_session_still_cleans_generation_directory` | Proven |
| OS kill/wait call fails | injected reaper failure tests; indeterminate-report ownership test | Proven |
| Worker exits after complete terminal event | normal and public-cancellation process receipts assert complete streams | Proven |
| Worker exits before terminal event | partial-evidence abort and invalid-unacknowledged-batch tests | Proven |
| Supervisor itself dies | idle and active raw parent-socket-loss tests | Proven |
| Restart after failure or supervisor replacement | `explicit_restart_uses_fresh_generation_clocks_and_session_without_replay` | Proven |
| Saturated/blocked egress | blocked-ACK process test plus all four exact one-slot saturation tests | Proven |
| Native diagnostic flood | `development_diagnostics_are_drained_and_truncated_at_exact_limits`; null-mode process tests | Proven |
| Mixed/backdated clocks | core time/state tests, runtime control tests, and boundary decode tampering test | Proven |

The mandatory discovery readiness barrier is an implementation clarification of
the proposal's closed V1 protocol, not a forty-sixth failure-matrix scenario.
`invalid_or_missing_discovery_snapshot_never_becomes_ready` plus the duplicate-
discovery and move-before-discovery ingress tests directly prove its mismatch,
timeout, ordering, and single-request behavior.

## Acceptance-criteria traceability

All eighteen V0.4.0 acceptance criteria now have direct implementation and
test evidence. “Proven” remains limited to the proposal's simulated-device
qualification; it is not a real-hardware or hard-real-time claim.

| Criterion | Direct evidence | Status |
|---|---|---|
| 1. Supervisor has no runtime, simulator, ONNX, device adapter, or motion HAL | Stored normal dependency tree below; normal/all-feature tree equality; architecture metadata check | Proven |
| 2. Worker control thread owns the trusted loop and one simulated device | `spawn_control`; `ActiveMotion`; complete supervised motion process test | Proven |
| 3. A control cycle performs no synchronous external I/O or inference | Separate ingress/egress owners and preallocated SPSC lanes; phase-matched cycle tests | Proven |
| 4. Only typed non-privileged protocol values cross the boundary | Closed V1 schema, parent-anchored canonical capability discovery, and explicit conversion layer; malformed, self-consistent wrong-manifest, and concrete-kind boundary tests | Proven |
| 5. Clock kind and instance identity remain explicit and incomparable | `ClockDomain` tests; dual-clock session/watchdog tests; boundary clock-tampering test | Proven |
| 6. Retained evidence and replay bind runtime/generation provenance | `WorkerLossReceipt`; partial-prefix replay tests; explicit restart provenance test | Proven |
| 7. Every external or retained collection has a tested bound | Exact frame, queue, capability-manifest, budget, evidence, diagnostic, restart, and identity-limit tests | Proven |
| 8. Preamble and identity validation precede domain conversion | Fixed-preamble mutation tests; body-kind/decode tests; handshake mismatch process tests | Proven |
| 9. Observable process failures remain distinguishable | Abort, panic, protocol, heartbeat, forced termination, parent loss, and supervision-uncertainty tests | Proven |
| 10. Child loss without terminal evidence stays indeterminate | Partial-prefix abort tests and invalid unacknowledged-batch rejection | Proven |
| 11. Every `Child` remains privately owned until reaped | Startup, shutdown, panic, drop, and injected kill/wait ownership tests | Proven |
| 12. Restart creates fresh generation-scoped authority without replay | `explicit_restart_uses_fresh_generation_clocks_and_session_without_replay` | Proven |
| 13. Deterministic simulation proves execution and bounded loss handling | Normal 45-event spine; session-loss verified stop; idle/active parent-loss tests | Proven |
| 14. ACK/watermark rules retain the maximum stop tail | Evidence-window exact-limit tests; blocked-ACK process test; reserve-exhaustion test | Proven |
| 15. Diagnostics are null in control mode and bounded in development | Control-mode launch tests; `development_diagnostics_are_drained_and_truncated_at_exact_limits` | Proven |
| 16. Kinetra contains no unsafe Rust and dependency unsafe is recorded | Workspace source scan; exact dependency source/feature audit below | Proven |
| 17. Rust 1.85 and dependency boundaries remain intact | Rust 1.85 gates; architecture metadata check; stored supervisor tree below | Proven |
| 18. Formatting, compile, lint, tests, docs, schema, metadata, process, and runnable-demo gates pass | Verification snapshot below, including 406 tests, byte-for-byte protoc 35.1 regeneration, and the supervised demo | Proven |

## Verification snapshot

The following implementation gates passed on 2026-09-03:

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace --all-targets`
- `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps`
- `cargo +1.85.0 check --workspace --all-targets`
- `cargo +1.85.0 clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo +1.85.0 test --workspace --all-targets`
- `RUSTDOCFLAGS='-D warnings' cargo +1.85.0 doc --workspace --no-deps`
- `cargo package --workspace --allow-dirty --no-verify` for all nine packages
- `python3 tools/check_architecture_metadata.py` for all nine workspace crates
- a source scan confirming that no Rust source contains an `unsafe` token
- `cargo deny --locked check -D warnings licenses bans sources`
- `cargo audit --db <exact-official-commit> --no-fetch --deny warnings`
  against the current RustSec repository commit
- `cargo run -p kinetra-protocol --example generate -- --protoc <verified-protoc-35.1>`
  for byte-for-byte committed DTO verification
- `cargo run -p kinetra-supervisor -- <absolute-worker-path>` for the runnable
  supervised vertical slice

The stable and Rust 1.85 workspace runs each pass all 406 current tests,
including 30 process-boundary tests and injected kill/wait ownership faults.
All nine Cargo package archives also build successfully with explicit internal
`0.4.0` dependency versions and inherited `MIT OR Apache-2.0` metadata. Cargo's
expected missing-repository warning remains because no repository URL has been
selected; no registry publication is claimed.
The supervised binary demo independently completed one 48-event move with
`Verified`, a stationary observation, `Clean` process exit, and `reaped=true`.
The complete cross-process test binary was also run ten consecutive times with
its tests executing in parallel after replacing a scheduler-timed active
shutdown assumption with the exact `InvocationAccepted` protocol barrier; all
ten runs passed. Ordinary fixture handshakes use a still-bounded ten-second test
budget so concurrent fixture compilation cannot masquerade as a worker fault,
while the dedicated stalled-handshake and ignored-shutdown proofs retain their
exact 50 ms deadlines.

Clippy passes on both the installed stable Rust 1.96 and exact Rust 1.85.0
toolchains with warnings denied and narrow documented compatibility allowances
that preserve typed, allocation-free core and control-path values.

The current `Cargo.lock` SHA-256 is
`d140cae26bbe2e9a36bb074246089280df656340a5ae84226e18c2faf86f6f41`.
Normal and all-feature `kinetra-supervisor` trees are identical and contain
only `kinetra-core`, `kinetra-platform`, `kinetra-protocol`, and their protocol,
entropy, queue, and digest dependencies; no runtime, simulator, ONNX, or device
adapter is present. The workspace has no duplicate normal dependency versions,
and `cargo deny --locked check -D warnings licenses bans sources` passes with
crates.io as the only external source and only `Apache-2.0`, `ISC`, `MIT`, and
`Unicode-3.0` accepted from the resolved license expressions.

The exact crates.io source checksums retained by that lockfile for the five
approved V0.4.0 candidates are:

| Package | Cargo.lock checksum |
|---|---|
| `prost 0.14.4` | `528ac67416ff8646872a3c02cad9cc4ee5dc9f9540c9b10771855c95cb2e5ae1` |
| `prost-build 0.14.4` | `03da047801ff44bb6a4d407d4860c05fd70bb81714e6b2f3812603d5b145b042` |
| `rtrb 0.4.0` | `9278fb35b3e730abe136e9b395b5b81b96d06b9f5478a50f0c8430a2237b22de` |
| `getrandom 0.4.3` | `300e883d756b2e4ec94e02791f39b04b522276138852cfc41d9fb7e904106099` |
| `sha2 0.11.0` | `446ba717509524cb3f22f17ecc096f10f4822d76ab5c0b9822c5f9c284e825f4` |

Miri is not available for the installed stable or Rust 1.85 toolchains, and no
installed toolchain currently supplies the component. It is therefore recorded
as unavailable under the proposal's “Miri where available” condition, not as a
passing test. The exercised queue evidence remains the exact one-slot
saturation and abandonment cases plus the 100,000-item cross-thread wraparound
ordering test.

The stored normal/all-feature `kinetra-supervisor` tree is:

```text
kinetra-supervisor v0.4.0
├── kinetra-core v0.4.0
├── kinetra-platform v0.4.0
│   ├── getrandom v0.4.3
│   │   ├── cfg-if v1.0.4
│   │   └── libc v0.2.189
│   ├── kinetra-core v0.4.0
│   ├── kinetra-protocol v0.4.0
│   │   ├── kinetra-core v0.4.0
│   │   ├── prost v0.14.4
│   │   │   ├── bytes v1.12.1
│   │   │   └── prost-derive v0.14.4
│   │   │       ├── anyhow v1.0.104
│   │   │       ├── itertools v0.14.0
│   │   │       │   └── either v1.18.0
│   │   │       ├── proc-macro2 v1.0.107
│   │   │       │   └── unicode-ident v1.0.24
│   │   │       ├── quote v1.0.47
│   │   │       └── syn v2.0.119
│   │   └── sha2 v0.11.0
│   │       ├── cfg-if v1.0.4
│   │       ├── cpufeatures v0.3.1
│   │       │   └── libc v0.2.189
│   │       └── digest v0.11.3
│   │           ├── block-buffer v0.12.1
│   │           │   └── hybrid-array v0.4.14
│   │           │       └── typenum v1.20.1
│   │           └── crypto-common v0.2.2
│   ├── rtrb v0.4.0
│   └── sha2 v0.11.0
└── kinetra-protocol v0.4.0
```

The RustSec Git transport still fails before fetch, so the refresh does not rely
on the stale local checkout. The official GitHub API identified
[`5a0ebedfe8bdd2e295b171f4162f8c977bcad9a5`](https://github.com/RustSec/advisory-db/commit/5a0ebedfe8bdd2e295b171f4162f8c977bcad9a5)
as the current advisory-database commit. Its exact official source archive was
downloaded into a temporary directory, and `cargo audit 0.22.2 --no-fetch
--deny warnings` passed all 75 locked dependencies against all 1,239 advisories.
The temporary audit directory was moved to Trash after the check.

The official macOS ARM64 `protoc-35.1` archive was downloaded again for this
gate, matched the committed
`193289af0470c6a1aada357d4fba0bbf8d78bfaac8b5e42ca30af2ef75583de2`
SHA-256, reported `libprotoc 35.1`, and reproduced committed `wire.rs`
byte-for-byte in non-writing mode. Its temporary directory was then moved to
Trash.

## License and publication boundary

The product owner selected `MIT OR Apache-2.0` with copyright attributed to
`Kinetra Contributors`. Canonical `LICENSE-MIT` and `LICENSE-APACHE` texts are
present, every workspace crate inherits the SPDX expression, every internal
path dependency has an explicit `0.4.0` version, and `deny.toml` turns the
dependency-license allowlist into a warnings-denied release gate.

The locked third-party metadata has been enumerated rather than inferred. Its
available license paths reduce to `MIT`, `Apache-2.0`, `ISC`, `Zlib`,
`Unlicense`, and the required `Unicode-3.0` term; target-specific expressions
that also offer LGPL or the LLVM exception have an MIT or Apache alternative.
The dynamically supplied native ONNX Runtime remains a separate deployment
license obligation documented by the V0.3 native audit. A source commit,
repository URL, hosted CI run, release tag, and registry publication remain
repository-owner publishing actions; they do not alter the completed V0.4.0
runtime contract and are not claimed by this local audit.

Future process-boundary emissions for model, plan, watchdog-expiry, deadline,
emergency-stop, or safety-failure variants must extend the explicit DTO set and
worker behavior together. Unsupported variants continue to fail closed; these
future variants are not current V0.4.0 emissions or an open acceptance item.

V0.4.1 MuJoCo work remains unauthorized until its separate checkpoint is
explicitly approved.


## Named rejection stages for verified simulator evidence, 2026-10-02

The existing deterministic-simulator verified-motion validator now returns
`Result<(), VerifiedEvidenceRejection>` instead of collapsing every failed join
into a boolean. Its exact acceptance predicates, 64-event bound, bounded cycle
scratch and trusted expected invocation/execution/target inputs are unchanged.
The process owner maps rejection to `InvocationError::VerifiedEvidenceRejected`,
retaining the nested error through `Error::source` and naming the stage in Display.
Non-success and gripper receipt paths keep their existing `EvidenceInterrupted`
behavior; this change does not claim diagnostic coverage for those paths.

The seven stages are stream integrity/time/sequence, fixed spine shape, semantic
join, watchdog renewal, authority/safety/permit/resource admission, indexed command
cycle and final completion/receipt join. `validate_verified_motion_evidence` exposes
the same bounded validator for offline diagnostics. It is only the already
qualified deterministic-simulator profile, not general runtime causal replay,
source authentication, live authority or another hardware/model profile. No clock,
transport, file, model or actuator is accessed by this diagnostic function. It
never treats a partial failure as verified success or relaxes the original gates.

The actual `supervised_worker_handshakes_and_is_reaped` acceptance fixture now
uses its real worker-created retained history and measured receipt to assert a
successful public validation and all seven rejection stages. Corruptions are only
local copies: empty/duplicate stream, an independently typed resequenced truncated
prefix, another invocation, another heartbeat session, another authority principal,
a changed first-cycle action, and an independently coherent later receipt that
contradicts the recorded verification time. The cycle error reports index 0.
Nested error/Display behavior is also asserted. No live command or child history
is altered to fabricate these negative cases. Existing fixture count is unchanged;
passing test counts alone do not describe these additional behavioral assertions.

No schema/version, dependency, crate or module-tree changes were made. The existing
2,883-line profile validator was assessed: these additions expose its current
checks with typed failure context rather than adding another domain/profile or
an application layer. Its architectural debt remains subject to the separately
pending host-replay proposal; that dependency/migration is not implemented here.
The 710-line session API retains process result/error contracts; the 2,379-line
worker test remains an existing cross-process fixture. Private test mutation helpers
were factored locally to satisfy Clippy's function-size gate, without new modules.

Final macOS required fmt/check/Clippy/tests/generation/metadata pass:
**1,461 tests / 32 groups**, zero failed/ignored, native ONNX enabled; metadata
passes 12 crates. Logs:
`/tmp/kinetra-evidence-stage-final-{fmt,check,clippy,test,generation,metadata}.log`.
Linux locked/offline full-workspace/all-targets check/tests pass:
**1,461 tests / 32 groups**, zero failed/ignored, native ONNX enabled. Logs:
`/tmp/kinetra-evidence-stage-linux-{check,test,build,native}.log`.
The entire 39-case supervised cohort additionally passed three Linux repetitions,
zero failed/ignored, in `/tmp/kinetra-evidence-stage-linux-supervised-repeat-{1,2,3}.log`.
Manifest `/tmp/kinetra-evidence-stage-linux-source-manifest.json` retains 300 unchanged
source/schema/artifact inputs, checked against final source after qualification.
Rebuilt native-bootstrap coordinate regression remains 48 events, Verified,
target 0.25 m, observed 0.255 m, stationary, Clean, reaped=true. Artifacts:
`/tmp/kinetra-evidence-stage-linux-native-evidence/`.
Owned network-none/private-IPC/read-only-source container
`b865dcd2feb50b3bb6ea7c5f89af7c6fa471e7ffe3e296d7e9a05f1432396840`
was stopped, removed and confirmed absent. No Linux fmt/Clippy claim is made.

The earlier one-off `EvidenceInterrupted` log contains no stage information and
cannot retroactively be diagnosed by this code. It was not reproduced in these
runs. This improves future rejection observability; it is not proof of the earlier
root cause or a fix for an identified scheduler/worker defect. Native visual
architecture is still pending approval, and no proposed vision module was created.
Actual perception, physical bench/safety, production IPC and full SDK/deployment
remain original complete-goal requirements. No real actuator was opened or commanded.
