# Trusted SDK visual archive reader checkpoint — 2026-10-03

The existing Agent protocol-reading boundary now exposes VisualEpisodeReader for
offline three-stream artifacts. Expected runtime, generation and calibration owner
are supplied independently by the composition owner, never recovered as trusted
configuration from the artifact. Zero owner fails configuration. read/decode
preserve bounded protocol archive validation and then reject a complete internally
consistent archive belonging to another expected runtime or generation.

The reader returns an archive, not a verified physical outcome. Native consumers
now use the SDK file reader, then the existing runtime joint replay with independent
motion/visual profiles. No actuator, transport socket, model backend or authentication
implementation is introduced. Calls belong outside control and synchronous work
must not run on an async executor thread. Named errors preserve exact expected and
explicitly claimed identity, plus nested owner/archive errors through Error::source.
Only immutable reader configuration is cloneable. No format, dependency, crate or
module tree changed.

The existing frame module was assessed: it remains bounded binary-reading adapter
code. The new reader delegates structural/domain validation to protocol/runtime,
does not introduce another causal state machine, and explicitly distinguishes an
offline artifact from public Agent frames. The crate root only re-exports the API.

One new native test rejects missing owner, complete foreign runtime/generation,
and wrong independently configured owner with retained nested error evidence.
It also checks exact event preservation under correct configuration. All existing
native save/reopen scenarios now run through the SDK before joint replay, covering
success, calibration/World changes, Stop, expiry, pressure and future history.

Final macOS fmt, workspace/all-targets check, Clippy with warnings denied, tests,
pinned generation and architecture metadata pass. Linux locked/offline full check,
tests and build pass. Each platform passes 1,549 tests / 37 groups, zero ignored,
with native ONNX enabled. Linux separately passes 21 native visual Agent and 11
vision tests. Independent native bootstrap/archive has 47 events, Verified,
stationary feedback, Clean exit and a reaped child. Metadata checks 12 crates and
generation verifies DTOs byte-for-byte with libprotoc 35.1. All 510 source inputs
independently match the final manifest; exactly three Agent files changed.
Logs remain under /tmp/kinetra-sdk-visual-qualified-*. The exact owned Linux
container was stopped, removed and independently confirmed absent.

The main CLI still has no permitted Agent/protocol dependency and its existing
replay command only runs demo fixtures. proposal-0.7-cli-visual-archive.md documents
the concrete inward CLI -> Agent SDK edge and independent trusted-profile command
design for review; no dependency change or approval is claimed. The earlier host-
clock supervisor replay proposal remains separate and unapproved. Configuration
codec/CLI routing, raw sensor retention/rerun, actual camera/hardware, transport,
deployment and all other original requirements remain unfinished. No new process
stress loops were run; prior Profile refusal, cleanup and handshake causes remain
open. Qualification is software/simulation. The approximately 62% estimate and
full original persistent goal remain active.
