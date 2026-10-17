# Visual output metadata through the actual offline entry point

Date: 2026-10-03. Original full vision goal remains active at approximately 62%
engineering coverage. This checkpoint adds a usable offline consumer; it does not
complete the visual worker/service integration or physical-device qualification.

## Behavior and scope

The existing Agent archive example now accepts:

    cargo run -p kinetra-agent --example episode_archive -- \
      --visual /absolute/path/visual-episode.pb \
      --trust /absolute/path/reviewed-trust.pb \
      --output /absolute/path/output-metadata.pb

The original four-argument visual command remains valid. The output option uses
an exact six-argument form; unknown flags, missing values and extra arguments
are rejected before opening any file. Separately reviewed configuration is read
and validated first, then the three-stream episode is read and jointly replayed.
Only after independently trusted replay reaches Completed or Terminal does the
entry point open output metadata and call the public SDK output reader.

The SDK repeats its own identity/profile/joint checks before bounded metadata
reading and exact physical episode/publication association. This offline repeat
preserves the public SDK trust boundary rather than introducing a bypass method.
Every requested check must succeed before the command writes success diagnostics.
Errors preserve named stages and their original nested cause.

The command separately prints:

    output_episode_binding=verified output_sha256=<64 hexadecimal characters> raw_output=not_evaluated native_rerun=not_evaluated

The digest identifies the recorded output, not proof that raw output bytes were
read or that inference occurred. Existing native qualification separately reopens
all 4,096 probabilities and compares exact bit patterns with an actual native
rerun. This command does not load a model, open a device, authenticate a producer,
validate raw tensors, perform retention/eviction or replace that native comparison.
Physical verification and failed/cancelled task termination remain separate.

## Actual process evidence

Each of the existing 26 saved native visual Agent episodes now invokes the exact
built archive example as a subprocess with saved/reopened trust, episode and
output files. Checks cover both completed and stopped terminal tasks, successful
binding and exact printed digest. Every case also rejects missing output, corrupt
output metadata and internally valid metadata with a foreign runtime. The latter
has a coherent resealed envelope, so this checks association rather than only SHA
failure. Failed invocations must return nonzero status and empty stdout.

Every case supplies an absent output path alongside foreign trust identity,
changed preparer profile and malformed trust. Expected episode reading, joint
replay and configuration validation errors prove those stages precede output-file
open. Owned mutated metadata is restored; only fixture-owned files are removed.
The existing argument rejection matrix adds malformed output flags/arity. Helpers
stay in the existing test file; no Clippy rule is suppressed.

Required new native marker, exactly 26 times per platform:

    native_visual_output_command=true bound=true corruption_rejected=true foreign_episode_rejected=true trust_before_output_open=true

## Frozen-source qualification

Only two implementation inputs change: existing Agent archive example and native
visual test file. No crate, module tree, dependency, schema, device or live protocol
change is made. The pending visual worker integration proposal remains pending;
this checkpoint does not infer approval of that or CLI/host dependency proposals.

Mac gates pass: exact example build, fmt check, workspace/all-targets check,
Clippy with denied warnings, workspace/all-targets tests, pinned DTO generation
check and architecture metadata. Linux full locked/offline workspace/all-targets
check and tests pass in the pinned image with read-only source/registry/native
mounts, no network, private IPC and no hardware/privilege/port grant. Each platform
passes **1,572 distinct tests / 37 groups / zero ignored**. Existing behavior tests
were expanded; no duplicate test count was added.

A separate final native Agent run on each platform confirms all **26 actual output
command matrices**. Linux also passes all 12 native vision tests and the existing
47-event Verified/stationary/Clean/reaped motion-model process bootstrap. These
bootstrap results concern the existing motion-model mode, not a visual worker.
All 510 independent input hashes match between platforms and the rehashed current
worktree. Owned container
`cb8fb6c2d940fbe4c41b6b3fc08d2ab44f0bc1b77094dc5a748a5ba9056c82af`
is stopped, removed and independently confirmed absent.

Evidence:

- `/tmp/kinetra-output-command-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-output-command-qualified-{mac,linux}-native-agent.log`
- `/tmp/kinetra-output-command-qualified-linux-{example-build,check,test,build,native-vision,native}.log`
- `/tmp/kinetra-output-command-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-output-command-qualified-verification.json`

An initial local compile check caught a missing digest Display implementation;
hex output was changed to direct bounded byte formatting. Initial Clippy also
caught an oversized argument fixture and inefficient format collection. Helpers
were factored within the same file and formatting avoids intermediate strings
in the command. The final gates above run after these repairs; no failed attempt
is counted as qualification.

Executable visual inference/storage, all-inference input journals, multi-model
retention, a user-facing native rerun command, real camera/domain calibration,
physical safety and the rest of the original product vision remain open.
