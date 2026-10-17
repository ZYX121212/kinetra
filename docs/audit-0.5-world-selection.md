# Revalidate Agent World selections — 2026-10-02

## Delivered contract

The existing MoveTo invocation carries a coordinate target, without an entity
selection witness. Before adding a World-dependent invocation, the runtime needs
a read-only check that distinguishes a still-current selection from a replaced
or expired entity. `WorldEntityCatalog::validate_selection` now checks a copied
entity record, captured scene revision and decision time against retained World.

A successful check requires the current scene revision, the complete typed
entity record (identity, class, geometry, confidence, source, version and times),
and freshness at the supplied decision instant. An unrelated scene update also
invalidates the captured context. Updating only the supplied scene revision
cannot make an old entity record current. Named errors distinguish changed
scene, absent entity, changed record, incomparable/backdated time and staleness.
No values, revision, recording history or loss counters are mutated.

The method performs bounded catalog work and no allocation, wait or device
operation. It grants no execution authority and establishes no collision or
workspace safety. A successful check is evidence at that instant, not a lease
against later World updates. Trusted admission must keep or revalidate its
witness at the relevant boundary; this API alone cannot enforce that composition.

## Behavioral evidence

Three new runtime tests cover a current selection, unrelated scene revision
change, replacement version, old record presented with a current revision,
absent entity, exact exclusive expiry, read time before acquisition, foreign
clock, and substituted geometry with otherwise matching provenance. They verify
that rejection does not change retained records or catalog revision.

The existing model-result-to-Agent-frame integration test now revalidates the
entity selected from the decoded response. It succeeds while current, rejects
at expiry, and rejects the old decoded scene after a trusted publisher updates
the entity. The test retains session-checked reads and actual protocol framing.
Fixture construction was extracted to an existing test-local helper after
Clippy's function-size check; no lint suppression or module migration was used.

## Verification

All required macOS Rust gates passed on the final implementation: format check,
workspace/all-targets check, Clippy with warnings denied, and workspace/all-targets
tests, using locked/offline dependencies. The complete suite passed **1,356 tests
across 31 groups**, zero failed/ignored, native ONNX enabled and no native skip
diagnostics. The architecture metadata checker passed for 12 crates. Logs:
`/tmp/kinetra-world-selection-{fmt,check,clippy,tests,architecture}-final.log`.

Linux arm64 ran runtime and Agent all-targets tests together: **510 passing tests
across six groups**, zero failed/ignored. This is affected-package verification,
not a new full Linux workspace qualification. Log:
`/tmp/kinetra-world-selection-linux-tests.log`.
Pinned Rust image:
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`.
Owned container
`1d10c0ca12d7ea29f93ac45452403fb6a3fa429c5297098c77b2e632aa5f9490`
used no network, private IPC, no privilege/devices/ports, and only read-only
repository/registry bind mounts. It was stopped after tests completed, removed
and confirmed absent. Snapshots:
`/tmp/kinetra-world-selection-linux-container{,-stopped}.json`.

No crate, module tree, directory architecture or dependency changed. Size review:
World catalog is 1,404 lines with tests starting at 815; Agent state is 1,397 lines
with tests starting at 859. Additions stay within catalog validation and its
consumer integration fixture. Both files retain existing responsibilities; no
new adapter owner or dependency boundary is introduced. Lockfiles are unchanged.
World source SHA-256:
`d1b03d667f21440a9da2b2ca8849d10f7e8b0f39d65ca38b8a394ad641db3728`.
Agent state source SHA-256:
`2acc3509ed8b38a82136a0a986a04f5aa7f2cfeef73388810caeac661e2f6849`.
The previously cached Zenoh candidate manifest remains invalid for these runtime
sources and must be rebuilt before reuse.

## Remaining delivery

The integration fixture constructs model outputs synthetically. Native visual
inference and camera acquisition remain unimplemented. MoveTo still accepts
coordinates: this change does not claim a World-bound public invocation,
World-dependent authority/safety admission, recorded selection-to-action causal
join, or a complete camera-to-Agent-to-device demonstration. Those interfaces
must retain selected evidence through admission and recording rather than drop
it while converting an entity to a coordinate. Pending host replay approval and
real-device bench inputs remain pending. No actuator was opened or commanded.
The full product goal remains active.
