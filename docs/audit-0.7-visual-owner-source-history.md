# V0.7 visual execution with accepted owner scene updates, 2026-10-03

Status: implemented and qualified on macOS/Linux following native visual motion. Full goal stays
active. This change addresses the accepted scene history used by visual execution;
explicit disappearance and calibration acceptance history remain separate work.

## Concrete gap and behavior

Previously joined visual execution replay used the pure visual producer validator,
which requires a visual witness for every frame. A valid initial visual publication
followed by an explicitly recorded owner-local scene update was therefore rejected,
even when actual motion had correctly stopped for that scene change.

`replay_visual_world_source_catalog` now validates the accepted owner-local history:
complete single-source frames, strictly advancing entity versions, contiguous scene
revisions, original publication witnesses and independently trusted visual profile.
Subsequent ordinary World updates remain explicit full recorded frames. They are
not labeled model outputs. The existing pure producer method
`replay_visual_world_catalog` retains its stricter every-frame visual requirement.

Joined execution replay uses the owner-source method only when independently
configured for visual execution. The exact original visual witness must still
appear in that history and match the consuming execution's selection, original
inference execution, geometry, revision and original publication instant. Each
World check is compared against the accepted scene visible at its actual decision
time. A future update cannot influence an earlier boundary. Calibration checks,
sticky failure, permit/Safety/Stop settlement and measured verification remain
unchanged. The duplicate generic source validation pass was removed for visual
histories; the new owner-source method already performs it.

Missing visual provenance, partial frames, source substitution and old decision
projections remain errors. A nonvisual owner update cannot replace the original
visual publication evidence or turn an invalidated task into successful arrival.
This proves consistency of independently supplied accepted histories rather than
authentication, complete unrecorded delivery or real camera perception.

## Behavioral evidence

The native Agent integration fixture now includes three additional cases:

- The real native RGB result drives 0.25 m of simulated movement; an explicit
  accepted scene update changes the target from 0.25 m to 0.5 m with version 2.
  The next World boundary fails, the sole simulated device settles Stop, and a
  failed Agent receipt follows saved/reopened joint source/execution replay.
- An owner update at 1.3 s, after successful assessment/receipt at 1.22 s, remains
  in the complete source history without retroactively changing arrival success.
- An independently valid source update exactly at the 1.2 s command boundary
  rejects an old, otherwise self-consistent physical trace that checked scene 1.

The mixed history is accepted by the new method while the pure visual producer
method rejects it. Renumbering a complete source after removing its only original
visual witness still fails visual source replay; generic World reconstruction
alone cannot qualify it. Prefixes ending inside either frame remain rejected.
All prior six native visual motion scenarios remain in the same integration
suite. Tests use frozen synthetic RGB inputs and simulated control times; native
worker observed-clock inference remains a separately qualified behavior.

## Architecture and limits

Only existing approved runtime replay modules and the existing Agent integration
fixture changed. No crate, module/directory boundary, dependency, transport,
schema/minor, actuator adapter or unsafe code changed. Shared visual verification
stays in approved `runtime/replay/world_projection.rs` (242 lines); the 1,329-line
Agent file is a full integration fixture, reviewed under the fixture exception.
The new public replay API is documented and exercised through positive, partial,
missing-provenance and current/future-source contradiction cases.

An owner update changes existing entity evidence; it is not an implicit deletion.
A failed visual detection still must not renew or silently remove an entity.
Explicit disappearance/invalidation and its bounded historical version retention,
separate calibration acceptance history, original-image ownership/rerun, physical
camera calibration/real-domain accuracy/device acceptance, production IPC and
SDK/deployment/operations remain open. Original vision scope is unchanged.

## Current-source qualification

macOS required formatting check, workspace all-target check, Clippy with warnings
as errors and workspace all-target tests pass. Rebuilt pinned generator confirms
all four DTOs byte-for-byte; all 12 crate dependency declarations pass. Linux
locked/offline all-target check/tests pass with native CPU ONNX enabled. Each
platform passes **1,509 tests / 36 groups**, zero failed or ignored.

Linux explicitly runs all nine native Agent integration scenarios and 11 native
image tests without native skips. Observed-clock image completion is 1,271,084 ns
within its configured 20 ms deadline, and the late request reads zero additional
bulk bytes. The 32-image mask cohort matches 131,072 pixels in 142,629 microseconds
including fixture setup/verification, not a control deadline guarantee.
The coordinate deployment regression remains separately Verified with 48 events,
target 0.25 m, observed 0.255 m, stationary=true, Clean exit and reaped=true.

Final logs: `/tmp/kinetra-visual-source-final-{fmt,check,clippy,test,generation,metadata}.log`;
Linux logs: `/tmp/kinetra-visual-source-linux-{check,test,build,native-agent,native-vision,native}.log`.
The pinned Linux image and native library are unchanged from the preceding audit.
The 509-input inventory is unchanged during and independently after qualification:
`/tmp/kinetra-visual-source-linux-source-manifest.json`.
Coordinate evidence is retained at `/tmp/kinetra-visual-source-linux-native-evidence`.

Both final qualification drivers return zero; the two targeted check/test process
handles are terminal zero. Exact owned container
`15dadbf55f31b1cdfd19e4f350febccb988bea25b727f19625f856206dcb4d0e`
was stopped, removed and independently confirmed absent. No source edits occurred
during final qualification. Earlier 1,506-test results remain historical after
this change; current claims use the new evidence.

The full vision remains approximately 62% by engineering judgment; test totals
are not a completion percentage. No real camera/actuator command, SDK dependency,
production deployment, commit or PR was performed. Previous goal turn is classified
as progress (qualified native visual execution); this checkpoint also changes
implementation and verified behavior while preserving the original full scope.
