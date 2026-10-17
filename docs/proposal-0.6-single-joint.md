# Proposal: a trusted single-joint execution slice

Date: 2026-09-08. Status: joint module boundary explicitly approved by the user on 2026-09-08.
Hardware candidate: one XL330-M288-T on a fixed unloaded bench; no purchase or
physical qualification is implied. Existing hardware-adapter approval remains
valid and is not being requested again.

## Problem and concrete outcome

The rotary actuator cannot truthfully implement planar pose or gripper
width/force contracts. The delivered read-only commissioning probe can identify
it, but a raw serial goal writer would bypass the product spine. Introduce one
bounded joint path, preserving Skill -> Intent -> Authority -> Intent Safety ->
Policy -> Command Safety -> Device -> Verification -> Receipt.

The first demonstration is a limited angle change followed by measured arrival
and stationary verification, with explicit cancellation, stale-state, host
lease/cadence, bus timeout and device-watchdog failure tests. No AI or model
wait belongs on control or device-I/O critical paths.

## Proposed files and dependency boundaries

- `kinetra-core/src/joint.rs`: validated angular quantities, signed angular
  velocity, measured current as a separate electrical quantity, joint
  intent/action/observation and bounded submission/completion contracts. Reuse
  core IDs, timestamp domains, state snapshots, safety approvals and generic
  finite execution permits. No serial or scheduling dependencies.
- `kinetra-runtime/src/joint.rs` and ordinary implementation/tests under that
  module: semantic skill admission, bounded rule policy, two-stage safety,
  local supervision, pending-ack/observation/verification phases and receipts.
  Reuse existing authority/resource/recording primitives. Keep existing planar
  and gripper interfaces unchanged.
- `kinetra-sim/src/joint.rs`: deterministic joint dynamics and asynchronous
  completion/failure fixture under exactly the same domain contract.
- Extend existing core event and runtime replay modules for typed joint stage
  evidence. Existing motion and gripper histories must continue to validate.
- Add vendor profile/owner implementations inside `kinetra-hardware`, keeping
  the current read-only codec. Vendor units, serial settings, watchdog behavior
  and exact model/firmware validation stay here. Extend worker assembly only
  after the local joint path is qualified. Add the inward worker-to-hardware
  dependency and machine-readable metadata in that integration change.

No new crate, ROS/Zenoh system, general workflow engine or device handle in
Agent/Skill/Model APIs is proposed. Protocol/wire/public-Agent changes must be
explicit and versioned when joint mode is exposed; do not overload gripper or
motion packet fields. The existing pending supervised-host replay proposal
remains a separate interface gate if this mode is exposed there.

## Required execution behavior

1. State carries original acquisition time, version, source, validity and exact
   device identity. Current is not torque or jaw force. Encoder discontinuity
   after mode/torque/restart establishes new state lineage, not an apparently
   continuous old pose.
2. First qualify velocity-control operation with a bounded position-seeking
   rule policy and explicit zero-velocity stop. Do not use a zero profile-speed
   setting as a stop command. Physical travel, speed, current and watchdog
   configuration must be commissioned and read back before readiness.
3. The control owner never waits synchronously for serial responses. A dedicated
   I/O owner in the same actuator process receives unique permitted tokens via
   bounded storage and returns typed completion evidence. Submission/queue
   acceptance is distinct from device ACK and measured outcome. No SDK call,
   blocking read, drain or thread join runs on the control path.
4. At most one ordinary request is in flight. Reserve a bounded stop path and
   invalidate queued older motion when cancellation or a stronger safety state
   arrives. Recheck identity, permit expiry and command age at physical handoff.
   An already started bus write cannot be retroactively cancelled; retain its
   uncertainty and settle through the subsequent stop path.
5. The I/O owner supervises control-session liveness as well as bus health.
   Continuous reads must not keep the device watchdog alive after control
   authority is lost. Independent device timeout remains the fallback for
   process/cable loss, not a fabricated host-issued stop receipt.
6. Native I/O timeout, malformed feedback, queue overflow, expired permit and
   failed/ambiguous ACK enter explicit failure states. No auto-reconnect,
   automatic watchdog-fault reset or torque re-enable. Retry limits and any
   recoverable transitions must be explicit and replayable.
7. Serial status has no request sequence/address echo. A timed-out transaction
   closes the active commissioning/execution session. Qualify stale-buffer and
   late-response handling before allowing another physical session; do not
   assume matching ID and byte count proves causality.
8. Position tolerance alone cannot establish successful completion while the
   joint is moving. Verify measured angular velocity and observation freshness;
   after lost feedback preserve physical uncertainty.

## Migration and acceptance

This is an additive domain/runtime/simulator boundary; it must not rename or
reinterpret existing motion/gripper types. New event variants affect exhaustive
matches, recording, replay and later wire mappings, all of which need tests.
Public APIs require docs and behavioral tests. A dedicated test-only dependency
on simulation, if required, must be declared in metadata; production runtime
continues to depend inward only.

First pass deterministic whole-path tests and malformed-history mutations.
Next pass kernel serial transport and bounded I/O fault tests. Finally qualify
actual hardware identity, limited movement, stationary outcome, controlled stop,
communication loss, owner kill, physical power disconnect and restart with
recorded evidence. Format, all-target workspace compilation, Clippy, all-target
tests, dependency/license/advisory and architecture checks are required.

Risks remaining even after software tests: USB/OS scheduling is not hard real
time; an independent watchdog is not certified mechanical stopping; encoder,
current and stop response must be measured on the installed hardware. The
software-only and hardware acceptance statuses must remain separate.
