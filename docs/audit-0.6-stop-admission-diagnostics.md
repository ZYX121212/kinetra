# Rejected Stop owner-admission diagnostics

The submission error previously used the same `Device` variant for failed
owner-clock sampling and a returned error from `JointDevice::submit_before`.
A consumer could not establish whether owner admission had actually been
invoked. This matters when a reserved Stop is consumed without an accepted
flight: neither the supervisory sample nor a generic device error proves a
Stop submission or a physical stop.

`JointSubmissionError::OwnerAdmission` now preserves the original typed error
and fixed, copyable `JointAdmissionAttempt` evidence. This evidence contains
the exact command identity passed to the owner, its validated entry
sample and the original intended completion deadline. It is created only when
the owner admission call actually returns an error. Clock and preflight failures
retain their separate error paths and cannot manufacture this evidence.
The sample precedes the call; it is not a return, physical-write or ACK time.

The watchdog retains a rejected Stop attempt independently of its first fault
cause and accepted Stop flight. The fixed fault snapshot carries the same
attempt even when later supervision occurs. The reserved token stays consumed;
no retry, replacement token, deadline extension or accepted Stop claim results.
Validated owner entry advances the watchdog clock frontier even on refusal;
a later regressed clock cannot silently erase that observed entry.
The original typed device error remains accessible through the standard error
source chain. The identity associates the attempt with existing immutable
permit/safety preparation evidence without copying that large proof into the
control-path error. No device handle or executable token is exposed by the evidence.

Behavioral coverage distinguishes a clock failure from actual owner refusal,
checks exact command identity and admission entry time, and makes Stop entry
occur after the fault-selection sample. Later supervision preserves that first
attempt without another owner call. A Stop clock failure preserves the cause
but records no admission attempt. Refused Stop histories remain `FaultPath`:
there is no fault-Stop binding, complete archive export or successful receipt.

This change is a prerequisite for complete rejected-admission histories, not
that complete event/replay implementation. Private peer version remains 1.24;
wire DTOs and sealed/archive stream formats are unchanged. No dependency,
module boundary, allocation, extra clock sample or blocking control work was
introduced. Physical hardware, power-cut storage behavior, excluded native
simulation and complete recording-degradation histories remain unqualified.

## Qualification

Final source passed workspace formatting, all-target check and Clippy with
warnings denied. All 1,126 tests in 30 groups passed, with zero failures,
ignored tests or runtime skip notices, including 29 joint archive tests and
39 supervised-process tests. Both ONNX library variables selected the qualified
macOS ARM64 ONNX Runtime 1.23.2 library. Final-source test output:
`/tmp/kinetra-stop-admission-diagnostics-final.log`.

Architecture metadata validation passed for all 12 declared crates. Pinned
libprotoc 35.1 verified committed DTOs byte-for-byte. These checks do not qualify
physical hardware, storage power-cut behavior or the excluded native simulator.
