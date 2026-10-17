# Proposal: visual archive entry point through the Agent SDK

Status: proposed; no CLI dependency change applied or approval claimed.

## Current boundary and concrete change

The main kinetra CLI currently depends on core, runtime, simulation and ONNX.
Its replay command only runs retained deterministic demo fixtures. The approved
dependency graph does not include Agent or protocol beneath this entry point.
The Agent SDK now has VisualEpisodeReader and immutable VisualEpisodeTrust, with
independently configured expected runtime/generation and calibration owner,
bounded three-stream decode and production joint replay. A separate 8 KiB
configuration file carries complete reviewed model/resource/calibration settings,
World frame/confidence and physical limits. Native consumers save/reopen this
configuration before episode reading and SDK joint replay.

Propose one inward dependency: kinetra-cli -> kinetra-agent. Reuse the SDK reader
rather than introduce direct archive parsing or another causal validator in CLI.
Add the dependency through cargo add and update CLI package.metadata.kinetra and
the documented allowed graph in the same review. No new crate, module tree,
directory, transport or device implementation is proposed. Agent already depends
inward on core/protocol/runtime and owns no actuator or transport socket.

## User entry and independent trust

The proposed command is:

    kinetra replay-visual <archive.pb> --trust <trusted-profile-file>

The trusted profile must independently specify expected runtime/generation,
calibration owner, complete visual interpretation/model/calibration configuration,
World motion limits and physical verifier limits. It must not be synthesized from
the archive being validated. The bounded typed configuration codec is now implemented in the
existing protocol/SDK boundary; CLI should only parse arguments, open requested files,
supplies config and prints validated replay diagnostics. No camera, model load,
device write, network authentication or deployment is invoked by this command.

## Implementation and acceptance scope

Changes stay in existing CLI Cargo metadata/main, Agent SDK, protocol configuration
conversion/schema where needed, and existing tests/docs. Existing demo commands
remain valid. The trusted reader must reject foreign expected runtime/generation,
wrong owner, unknown/malformed profile, wrong format and oversized data. Runtime
joint replay must reject missing/substituted/late World or calibration evidence,
incoherent permits, missing measured Stop and claimed outcome contradictions.
Neither structural decode nor checksums may be printed as verified success.

Qualify actual CLI execution against saved native three-stream artifacts, including
success, explicit withdrawal/Stop, source truncation with a substituted count,
wrong profile/owner/generation and corrupted files. Invalid arguments/config must
fail before archive processing. Run fmt, workspace/all-targets check, Clippy with
warnings denied, tests, pinned DTO generation and dependency metadata checks on the
reviewed final source. This approval is separate from the still-unapproved host-
clock supervisor replay proposal and authorizes no hardware, transport or unsafe Rust.
