# 0.6 native joint owner/runtime composition audit

Two worker-layer integration tests now compose the existing public joint spine
with the native XL330 owner on one real nonblocking Unix kernel stream. They run
Skill → typed Intent → authority → intent safety → policy → command safety →
independent hardware guard → bounded exchange → native WRITE/ACK → acquired raw
READ/publication → stationary verification → supervision → receipt and causal
replay. No serial port, drive or physical actuator is opened.

The deterministic peer consumes each exact 126/10 READ and 104/4 WRITE, validates
packet CRC and supplies the expected status. Positive velocity uses the actual
prepared unique primary token and reviewed quantized vendor ceiling. Reserved
Stop emits actual zero Goal Velocity with its distinct original action identity.
ACK completion is retained, published once and routed through the runtime's
ordinary completion path before observation verification. Raw feedback retains
its original event/session/first-offer/reception samples through State publication.

## Outcomes and evidence

The success case rejects a receipt after primary ACK and after a position-matched
but moving observation. Automatic arrival supervision admits the separately
prepared Stop. Stop ACK still cannot establish success. A later stationary sample
verifies stopping and the original target; subsequent settled supervision produces
the successful task receipt with the original measured State. The cancellation
case reaches verified physical Stop but rejects task success. Both recorded paths
pass the existing causal replay with independent hold/Stop timing configuration.
The peer observes EOF after the sole native resource owner is dropped.

Clock, session, source and queue custody are shared through the existing exchange.
Control, Skill and runtime facade possess no native transport handle. Native polls
remain separate from control/runtime calls; these tests drive their bounded stages
explicitly rather than hiding a blocking serial operation inside a control method.
Fixture feedback acquisition is defined at deterministic sample generation and
remains distinct from reception/publication. This proves software composition,
not acquisition timing or response freshness on a physical USB/drive installation.

An initial fixture constructed the independent guard after feedback acquisition,
and production startup checks correctly rejected it. The fixture was corrected
to construct the guard at its real startup sample before acquisition. No timestamp
was relabeled and no production guard/deadline was weakened.

## Dependency review and limits

The approved single-joint proposal permits worker integration after local path
qualification. `cargo add` added `kinetra-hardware` only as a worker dev dependency,
with matching `allowed-test-kinetra-dependencies` metadata. Normal worker
dependencies remain unchanged. Hardware depends inward only on core; runtime,
core and Agent do not gain concrete vendor dependencies. No new vendor/transport
dependency, crate, directory architecture, wire interface or unsafe code is added.

These tests exercise the composition needed by a future serial worker but do not
enable a production hardware entrypoint, torque startup transition, discovery or
readiness. Real serial lifecycle/scheduling, independent watchdog containment,
commissioning/acquisition/late-response qualification, power/cable loss and actual
drive acceptance remain open.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. Dependency
advisories, bans, licenses and sources passed; the native advisory exception scope
and expiry check passed as of 2026-10-01. Dependency review added the existing
workspace version constraint after `cargo add --path` initially produced an
unversioned path dependency rejected by the bans check.

All-target workspace tests passed with both native ONNX variables selecting
qualified 1.23.2: 1,292 passing tests across 31 groups, zero
failures/ignored/native skips; hardware library 145, native joint composition 2,
read-only Unix probe 7, supervised process integration 39 (9.02 s).
Full output: `/tmp/kinetra-joint-native-spine-qualified.log`.
Dependency output: `/tmp/kinetra-joint-native-spine-dependencies-qualified.log`.
