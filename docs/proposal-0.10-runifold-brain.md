# 0.10 Runifold brain integration

Status: approved by the user's instruction to adopt Runifold and implement it.

## Boundary and migration

Extend the existing `kinetra-openai` external model-adapter crate with a private
Runifold-backed provider-neutral module. Retain the existing fixed OpenAI API
for compatibility. No crate moves or new Kinetra dependency edges are needed.
The supervisor composes this adapter on ordinary non-control execution threads.
OpenAI and DeepSeek use independent credentials and explicit provider/model
selection; there is no automatic provider fallback after an uncertain request.

Runifold model protocol and provider adapters are pinned to 0.10.1. Only the
provider/model subset is initially enabled; no database, MCP, workflow, media,
hardware, or browser adapters are introduced. `reqwest` 0.13 supplies bounded
HTTPS transport policy. Declare Rust 1.88 for the external adapter and supervisor to match Runifold.
The domain/control crates retain their Rust 1.85 minimum.

## Execution contract

Provider-neutral conversation produces at most one validated typed tool proposal
per turn. The trusted caller executes it separately. No device, actuator, permit,
or authority object crosses the model boundary. Original tool IDs, complete
continuation, finite calls/context/token limits, cancellation and the original
deadline persist for the task. Malformed, interrupted or ambiguous provider responses close the conversation.
A known offered tool with well-formed JSON but invalid argument schema yields
only a typed rejected proposal. The supervisor returns a non-execution result
and permits at most two schema corrections under the unchanged model/task
budget and deadline; it never retries an uncertain physical action.

The first executable integration uses the existing persistent mobile-base
simulation and visit-and-return goal. Bounded local worker messages select only
known World entity IDs; the worker independently obtains fresh World records
and runs existing task admission, authority, safety, control, verification and
receipt settlement. Model text does not determine completion. Stop remains
available independently of model tokens, and worker loss cannot become success.
This development interface is local simulation only, not an authenticated
production transport or hardware interface.

## Verification and remaining learning work

Test native provider normalization, original tool-result identity, deadlines,
cancellation, context/call/token limits, duplicate/parallel tool rejection and
multi-turn continuation. Verify the persistent worker loop and original physical
goal separately from live provider acceptance. Run all repository checks.

The 0.9 research/candidate/trial/experience milestones remain required. This
integration is not evidence of autonomous dance learning, video understanding,
AGI, live provider success, durable restart recovery or real hardware support.
Actual provider acceptance requires locally configured credentials; never put
keys into recordings or command-line arguments.

GPT 原加密续接兼容见 [验收记录](audit-0.8-openai-encrypted-continuation.md)；保留完整必要续接，仍拒绝明文思考和未知供应商载荷。

2026-10-07 用户授权的 DeepSeek 真实模型正常任务及一次故障恢复通过，原模型/Worker 记录保存后独立回放通过，见 [验收记录](audit-0.8-deepseek-live-simulation.md)。这不是 OpenAI/GPT、Memory 或实机验收。
