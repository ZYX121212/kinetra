# V0.6 executable native model bootstrap qualification

## Implemented application path

The deterministic worker accepts an explicit trio of absolute paths:
`--model-runtime`, `--model-artifact`, and `--model-recording`. All three are
required together. Duplicates and unknown arguments fail rather than silently
overriding configuration. The existing MuJoCo-shared worker rejects these
options; native simulator qualification is unchanged.

This first executable profile is deliberately pinned to the existing
`motion_delta_v1.onnx` digest, tensor names/shapes and known-answer vector. It
is not an arbitrary-model configuration format or an automatic backend selector.
The caller must supply a reviewed native runtime library. No implicit environment
variable, library search path, download or system installation is introduced.

After session handshake provides a fresh control-clock identity, but before
capability discovery or actuator-thread startup, the application owner:

1. Creates an exclusive deployment coordinator and a new mode-0600 recording
   file with `create_new(true)`. Existing files, including symlinks to existing
   paths, cannot be overwritten by this operation.
2. Starts the bounded four-receipt recorder and uses `load_initial_observed` to
   load, validate and select the pinned model under actual host timestamps.
3. Waits outside control for the startup receipt to be synchronized, rechecks
   current readiness, and only then starts the control and discovery path.

The manager stays on the application owner while the control thread executes
the existing rule policy. It is never passed into the control thread. After
control and egress terminate, the application calls `unload_active_observed`,
requires a committed shutdown, seals recording, and collects the file worker's
result before a successful process exit. Failed loading preserves its rejected
receipt and performs bounded explicit cleanup where needed. Session and cleanup
errors are retained together rather than one silently hiding the other.

Native work is synchronous and cannot be preempted once entered. The internal
deployment deadline is 30 seconds and recording waits are bounded to 2 seconds.
The supervisor CLI's opt-in profile uses a 10-second discovery deadline and a
5-second shutdown deadline; expiry may terminate/reap the whole worker and leave
an explicitly incomplete record. These are lifecycle bounds, not hard-real-time
guarantees. Ordinary startup retains the previous rule-only timings and behavior.

## Parent configuration and command

`WorkerArguments` accepts at most eight unique flag/value pairs and 8 KiB of text.
It rejects NULs, malformed flags and overrides of supervisor-owned socket,
runtime and generation arguments before cloning inputs. Values remain literal
arguments to `Command`; no shell or inherited child environment is used.
`Supervisor::spawn_with_arguments` retains the existing exact manifest and
capability checks, bounded failure cleanup and reaping contract. Existing
`Supervisor::spawn` supplies an empty argument set and remains source compatible.

Launch options are not cryptographic model attestation. The worker still
advertises the deterministic capability profile because physical policy semantics
have not changed. The local deployment stream separately records actual model
identity, artifact revision, fresh generation, clock, resource and lifecycle.
The parent supervisor links no ONNX runtime, device or Kinetra runtime crate.

From the repository root, after building the worker and supervisor:

```sh
cargo build -p kinetra-worker -p kinetra-supervisor
target/debug/kinetra-supervisor /absolute/path/to/kinetra-worker deterministic-sim-worker 0.25 \
  --model-runtime /absolute/path/to/reviewed/libonnxruntime.dylib \
  --model-artifact /absolute/path/to/motion_delta_v1.onnx \
  --model-recording /absolute/new/model.stream \
  --archive /absolute/new/episode.kep
```

The model stream and physical archive must use different new destinations.
They are separate artifacts in this profile, not an automatically model-linked
Episode bundle. A model-shutdown failure makes the supervisor command fail even
when the earlier physical action succeeded; an optional physical archive still
preserves that action's actual evidence.

## Qualification evidence

New tests cover bounded/literal launch arguments and protected identities,
duplicate/partial configuration, archive-only/rule-only compatibility, real
child startup with native ONNX, persistence before discovery, explicit shutdown
and history recovery, rejected bootstrap before discovery, and no overwrite of
existing recording. The native process test also completes and replays physical
rule execution while the model remains resident. It does not relabel that action
as learned inference.

The command-line smoke run under `/tmp/kinetra-native-bootstrap-cli.Kkdamq/`
used the reviewed runtime library, produced a 48-event verified physical action,
reported a stationary observation and clean/reaped exit, and saved both
`episode.kep` and `model.stream`. Offline inspection confirms a complete
972-byte model stream with committed initial load and explicit unload, ending
with no selected owner. The existing offline join command created `bundle.kep`
and replayed its 48 events to `Completed`, with `model_selections=0` as required
for the still-rule-controlled physical execution. The existing ONNX artifact SHA-256 remains
`12aaefeb373a15a23dcbff24f2dcdbdc37be0f3b65eab651b9058085e83d47b4`;
the qualified dylib SHA-256 remains
`92500010659b052368797e30c1841956b0efd699a8061ef8b3b25f27449c86e7`.

Final sequential qualification under `/tmp/kinetra-model-bootstrap-final.KhG5EN/`
passes **784 workspace tests** across 26 groups: nine added tests over the prior
775 baseline, including all six native ONNX-dependent cases and all 37 worker
process tests. Formatting, all-target check, warning-denied Clippy, Rust 1.85.0
check, warning-free documentation, runtime compile-fail doctest, pinned protoc
35.1 DTO verification, 11-crate architecture metadata and offline dependency
checks pass. The excluded MuJoCo worker passes `DOCS_RS=1` Clippy only; no native
MuJoCo or hardware run is claimed. The earlier full run at
`/tmp/kinetra-model-bootstrap.951ZPd/` also passed before the final post-recording
readiness check was added. Initial compile/lint diagnostics were corrected;
no focused or full behavioral test failed in this turn.

## Remaining vision and boundary review

This is concrete opt-in executable bootstrap, not a completed AI-native robot
runtime. Live model request/result handoff, policy selection, model deadlines
during execution, fallback routing, health renewal, model-profile attestation,
native inference process isolation, deployment restart, unified model/physical
streaming and hardware validation remain open. In particular, the demo still
uses the deterministic rule policy; resident model loading is not evidence of a
learned-policy control loop.

The Rust skill prompted a size review. Application composition remains in the
approved worker boundary; its ordinary private bootstrap implementation is a
316-line file. Existing large control-owner/test files were not structurally
split or given new responsibilities from other layers. Parent arguments remain
in the existing process-configuration boundary. No new production crate, domain
boundary, dependency, unsafe Rust, mutable global or unbounded work queue was
introduced. The core, runtime, Agent and wire schemas were not changed. Native
load/unload, recording waits and file operations stay outside actuator control.
