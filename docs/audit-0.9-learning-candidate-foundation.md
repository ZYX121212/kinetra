# 0.9 参考动作候选与身体适配基础

日期：2026-10-05。属于已明确认可的
[仿真自主学习架构](proposal-0.9-autonomous-learning-simulation.md)。
本检查点实现纯领域候选、身体适配和有限学习预算；不代表 L0-L5 验收。

## 当前实现

core 增加 LearningReference、DanceCandidateScope、DanceCue、DanceCandidate。
保留原 task/principal/session/期限、来源 URL/摘要/大小/获取时间、身体版本、
候选 revision、相对目标、到达拍点和停顿。候选最多 32 个目标、60 秒，引用
内容大小最多 256 KiB，URL 最多 2048 字节；分配发生于构造阶段。

相同 TaskId 但不同 principal/session/原期限的参考不能复用。未来获取时间、
混合局部坐标系、重叠停顿、空/过量目标及跨原任务期限均拒绝。
LearningReference 是适配器提供的来源声明，不证明发生了网络获取，也不
校验内容摘要真实性；HTTPS 来源标签检查不替代未来 HTTP 层的完整 URL、
私网、重定向与响应体访问检查。测试中的 example.org 和摘要均明确是 fixture。

runtime 增加 PlanarDanceBody 和不可直接构造的 CompiledDance。依据独立身体
范围与速度界限，将局部目标转换为当前 map 目标和类型化 MoveTo 意图；
保存原参考、候选、起点反馈、状态版本/来源/有效期和绝对拍点/停顿结束时刻。
身体版本/设备/完整任务范围不符、移动起点、反馈过期/重写时间、期限不足、
局部目标越界和必要速度超限都拒绝。没有舍弃停顿来转换成普通 MoveSequence。

这是静态必要条件检查，不验证加速度、动力学、障碍、追踪、停稳或拍点质量。
CompiledDance 不授予权限，不发布技能、不调设备，不产生 trial/成功回执。
后续 owner 仍须做真正隔离试演、逐动作授权、双层安全、当前环境检查及停止
验证；通过 compile 不能直接获得正式执行。当前没有舞蹈完成评估器。

TaskLimits 增加显式有限学习额度（最多 8 次检索、16 次候选、8 次试演）；
旧构造和 SIMULATION 均默认为零，不自动开放原任务的学习功能。学习工作
由原 TaskWorkBudget/TaskPlanCoordinator 在原 TaskId/期限下计数，无退款或
reset API，拒绝不部分扣费、不推进时间，Stop 独立于查询/学习额度。
额度是工作计数，不是执行权限；集成 owner 必须在调用外部服务/检查候选前
预留，当前接口没有自行发起检索或试演。累计字节、token 与持久调用去重
仍需 owner 进一步接通，不能用这些次数替代完整任务成本总账。

## 验证范围

新增 10 个受控行为测试，覆盖来源/完整任务范围、期限/容量/拍点/停顿、局部
坐标变换、越界/不可能速度、过期/移动/重写起点、原任务累计学习额度、
失败不退款和额度耗尽后仍可取消。测试没有真实参考资料或真实模型。

本机 macOS 最终源码完整执行以下检查：

| 检查 | 本次结果 |
| --- | --- |
| cargo fmt --all -- --check | 通过 |
| cargo check --workspace --all-targets | 通过 |
| cargo clippy --workspace --all-targets -- -D warnings | 通过 |
| cargo test --workspace --all-targets | 1768 passed / 39 组 / 0 failed / 0 ignored |
| 新候选/适配/学习预算行为 | 10 项通过，受控 fixture |
| 机器依赖声明 | 13 crate 检查通过，含排除的 native workspace 图检查 |
| 既有持续仿真机制入口 | 同一设备 3 步、原起点返回和停稳；中途取消停稳均通过；model=none |

原 native ONNX 使用已存在且匹配本机平台的 1.23.2 库，完整测试按
RUST_TEST_THREADS=1 执行，预构建实际 Worker/Supervisor 和 SDK 回放示例，并
显式提供 KINETRA_VISUAL_REPLAY_EXAMPLE。首轮缺少该示例的环境路径，导致
两个原公开视觉 case 失败；保留首轮日志，补齐环境后重新跑完整最终批次，
没有以局部补跑拼接整仓库成功。原生启用不等于舞蹈或实机资格。

本次选定的 13 个源/契约/依赖清单文件在验证期间摘要不变；不是整仓库
所有文件的冻结声明。代码没有增加 crate、外部依赖或协议 schema，依赖图
边不变。没有另跑合并源码的 Linux 测试，不把此前 0.8 Linux 结果当成本次结果。

本机材料（临时工件，不宣称持久 CI）：

- `/tmp/kinetra-learning-fmt.log`
- `/tmp/kinetra-learning-check.log`
- `/tmp/kinetra-learning-clippy.log`
- `/tmp/kinetra-learning-workspace-tests.log`（首轮环境失败）
- `/tmp/kinetra-learning-workspace-tests-final.log`（最终完整通过）
- `/tmp/kinetra-learning-persistent-check.log`
- `/tmp/kinetra-learning-persistent-cancel.log`
- `/tmp/kinetra-learning-source-manifest.json`
- `/tmp/kinetra-learning-final-verification.json`

## 尚未完成

本次现场 OPENAI_API_KEY 未配置；未读取、输出或保存凭据值，没有真实 API
请求、真实搜索或真实 GPT 学习结果。0.8 持续仿真机制虽有现有源码，公开
真实大脑生产任务入口与持久任务记录仍需整合。先按 L0 完成真实模型闭环，
这些独立可验证的候选基础并不改变原实施次序。

Agent/协议学习接口、真正参考获取与校验、隔离试演、动态技能实例发布、
正式舞蹈执行/评估、跨任务经验存储、视频理解与更广泛泛化尚未完成。
没有把此基础检查点称为自主跳舞、视频学习、整个方案完成或 AGI。

本次未更改既有 autonomous_sim owner 或增加硬编码舞蹈成功入口。

后续进展：[隔离舞蹈试演检查点](audit-0.9-isolated-dance-trial.md)补充实际
仿真执行、原 episode 回放和有界停顿证据；本文件保留初始基础阶段的历史范围。
