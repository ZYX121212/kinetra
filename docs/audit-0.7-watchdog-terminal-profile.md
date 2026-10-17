# Watchdog terminal profile checkpoint — 2026-10-03

The original complete Physical AI vision remains the active persistent goal.
The owner-approved visual architecture remains unchanged. This checkpoint closes
an independently identified parent evidence-profile gap; it does not establish
the cause of the earlier intermittent macOS terminal rejection.

## Complete expiry and Stop joins

The parent simulator-motion receipt accumulator now accepts watchdog expiry only
with the complete trusted semantic/admission prefix, original source-clock lease
history, exact last renewed deadline, exclusive expiry, execution-clock handling,
permitted controlled Stop, dispatch/ACK, stationary device observation, verified
fallback and exact cancelled SessionEnded terminal receipt. Identity, target,
resource/permit state, action identity and remaining uses retain their original
joins. Source expiry and execution handling are never compared across clocks.
Ordinary success, cancellation, deadline and recording-degraded profiles continue
to reject expiry histories. Incomplete or forged expiry does not gain authority.

Expiry may interrupt normal control before dispatch, between ACK and observation,
after observation or while awaiting final verification. Only the unfinished
normal cycle may omit its observation. The fallback observation and its exact
ACK join remain mandatory. No new normal dispatch is accepted after expiry, and
queued heartbeats cannot extend the lease after fallback becomes irrevocable.

The documented public validate_watchdog_motion_evidence API uses trusted request
identities and target, accepts at most 64 retained events, returns an untrusted
boxed diagnostic on failure, and performs no clock, device, network or recorder
access. It delegates to the same complete predicate as the parent accumulator.
No crate, module boundary, dependency, protocol shape or wire version changes.
Existing command validation was extracted without changing its permit/ACK checks.
The large validation file remains within its existing profile-validation boundary;
no unrelated architecture split is undertaken.

## Behavioral evidence

One new actual control-owner test covers all four normal phases, forces expiry at
the exact exclusive source deadline with distinct monotonic/simulation domains,
round-trips the actual events and terminal through the wire, applies the parent
predicate and independently runs CausalReplay. It rejects substituted sessions,
coherently substituted deadlines and source clocks. Removing and resequencing
mandatory evidence is rejected. Missing a normal observation before expiry is
permitted by the partial-cycle contract; missing fallback observation is rejected.
A queued heartbeat before the old deadline is ignored after fallback, leaving the
lease unchanged. The focused test and strict workspace Clippy pass.

## Current-source qualification and unresolved failures

macOS formatting, workspace/all-targets check, Clippy with warnings denied, tests,
pinned protocol generation and architecture metadata all passed. Linux full
workspace/all-targets locked/offline check and tests passed. Each platform passed
1,525 distinct tests in 37 groups, zero ignored, with native ONNX enabled. Protocol
generation verifies committed DTOs byte-for-byte; metadata validates 12 crates.

Linux additionally passed 20 repetitions of the 39-test process suite, 12 native
visual Agent tests and 11 native vision tests. The independent native bootstrap
and archive check produced 47 events, Verified, stationary simulation feedback,
Clean exit and a reaped child. The final manifest independently matches 510
current source/schema/model/training inputs. The exact owned qualification
containers were stopped, removed and independently confirmed absent.

The first Linux driver stopped after its passing 12-test native Agent run because
parallel test output interleaved a scenario label. Its assertion and logs remain
at /tmp/kinetra-watchdog-qualified-linux-*. The driver was corrected to check
passed behavioral test names and actual native evidence; a fresh complete run at
/tmp/kinetra-watchdog-qualified-linux-recheck-* passed. Repository code did not
change between these runs.

macOS process stress passed five repetitions, then repetition index 5 failed two
of 39 tests: native_model_bootstrap_is_durable_before_discovery_and_unloads_after_control
reported EpisodeArchive Time, and workspace_clamping_retains_terminal_evidence_across_the_process_boundary
reported typed Profile rejection of RecordingDegraded. The original failed log is
/tmp/kinetra-watchdog-qualified-mac-stress-5.log. The stress loop stopped at the
failure; it did not pass 20 repetitions. Passing full gates and Linux repetitions
do not close either failure. The captured typed diagnosis is more informative
than the earlier EvidenceInterrupted symptom, but does not prove root cause.

Inspection identifies candidates for follow-up: the archive restricts deferred
observation evidence to joint traces, and local recording pressure can be checked
while an earlier fallback is being recovered. Neither candidate is asserted as a
confirmed cause here; they need deterministic regression evidence and complete
requalification before being called fixed. No acceptance relaxation was applied
in response to these stress failures.

## Remaining vision

Engineering estimate stays approximately 62%, not a percentage derived from tests.
Independent calibration acceptance history, retained raw image handles and
rerunning image inference, actual camera/field calibration, physical bench/device
safety acceptance, production communications, SDK/deployment and the rest of the
original vision remain open. Current evidence qualifies software/simulation only,
not certified physical safety or hard real-time operation. The goal remains active.
