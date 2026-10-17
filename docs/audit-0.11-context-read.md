# 0.11 第十检查点：原任务上下文读取预约与完成复核

本批接续已认可的既有 runtime/Agent 边界，将 Context 组装从单次同步入口扩展为原任务只读预约与完成。它为后续非控制 IO 和可信路由提供接口，不代表 Worker 传输、模型工具、token 预算或真实跨任务模型调用已经完成。

## 原任务读取

ContextAssembler::begin 在捕获任何输入之前由原协调器烧掉一个共享 StateQuery 额度及原 ContextId。预约不可复制，保存完整原 TaskDeclaration、可信 operator scope、原 ordinal/requested_at、任务时钟和本地单调时钟双期限。最大子步骤 100 ms，原任务剩余寿命更短时相应缩短。丢弃、捕获失败、编码失败均不退款、不释放原因果 ID；Stop 沿原独立路径处理。

原协调器的私有进程内实例 lineage 同时约束 Memory 和 Context 预约；即使替代协调器的全部原声明、同 ID 与 ordinal 相同，也不能消费原预约。该 lineage 不进入归档，不是权限、身份认证或持久恢复证据。完成前核对实际原 owner、完整原声明、因果槽、开放状态、原任务寿命及当前协调器时间，再进行有界来源检查。完成后重复检查同一原预约。原 assemble 入口复用 begin/finish，不额外重复计入额度。

完成时使用可信捕获时刻评估当前有限观察，保留原 source/version/observed_at/valid_until。原进度和累计用量从当前原 owner 日志读取，预约期间的其他工作仍计入快照；不得恢复预约时的旧计数。输入只允许已捕获的有界 views；同步 source 回调必须为非 IO 的有限工作，这里不提供文件、网络、模型或设备后端。

## Agent 只读接口与完整记录

AgentContextQueries 由已绑定的 AgentTaskBinding 和可信 scope 建立。可信调用者选择原 ContextId 和 body/skill/frame/confidence/scene profile。finish 必须仍匹配同一委托 profile 与 scope；不匹配返回 ProfileChanged，不发布旧数据。模型不接收 owner、预约或 profile 写入入口。

完成组装后严格编码完整 ContextArchive v1，再独立解码核对领域重建与全部原字节 SHA。结果含原 requested_at/charged ordinal、实际 assembly instant 的 packet 和完整 canonical record。所有构造、编码、解码与复制完成后再次检查原双期限，再交出结果。没有部分编码、静默截断或归档恢复权限。后续传输延迟仍须在可信路由交付时再次评估；该结果不是未来接收时的最新状态保证。

## 行为证据

七项新增 Agent 行为测试覆盖读取前收费、预约期间其他工作累计、完整记录/独立 digest 和 Historical 重开、同声明/ID/ordinal 替代 owner 拒绝、丢弃与错误后不退款和不重用 cause、小原查询预算耗尽后 Stop 独立、四类 profile 与不同机器人 scope 拒绝、替换完整原 limits 不收费、停止后/倒退/外来时钟/恰好子步骤期限拒绝、暂停 simulation 不能延长实际墙钟等待，以及剩余任务寿命缩短双期限。

现有实际保存 Episode A→B 测试改用 Agent 的预约/完成接口，并继续完整 Context 文件冷重开、原 query SHA 和原 Episode 独立来源核验。B 没有 World/机器人观察、动作或模型调用，来源 A 的时间、B 的身份与累计额度保持。它仅证明原始经验通过新的只读 facade，不能作为 B9 真实模型使用证据。

## 工程资格

macOS 项目内固定源码完整执行 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy 与全目标 test 七阶段，全部退出 0。**2,065 项测试 / 55 组，0 失败、0 忽略**。实际 ONNX Runtime 与公共回放入口已配置。13-crate 架构元数据检查通过。

固定源码共 1,081 项完整输入，资格期间逐 SHA 不变；当前与固定源码的 699 项编译输入集合逐 SHA 一致，七份日志摘要一致。本批改变 11 项编译输入，其中两项普通实现/测试新文件；Cargo 声明/依赖/原协议版本均未变。见[资格记录](../tmp/context-read-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/context-read-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/context-read-qualification-2026-10-08/test.log)和[检查点摘要](../tmp/context-read-qualification-2026-10-08/checkpoint-summary.json)。两种实际存储故障下的 Worker 停稳、原任务不变与原 child 独立重开标记再次核对通过。

完成前修正局部接口名称/可见性与测试夹具严格 Clippy 问题，没有放宽检查或删除行为覆盖。为完成夹具清理主动结束的第一次未完成构建保存在 [中断记录](../tmp/context-read-qualification-2026-10-08/interrupted-before-fixture-cleanup/worker-build.log)，未计为通过。最终采用项目内固定源码与独立后台进程完整重新执行七阶段，原归档检查点的源码、日志与证据仍保留。

不新增 crate、依赖或依赖边，不改变协议 schema/frame/version。现有 task/autonomy 模块内增加普通实现与测试文件；完整 Archive v1 复用原字节结构。supervisor 不获得 runtime 依赖。

## 后续范围

继续完成 ContextQuery/Response 可信传输路由、Worker 捕获/受委托来源与最新 store、固定槽非控制 IO、交付前复核、模型工具及 8k 输入/2k 输出/原任务 100k token 连续限制。生产 Context/query 副本保留删除、当前真实观察纠错和真实 A→B 模型使用仍单独验收。本批没有真实 API、实机或相机资格；全愿景保持实施中。
