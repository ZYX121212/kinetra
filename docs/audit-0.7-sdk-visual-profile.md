# Independent SDK visual replay profile and delayed pressure Stop — 2026-10-03

This checkpoint continues the original 27-section Physical AI vision. Overall
engineering progress remains approximately 62%; this is not a test-count ratio.
The full goal remains active.

## SDK replay boundary

VisualEpisodeReplayProfile binds independently reviewed World motion limits,
physical verifier limits and visual publication configuration. Its construction
always enables visual/calibration checks. VisualEpisodeReader::replay rechecks
expected runtime/generation even for an archive decoded elsewhere, reconstructs
bounded World and calibration histories with its independently configured owner,
and delegates to existing production joint replay. Named replay errors preserve
nested domain errors through Error::source. Read/decode alone still establish no
physical outcome. No device, model backend, socket, authentication, new dependency,
format or module boundary is introduced. The existing SDK frame adapter remains
within its binary input/replay adaptation responsibility; domain validation stays
in runtime. Its 998-line size was reviewed without moving approved boundaries.

Native consumers now save/sync/close/reopen the three-stream archive and use this
SDK entry point. One new native test proves correct replay and rejects an already
decoded foreign generation, wrong independently trusted owner and independently
changed calibration profile. Raw sensor/model rerun and optional deployment
attribution remain separate contracts; this API does not claim those checks.

## Captured failure and deterministic repair

The first macOS full suite of the SDK changes failed two process tests: clamped
and unreached motion. The preserved full trace is
/tmp/kinetra-sdk-profile-mac-process-failure.log. Both traces show six complete
ordinary cycles and one heartbeat, then a local RecordingDegraded Stop at
1.950 seconds. The transport-pressure notification arrives on the next advance
at 2.203 seconds. The worker started another fallback with the same action ID,
consumed another permit use and replaced the first Stop before its observation.
The unchanged strict parent profile correctly refused this claim.

A deterministic actual-owner test recreates the six cycles, one retained renewal,
local watermark fallback and delayed explicit pressure. With the old production
code it records two degradation markers and fails the exactly-one assertion:
/tmp/kinetra-delayed-pressure-before-valid.log. An earlier invalid test draft used
a watchdog check before its own heartbeat and is not defect evidence. The valid
fixture uses separate monotonic lease and simulation execution clocks.

Both existing worker advance paths now ignore a redundant RecordingDegraded
notification while fallback is already active and continue its normal observation
and verification phases. This is a bounded phase check; it does not clear evidence,
refund permits, delay control, change reserves/timeouts or weaken validation.
Cancellation keeps its existing semantics. The simulation regression proves one
marker/Stop, the original 1.950-second failure timestamp, original permit accounting,
actual stationary settlement, strict causal replay, wire roundtrip and unchanged
parent acceptance. A second test exercises repeated pressure through the actual
host-clock owner and proves one original Stop and strict causal replay. Focused
results are retained in /tmp/kinetra-delayed-pressure-after.log and
/tmp/kinetra-delayed-pressure-live-after.log.

The new complete trace and valid deterministic reproduction close this duplicated
fallback mechanism. They do not prove that historical failures with only four tail
events had the same cause, nor close independent cleanup/handshake findings.

## Shutdown test heartbeat handling

The next macOS full run passed both originally failing motion tests but exposed a
separate existing shutdown harness assumption: it called the single-kind batch
reader while a legal WorkerHeartbeat was pending. The preserved failure is
/tmp/kinetra-delayed-pressure-mac-heartbeat-failure.log. The shutdown test now uses
the existing typed evidence/heartbeat reader also used by the backpressure test.
It checks exact invocation correlation and strictly advancing heartbeat cycle
counts, then continues to require contiguous physical events, individual evidence
ACKs, an exact shutdown cancellation terminal, measured FallbackVerified, causal
replay, requested drain and a successful reaped child. No production transport,
heartbeat timeout or protocol acceptance changes. This repairs the demonstrated
harness assumption without treating a heartbeat as physical evidence.

## Qualification and remaining scope

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied,
tests, pinned DTO generation and architecture metadata pass. Linux locked/offline
workspace/all-targets check, tests and build pass. Each platform passes 1,552 tests
in 37 groups, zero ignored, with native ONNX enabled. Linux separately passes
22 native visual Agent and 11 vision tests. Independent native bootstrap/archive
reports 47 events, Verified, stationary simulation feedback, Clean exit and a
reaped child. Generation verifies all DTOs byte-for-byte with libprotoc 35.1;
metadata validates 12 crates. All 510 source/schema/model/training inputs match
an independently rehashed manifest. Exactly eight source files changed relative
to the previous SDK reader checkpoint: three Agent adapters/tests, two worker
advance paths, two worker behavioral test files and the shutdown process harness.

Full gate logs use /tmp/kinetra-delayed-pressure-final-final-* on macOS and
/tmp/kinetra-delayed-pressure-final-linux-* on Linux. Source manifest is
/tmp/kinetra-delayed-pressure-final-linux-source-manifest.json. The exact owned
Linux container 5590a1c693e0a7261294b88091208de9ea772be142be742b41b4f98ad12544fb
was stopped, removed and independently confirmed absent. The initially failed
SDK/process logs remain separate and are not overwritten by passing rechecks.
After the full owned qualification runs completed, ten bounded repetitions of
the 39-test macOS process suite passed (390 repeated executions). Logs are
/tmp/kinetra-delayed-pressure-final-mac-process-repeat-{0..9}.log. Repetitions
are separate from the 1,552 distinct test count and do not claim global reliability
or erase historical independent failures.
CLI trusted-file codec/routing remains proposed separately in
proposal-0.7-cli-visual-archive.md; no CLI dependency change is applied. The host-clock
supervisor replay dependency proposal also remains separate. Raw image retention,
actual camera/field calibration, physical devices and safety acceptance, production
communications/deployment and other original vision requirements remain open.
All current evidence is software/native inference/simulation; no physical or
certified safety or hard-real-time acceptance is claimed.
