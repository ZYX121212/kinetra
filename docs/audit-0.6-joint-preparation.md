# Prepare joint Skill execution through real safety and finite authority

Date: 2026-09-11.

`PreparedJointExecution` now composes the previously separate semantic bridge,
accepted authority, intent safety, position policy, independent command safety and
reserved Stop preparation. The public configuration binds identical policy and
verifier device/envelope settings, distinct action IDs and a nonzero stop budget.

Preparation rechecks proposal/session/capability validity at its supplied owner
time and rejects a capability registry that now points to another device. Accepted
authority must match the proposal principal, capability and derived device. Real
intent safety and policy run on the provided joint state; primary and Stop each
pass independent command safety. Only after all stages succeed can unique tokens
leave preparation. No device queue is accessed during this work.

The primary receives a single-use permit expiring at the earliest proposal,
session or holding boundary. The independent single-use Stop permit must remain
authorized through session expiry plus its stop budget. This prevents a longer
Stop reserve from extending primary authority while preserving a usable Stop when
the normal request expires. Both permits share the original execution/intent,
accepted authority and safety-state evidence. No permit uses remain exposed.

The simulation integration test starts at a real JointSkill proposal, derives
scope, prepares both commands, uses guarded primary admission, routes exact ACKs,
feeds measured arrival and lets supervision automatically Stop and verify both
directions. Its receipt retains the original intent identity. Negative coverage
includes another principal, inadequate Stop authority, expired semantic request,
unsafe target, capability rebinding, duplicate action IDs and verifier mismatch.

Authority is an accepted-grant fixture in these integration tests; external
authentication and authority-policy evaluation are not newly qualified. The
trusted owner still establishes exclusive resource ownership, deduplicates
invocations and consumes the prepared pair with the request's goal. A single
sealed execution facade, typed joint replay and physical hardware qualification
remain open. This assembly does not create a background scheduling/control loop.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata and 1007 tests in 28 groups. Both native
library variables selected the qualified ONNX Runtime 1.23.2 dylib; no `skipped:`
diagnostics occur in the uncaptured log `/tmp/kinetra-joint-preparation-tests.log`.
All 39 supervised-process cases passed. Excluded native workspaces and physical
hardware were not qualified.
