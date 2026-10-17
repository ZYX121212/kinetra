# Local recording reserve checkpoint — 2026-10-03

The complete original Physical AI vision remains active. The previous goal turn
implemented explicit World absence and yielded a reproducible process-profile
acquisition/recording ordering bug, then qualified that correction. This turn
continues the separate retained recording-pressure and cleanup findings.

## Distinct bounded stores

Parent ACKs retire batches in the transport evidence window. They do not retire
local episode history or the parent's complete retained execution profile, each
limited to 64 events in the deterministic worker composition. Therefore checking
only outstanding, unacknowledged events cannot prevent local history overwrite.

The deterministic motion owner now reserves the existing fixed burst contract:
6 events for normal dispatch, 1 later observation, 1 RecordingDegraded marker,
and up to 12 controlled-stop/verification/terminal events. The capacity-64 normal
watermark is therefore 44. Heartbeats at or above that watermark are not applied
or silently renewed; their ingress does not change the retained session lease.

An Active motion phase above the watermark chooses RecordingDegraded before a
further normal dispatch. An already pending observation or normal verification
may finish using the reserved allowance. At the extreme boundary, 44 + 6 + 1
leaves 13 slots for the marker and complete physical terminal tail. Queued model,
Agent, network or recorder work is never synchronously awaited. Storage bounds,
permit authority, simulator/device ownership and original acquisition times are
unchanged. The deliberately undersized recorder corruption fixture still checks
that already lost admission evidence cannot be exported as a complete trace.

The existing host-clock composition initializes the same private watermark from
its capacity; its separately stricter existing retention reserve remains active.
This does not approve host-mode protocol/dependency selection or hard real-time.

## Parent failure profile

The qualified deterministic parent profile now recognizes a complete recorded
RecordingDegraded failure with independently joined controlled Stop. It shares
validated semantic/authority/permit/cycle and physical terminal joins with the
existing deadline profile, while preserving exact distinct cause/stage/reason.
No unsupported terminal kind becomes accepted through this extension. Sequence,
identity uniqueness, clock domain, 64-event cap, watchdog history, resource lease,
action/ACK/observation and stationary verified Stop remain mandatory.

## Behavioral evidence

A deterministic owner test delivers 100 renewal arrivals before advancing control.
Accepted renewals stop at the watermark; additional ingress cannot extend the
retained lease. Subsequent control produces a complete bounded, contiguous,
wire-roundtrippable history and stationary RecordingDegraded terminal receipt.
Causal replay reaches Terminal with the complete dispatch/Stop/verification chain.

A parent test adapts the existing captured sealed deadline trace into a synthetic
recording-pressure cause. This is a derived profile fixture, not another live
capture. The complete wire terminal is accepted by the actual receipt accumulator;
missing predecessors or a substituted failure cause are rejected. Existing
stationary/failure/permit/physical negative checks exercise the common tail joins.

## Qualification and retained limits

Final current-source macOS formatting, full workspace/all-targets check, Clippy
with warnings denied, full tests, pinned protocol regeneration and architecture
metadata checks passed. Linux locked/offline full workspace/all-targets check and
tests passed with native ONNX enabled. Each platform passed **1,523 tests in
37 groups, zero ignored**. The four generated DTOs remain compiler-identical and
metadata validates 12 crates; there is no protocol schema/version/dependency change.

Linux also passed 12 native visual Agent tests and 11 native vision tests without
skipping the native-library gate. Independent native bootstrap/archive regression
reported 48 events, Verified, stationary simulation feedback, Clean exit and reaped
child. A fresh manifest covers 510 source/schema/model/training inputs and a
post-run independent hash check matches all current inputs. The exact owned Linux
container was stopped, removed and independently confirmed absent. All launched
diagnostic and qualification driver handles reached terminal status.

After the local budget correction, Linux repeated all 39 process tests 40 times
successfully under native-enabled qualification. macOS repeated the same 39-test
suite 40 times successfully with a temporary failure-only diagnostic branch;
that branch never executed and was removed before final qualification. These
repetitions are evidence of those bounded test runs, not additional distinct
requirements or proof that all scheduler interleavings have been qualified.

A macOS full run on the corrected budget source still rejected one clamped-motion
terminal with EvidenceInterrupted. The repeated process tests did not reproduce
it. Its exact rejected terminal cause remains unresolved; original failure logs
must remain available and this finding is not closed by the final passing gates.
The older native-bootstrap ProtocolFailure also has not been causally attributed,
although it did not recur during these repetitions. Follow up with precise bounded
terminal-stage diagnostics and accepted cross-clock watchdog/failure coverage.

A separate later macOS full run exposed two parallel native visual archive tests
selecting the same temporary name: process ID plus SystemTime is insufficient
when the clock returns the same timestamp on two test threads. Test scratch names
now also include the current thread ID; create_new remains mandatory, preserving
exclusive file ownership and refusing overwrite. Final full/native checks above
include this test-fixture correction. No global counter or dependency was added.

Final logs: /tmp/kinetra-retention-current-final-*.log and
/tmp/kinetra-retention-current-linux-*.log; manifest:
/tmp/kinetra-retention-current-linux-source-manifest.json. Failed runs are retained
under retention-qualified-final and retention-sealed-final prefixes. Repeated
process logs are retention-qualified-linux-stress-* and
retention-mac-diagnostic-*.log. Do not replace prior failed evidence with successful
reruns or attribute unobserved errors to a speculative cause.

No physical camera or actuator was operated; no new crate, module boundary,
transport/native dependency or deployment was introduced. Current software
progress does not establish hard real-time, physical hardware safety, certified
Stop, real camera/calibration validity or completed production deployment. Overall
engineering estimate remains approximately 62%; the full original goal stays active.

## Follow-up rejection diagnostic checkpoint

Rejected non-success simulator motion receipts now retain a typed stage and exact
untrusted claimed termination through InvocationError::TerminalEvidenceRejected.
Acceptance predicates and protocol shape remain unchanged. Final source passes
1,524 tests / 37 groups per platform and 20 process-suite repetitions per platform.
The earlier intermittent terminal/native cleanup causes are still unresolved;
see `audit-0.7-terminal-rejection-diagnostics.md` for current evidence and limits.
