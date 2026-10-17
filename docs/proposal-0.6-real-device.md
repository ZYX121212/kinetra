# Proposal: first real device through the trusted execution path

Status: hardware-adapter architecture boundary approved by the user on 2026-09-07; hardware identity pending.
Date: 2026-09-07.

## Current evidence and intended outcome

Kinetra implements typed skills/intents, authority, two-stage safety, finite
permits, simulated motion/gripper execution, observation verification and
causal replay. It has no physical device driver. Host-clock motion/model
execution is qualified at the execution-owner boundary; supervised host replay
remains gated by `proposal-0.6-host-replay-boundary.md`.

The next hardware milestone is one identified device receiving real commands
through the same trusted contracts and returning measured feedback. A protocol
emulator, write-only command demo, successful write syscall, simulation or
queued command acknowledgement cannot establish physical completion.

## Inputs needed before selecting a protocol implementation

Record the device/controller model, firmware/protocol version, connection and
host OS, units and calibration, physical travel/velocity/force limits, feedback
capabilities, independent stop/watchdog behavior, and the intended bench task.
Consult the manufacturer's current protocol documentation for this exact
hardware. Do not choose motor registers or a stop command by analogy with a
similar device. If no device has been chosen, select one with explicit feedback
and a documented autonomous communication-loss response before implementation.

## Proposed boundary for approval

Retain all existing core/runtime semantics and dependency direction. Introduce
one hardware adapter crate, `crates/kinetra-hardware`, with inward dependencies
on `kinetra-core` and a separately reviewed safe transport/vendor library. This
is a concrete device-I/O and platform dependency boundary; no separate crates
for each conceptual primitive are proposed. Never place a vendor dependency in
core/runtime/sim. Use `cargo add` for dependencies and update machine-readable
architecture metadata and its checker together.

The existing worker entrypoint selects the configured adapter before becoming
ready and owns it exclusively. Its assembly code may depend on the new adapter;
domain rules remain in runtime. Existing simulation modes remain available.
Any necessary worker device composition changes and the hardware transport
module layout will be specified against the chosen device before implementation.
No additional daemon, custom wire protocol, or public actuator handle is
proposed. Agent/Skill calls continue through the existing typed intent boundary.

The user explicitly approved this hardware-adapter boundary on 2026-09-07.
The initial crate implements a final gripper handoff/feedback guard using only
core contracts; no vendor protocol is selected and no hardware readiness is
claimed. Approval does not select hardware or qualify physical stopping.

## Implementation and qualification sequence

1. Freeze the exact device profile, valid feedback quantities, stop meaning,
   maximum command age and independent watchdog timeout. Reject a profile that
   cannot satisfy the requested domain contract; do not synthesize pose, force
   or stationary feedback from commanded values.
2. Implement startup-only connection/configuration and exclusive ownership.
   Read identity/configuration before readiness. Startup failure must leave the
   device unavailable. No background reconnect may restore old execution
   authority or silently enable motion.
3. Implement bounded control handoff and feedback acquisition. Keep one physical
   writer. If transport needs a dedicated I/O owner, transfer exclusive handle
   ownership to it with bounded typed mailboxes; define expiration and stop
   priority so delayed queued motion cannot run after cancellation. A queued
   request is distinct from device acceptance and physical completion.
4. Enforce command scope, local dispatch time, physical limits and device-side
   failure response. Keep sensor/source time intact and reject stale, malformed,
   foreign-device and incoherent feedback. Qualify live stage clocks and
   observation completion, including clock faults after I/O, for the chosen
   motion or gripper path.
5. Wire skills, permit-bound resource ownership, runtime safety and measured
   verification into worker execution. If exposed under supervised host mode,
   first implement and qualify the existing host-replay proposal; do not weaken
   deterministic-parent validation to admit new clocks or event shapes.
6. Add protocol fixtures/emulator tests covering partial frames, corruption,
   wrong identity, timeout, disconnect, bounded buffering, delayed acceptance,
   stale feedback and no duplicate/late movement after stop. These qualify
   software behavior only.
7. Run hardware acceptance: identity discovery, feedback-only sampling, one
   limited commanded motion, measured completion, controlled stop, physical
   E-stop, cable loss, worker kill, stale observation and restart. Record exact
   hardware/firmware, limits, timestamps, observed stopping behavior and retained
   Episode evidence. A disconnected host must report outcome uncertainty unless
   independent evidence establishes the physical result.
8. Run architecture metadata, format, workspace check, Clippy and all-target
   tests; run relevant native-worker checks for changed shared APIs. Publish
   the supported-device profile and repeatable bench instructions alongside the
   measured evidence. Mark only actually exercised hardware as qualified.

## Completion criteria

One documented hardware profile, one runnable trusted-path skill invocation,
measured feedback and a replayable receipt, bounded timing/ownership behavior,
and recorded failure-mode results. This milestone does not assert arbitrary
robot compatibility, functional-safety certification or production hard-real-
time operation. Model/Agent failure must never remove local stopping authority.
