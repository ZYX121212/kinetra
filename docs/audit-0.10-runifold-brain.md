# Runifold brain integration evidence

Date: 2026-10-05. Scope: local persistent mobile-base simulation and provider
normalization, not dance learning or production hardware commissioning.

## Implemented boundary

The existing `kinetra-openai` adapter exports `BrainProvider`, `BrainConfig`,
`BrainClient` and `BrainConversation`. Runifold and its provider subset are pinned
to 0.10.1, with default facade runtime features disabled. Only the external
adapter depends on Runifold. Adapter and supervisor require Rust 1.88; domain
and control crates retain their Rust 1.85 declaration. This is a declared minimum,
not a claim that Rust 1.88 was independently qualification-tested.

Provider selection is explicit. Only the selected environment key is loaded;
keys and provider response bodies are excluded from failure diagnostics. Worker
launch removes both OpenAI and DeepSeek key variables. Credentials used for the
live check stayed in process memory; no key was written to a source/config/log.

The typed model proposal path retains original call IDs and continuation,
rejects duplicate/parallel calls and missing/mismatched tool results, burns failed
attempts, limits context to 64 KiB and normalized response to 128 KiB, and closes
uncertain conversations. Known originally allowed tools with well-formed JSON but invalid schema or
currently unoffered tool selection yield only `RejectedProposal`, containing no executable fields.
Their original call receives explicit non-execution feedback; the supervisor
permits at most two corrections without resetting context, deadline or model
budget. Unknown tools, duplicate JSON, parallel calls and uncertain transport
still close the task. Runifold's provider implementation additionally bounds
complete HTTP response ingestion to 32 MiB before our smaller normalized check.
Model budget is conservative admission usage; reported usage is separate.

Reviewed DeepSeek profiles are exact `deepseek-flash` and `deepseek-v4-pro`,
listed by the live account model endpoint and documented in the provider's
[official tool API](https://api-docs.deepseek.com/api/create-chat-completion/).
Tool/reasoning capabilities are explicitly declared for those names. The first
bounded task uses non-thinking mode; unknown names retain conservative Runifold
capability checks. The trusted caller narrows each turn to a state read or an invocation, and uses
a named tool choice in non-thinking mode. Verified visited/remaining target
lists are returned as task progress, avoiding reliance on model recollection.
Tool schemas and trusted validation still enforce one proposal
per turn even if a provider ignores the parallel-call option.

## Local execution

Supervisor `--brain-sim ABSOLUTE_WORKER PROVIDER MODEL` starts a local
`--brain-sim-session` worker. This development pipe has finite command count,
128-byte commands, one queued ingress item, and bounded responses. It is not
an authenticated production/public Agent socket. It reuses the persistent owner
and original typed World skill, task admission, authority, two safety gates,
policy/control, original replay settlement and measured-home goal evaluator.
Model/network/pipe IO is outside actuator ticks. Model sees no device, actuator
or permit. Model quota is burned independently on the worker's original task.
Stop and parent loss settle the sole active child without resetting its budget.

The worker independently chooses fresh observations and checks selected World
record freshness. Model coordinates are unavailable. A discovered state context
is single-use for invocation in the supervisor; worker scene mismatch rejects.
Fresh per-run task/session/clock identities separate development runs.

## Evidence

Native Runifold loopback HTTP fixtures exercised OpenAI Responses and DeepSeek
Chat Completions, including a second request carrying the original tool result.
These are actual local HTTP tests with fixed responses, not live supplier checks.
Additional behavioral tests cover cancellation, deadline, uncertainty, quotas,
wrong model/tools, parallel/duplicate calls and result rejection atomicity.
Host-clock worker integration tests exercise persistent three-step completion,
active stop and parent pipe loss, with verified stationary terminal feedback.

The final `deepseek-flash` task used six model tool calls, visited target 4 then
5, and returned to original home 6. All three actions produced verified original
outcomes; final task feedback was completed and stationary, and the worker was
reaped with exit status 0. Approximate final pose in that normal run was (0.000226, 0.009727) metres,
within the independently configured 0.01 m verification limits. Earlier failed
integration attempts did not establish completion and were separate fresh tasks.
Local controlled-stimulus bridge qualification also visited 5 then 4 then home.
A separate final live instruction explicitly requested target 5 before 4. The
model obeyed this order and returned home, again with six tool calls, three
verified outcomes, stationary completion and clean worker exit. Approximate
final pose was (0.009875, 0.000230) metres. Earlier parallel calls, stale tool
selection and malformed arguments were rejected without dispatching the
rejected proposals; failed tasks never yielded a goal-completion claim.
No live OpenAI execution was attempted.

Temporary local evidence logs are `/tmp/kinetra-runifold-adapter-tests.log`,
`/tmp/kinetra-runifold-bridge-tests.log`, `/tmp/kinetra-runifold-live-result.log`,
`/tmp/kinetra-runifold-check.log`, `/tmp/kinetra-runifold-clippy-workspace.log`
and `/tmp/kinetra-runifold-final-workspace.log`. They contain no credentials.
Final macOS workspace qualification completed successfully: 1,794 tests across
43 groups, zero failures and zero ignored tests. Native ONNX checks were enabled
with the qualified 1.23.2 library and the prebuilt original replay example.
Formatting, all-target compilation, clippy with warnings denied, and architecture
metadata validation for 13 crates also passed. All 380 Rust source/manifest/lock
files remained unchanged during the final full run. Earlier full runs had native
World timeout and relay EOF failures; they remain recorded in earlier logs and
are not represented as successful checks. The final full run included and passed
those scenarios. No combined-source Linux rerun was performed.

## Remaining milestones

No live search provider, autonomous reference-to-dance candidate generation,
new dance execution/training, cross-task experience storage, video understanding,
durable process restart, production authentication or physical device integration
is qualified by this checkpoint. The 0.9 learning foundation remains a separate
contract; a model conversation and visit-and-return outcome do not prove AGI.
