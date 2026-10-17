# Initial hardware-owner guard

Date: 2026-09-07. Hardware adapter boundary approved by the user on this date.

## Implementation

`kinetra-hardware` is a workspace library depending only on `kinetra-core`.
Its `GripperHardware<D>` owns a concrete `GripperDevice` implementation and
itself implements the same HAL. The wrapper cannot clone or expose the owned
adapter. Initialization requires the expected device identity, positive typed
physical and age limits, and a monotonic startup clock anchor.

Immediately before driver dispatch the wrapper checks command scope, width,
force and speed limits, prior write ordering, a new actual clock sample,
half-open maximum handoff age, and the exclusive permit deadline. A motion
token must be strictly newer than the prior write boundary; equality cannot
prove that motion was prepared after a stop. A fresh permitted stop remains
eligible at equal time. The guard preserves the original runtime dispatch
identity and timestamp while requiring the acknowledgement to match that token
and not predate the final write boundary.

A driver write error or invalid acknowledgement latches physical uncertainty.
New movement is then forbidden, device health is unhealthy, and fresh
permit-bound stops may still be attempted. A stop ACK does not clear the latch
or prove physical quiescence. There is no automatic retry/reconnect/re-enable or
runtime bypass. Recovery requires explicit startup/recommissioning.

Feedback is the actual adapter-provided observation. The guard rejects wrong
device identities, foreign/future timestamps and observations at or beyond the
configured age limit, without modifying measured values or source time. Device
clock samples cannot move backwards across dispatch and observation calls.

This layer adds no allocation to control calls, no queue, thread, transport,
vendor library, model wait or network request. The underlying adapter is still
responsible for bounded I/O, exclusive physical ownership, hardware-side
limits/watchdog behavior and honest acknowledgement/acquisition timestamps.
The guard cannot interrupt a blocking driver, contain a panic, or prove that
physical actuation remains within a permit after the final software check.

## Behavioral tests

- Wrong device and excess width are rejected before driver I/O.
- Exact command-age and permit-expiry boundaries reject dispatch, including
  expired stops; one instant before command-age expiry is accepted.
- Clock regression rejects I/O, and startup requires a monotonic clock domain.
- Valid dispatch preserves the runtime token and measured feedback.
- Write failure and wrong ACK latch movement while retaining stop eligibility.
- Queued motion from before a stop, including equal timestamps, cannot restart
  movement through this owner.
- Stale, foreign-clock, future and wrong-device feedback is rejected.
- Startup identity and zero-bound validation fail closed.

The architecture metadata checker now explicitly protects this core-only
hardware dependency and forbids core/runtime/sim/agent/model adapters from
importing hardware. The approved edge is recorded in AGENTS.md.

## Remaining qualification

This crate currently supplies a reusable device-owner guard, not a vendor
protocol implementation. Tests use an instrumented deterministic HAL with
monotonic-domain timestamps, not a connected physical actuator. The worker is
not advertised as hardware-capable and no hardware launch flag is exposed.
The first device's model, firmware, connection, physical limits, measured
feedback and independent stop behavior are still needed to implement and
qualify its driver under the approved proposal. Public API and physical
acceptance must be tested together once that driver exists.

## Check results

Workspace formatting, all-target compilation and Clippy passed. The full
workspace test run passed 895 tests with zero failures; after the final
conservative equal-timestamp ordering refinement, all six hardware tests and
workspace compilation/Clippy were rerun successfully. Architecture metadata
passed for 12 crates. No physical hardware acceptance test has been performed.
