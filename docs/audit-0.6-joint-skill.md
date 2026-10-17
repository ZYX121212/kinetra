# Joint Skill proposals and capability/session-bound admission input

Date: 2026-09-11.

`JointSkill` implements the existing core Skill contract with a validated angle
invocation and a typed MoveTo intent. It holds only immutable discovery metadata;
it cannot obtain a device handle, run a policy or authorize a command. The shared
SkillContext verifies the declared capability and Skill revision and preserves
invocation, execution, intent, principal, session and capability evidence.

`JointSkillRequest::from_proposal` bridges that semantic evidence into a trusted
admission input. It checks the exact session against the supplied live lease,
request time and proposal expiry, capability freshness and current registration.
Device scope comes from the registry, not a caller-supplied device identity. The
request retains the entire proposal, checked lease, derived scope and request
timestamp for subsequent authority, safety and execution assembly.

The three behavioral tests cover signed targets and causal identity preservation,
revision rejection, foreign/expired session, expired proposal, stale capability,
missing registration and backdated request. A finite but out-of-envelope angle
can be proposed semantically, but the real joint safety and policy helpers reject
it after bridging: a proposal/request is not execution authority.

Session authentication, principal binding and invocation deduplication remain
trusted caller obligations. This bridge does not create a permit or start motion.
The joint Skill-to-authority/policy/automatic-arrival assembly and typed episode
replay remain open; no public Agent wire command or physical hardware operation
is added. Registration and live evidence must be checked again when execution is
actually admitted.

Qualification passed: formatting, workspace all-target check, Clippy with warnings
denied, 12-crate architecture metadata and 1004 tests in 28 groups. Both native
library variables selected the qualified ONNX Runtime 1.23.2 dylib; no `skipped:`
diagnostics occur in the uncaptured log `/tmp/kinetra-joint-skill-tests.log`.
All 39 supervised-process cases passed. Excluded native workspaces and physical
hardware were not qualified.
