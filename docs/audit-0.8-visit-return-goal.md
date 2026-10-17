# 0.8 访问并返回原起点的可信完成判定检查点

日期：2026-10-05。属于已获认可的 proposal-0.8-real-gpt-autonomous-simulation 范围。
本检查点实现任务目标判定和完整原始 World outcome 的身份核对；不是持续
多步 Worker 或真实 GPT 验收。阶段 A 与完整愿景仍未完成。

## 完成条件与原证据

VisitAndReturnEvaluator 在任务声明时冻结 owner 提供的初始停稳测量，保留
原版本、来源、观察时刻和有效期。起点是历史目标常量，不能用它代替当前
反馈或延长原来源有效期。目标按声明的有限集合累计，可以以任意顺序访问；
提前回到 home 不完成任务。全部目标到达后，必须有新的实际测量独立验证
返回原始 pose 且停稳，才能产生私有构造的 VisitTaskCompletion。

WorldChildOutcome 只能由原始 World/物理联合回放或视觉 World/校准/物理三流
联合回放导出。保留完整 IntentProposal、原可信 ChildSettlement、最后原始
DeviceDispatchAck 和 MotionObservation。生产构造不可由调用者随意填写；
拷贝证据不产生权限，不能以模型文字、ACK 单独声明成功。事件缺失、错误
execution、未结束执行及校准降级拒绝规则继续有效。

目标判定与原 TaskPlanCoordinator 对齐完整声明、Succeeded 原 ledger 子项及
实际 activate 返回的完整提案，包含 skill/revision、invocation/child、principal/
session、原时间/期限、能力证据和完整 World 选择。相同运动/child IDs 配上
另一 principal 的提案仍被拒绝。原 task/lease 到期、倒退时间、重复证据、
非声明实体、frame/device 错误、home 被移位和过期反馈均不能增加访问事实。
独立目标容差再次核对 pose/heading/linear/yaw，不能把较宽子动作容差当作
任务完成标准。成功前用固定预算预分配证据槽；原总预算和期限不更新。接受延迟交付的目标事实会推进原任务决策时刻，
之后的任何 work/新计划不能倒退到该事实之前；被拒绝的 work 不扣费。

最后有效返回通过私有完成门关闭原协调器。Completed 阻止后续 bind/activate/
预算使用，Stop/到期不能把历史完成伪装成取消；取消后的迟到成功也不能
产生目标完成。目标证据拒绝原子地保留既有事实，不隐式退款、改写回执或
自动决定恢复政策；后续任务 owner 必须接入恢复与持久记录流程。

## 行为与真实原档案验证

6 个受控目标场景覆盖任意访问顺序、提前返回、最终关闭、重复、移位 home、
旧反馈/倒退时间、完整提案替换、不同 device、独立停稳容差、取消后迟到
成功、起点无效、非法反馈时限和延迟事实后的任务时间单调。fixture 使用仅 cfg(test) 构造；不是实际
连续三个仿真动作或模型决策的证据。

已有 native_visual_local_execution_arrives_stops_and_replays_actual_three_streams
实际 native/Sim 动作停稳、保存、关闭、重开原三流档案。新增断言证明导出
outcome 的完整提案、确认、最后观察与档案逐项相等，原钟不变；新增独立
native_visual_world_outcome 标识明确 task_completion=false。原结算及 90 个
原生标识继续保留。没有新 crate、依赖或协议 schema 变化；领域实现文件
保持单一职责，未扩大 BoundSkillPlan 的内部可见性。

## 最终资格

最终两端 RUST_TEST_THREADS=1；预构建实际 Worker/Supervisor 和独立 SDK 示例，
启用固定 native ONNX 1.23.2。中途修正后的旧检查已中断并清理，没有计入
最终资格。最终冻结源码重新完整执行，不使用旧日志补足新结果。

| 检查 | Mac | Linux固定镜像 |
| --- | --- | --- |
| workspace all-targets | 1750 passed /38组 /0 failed /0 ignored | 同左 |
| fmt/check/clippy -Dwarnings/test | 四项全部通过 | locked/offline check/test；镜像无fmt/clippy工具 |
| 新目标判定场景 | 6项通过，明确受控fixture | 同左 |
| 原OpenAI受控场景 | 15项通过；未请求真实API | 同左 |
| Worker /视觉场景 /原生标识 | 150 /83 /91标识各一次 | 同左 |
| Agent native /ONNX native | 27 /16，无跳过 | 同左 |
| 选定source/schema/model/frozen输入 | 563，运行前后不变 | 与Mac完全相同 |

Protoc35.1原生成DTO逐字节一致，13crate机器依赖图通过；实际 Check、Run、
旧监督和公开视觉入口、独立SDK原档案重开、模型/部署原始只读重放、4096
输出逐位重现及原事件核对保持通过。独立校验器检查命名场景、91标识各一次、
计数、源码/原日志hash、真实入口档案和验证容器不存在。

相对 World结算检查点仅9个源输入变化，其中新增 goal.rs、goal/tests.rs：

- `crates/kinetra-runtime/src/lib.rs`
- `crates/kinetra-runtime/src/semantic.rs`
- `crates/kinetra-runtime/src/semantic/autonomy.rs`
- `crates/kinetra-runtime/src/semantic/autonomy/coordinator.rs`
- `crates/kinetra-runtime/src/semantic/autonomy/goal.rs`
- `crates/kinetra-runtime/src/semantic/autonomy/goal/tests.rs`
- `crates/kinetra-runtime/src/semantic/plan.rs`
- `crates/kinetra-runtime/src/semantic/plan/settlement.rs`
- `crates/kinetra-worker/src/vision_tests.rs`

目标实现353行，目标fixture405行，协调器475行、结算357行；各自保持单一
职责。原大型视觉测试仅增加原档案断言，其 outcome 检查抽为局部辅助函数。
没有生产放宽期限或删除旧安全场景。串行最终资格不能证明整仓库并发资格，
历史并发超时的完整原因仍未证明。

固定Linux镜像
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`；
最终自有容器 `0d2a9f1e75e8b885813cc77a3a638d077807d39b056389c1188c0808f0443e4d`
已stop/rm且独立inspect确认不存在。源码/registry/native库只读、无网络、
私有IPC。此前中断的Mac验证进程已核对全部退出，Linux容器也独立确认不存在。

以下为本机当前可核查的临时证据，未宣称已发布为持久CI：

- `/tmp/kinetra-visit-goal-qualified-mac.py`
- `/tmp/kinetra-visit-goal-qualified-linux.py`
- `/tmp/kinetra-verify-visit-goal.py`
- `/tmp/kinetra-visit-goal-qualified-final-test.log`
- `/tmp/kinetra-visit-goal-qualified-linux-test.log`
- `/tmp/kinetra-visit-goal-qualified-mac-source-manifest.json`
- `/tmp/kinetra-visit-goal-qualified-linux-source-manifest.json`
- `/tmp/kinetra-visit-goal-qualified-verification.json`
- `/tmp/kinetra-visit-goal-qualified-verification.log`


## 尚需实施

持续同一个 SimMobileBase 的 Worker 任务 owner、任务 SDK/显式协议、原上下文
与调用去重 journal、逐步证据独立重开、真实 GPT 工具闭环与自然过期后恢复
继续实施。当前 OPENAI_API_KEY 未配置，未运行真实请求，不查看或记录密钥。
阶段 B Memory、阶段 C 选定真实硬件与阶段 D 现场视觉按原完整愿景单独验收。
本检查点不能替代上述任何最终条件。
