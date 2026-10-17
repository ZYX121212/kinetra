# 0.11 第四十二检查点：Task 历史计划与进度事实投影

日期：2026-10-14。完整愿景未完成；本轮推进 Task 计划、尝试、未解决问题的领域事实投影。生产字节来源、持久发布和模型查询接入仍待完成，不称为完整 Task 记忆验收。

## 实现与来源边界

复用现有 runtime Memory/TaskJournalReplay，既有模块内新增普通实现文件，不增加 crate、依赖边、第三方依赖或协议 schema。窄接口 `MemoryTaskProjection::from_world_history` 接收独立原任务配置、完整有界历史 prefix 和先经 World/物理因果回放的 sealed outcomes；重新运行原 TaskJournalReplay，逐字段比较原接受记录，验证原计划、收费、物理回执及目标事实。

仅回放通过后生成 `task-progress-v1` RecordedFact：原完整任务身份/时钟/期限、全部目标/home、七项原累计 ceilings 和实际 usage、原 invocation/技能 revision/child execution/intent/entity、原绑定和 lease 时间、原 outcome/settlement/record 时间、尚未接受的目标，以及独立 final return 确认。子动作 VerifiedSuccess 不等于目标已接受；取消或物理停稳不构成任务成功。运行中 prefix 可记录历史进度，但不被提升为完成。

Memory 保持原 source scope、完整 task 和最后原 transition 时间；不会用当前 now 重写历史，不退款、不恢复预算/任务或执行权。正文仍为原 2 KiB 上限，容量不足明确拒绝完整投影，不删除旧失败或未解决问题来塞入。

本接口是纯领域投影，并不核验原 bundle 的文件 digest/version、认证 producer 或持久化。可信适配器仍须独立绑定 origin/runtime/generation、完整 Task/World/物理原字节并严格核验当前来源。已有 declaration reader 继续只接受原 TaskOriginArchive，不把进度文本当作可查询来源。本轮未添加 producer/登记文件格式、模型写入工具或新 API 请求。

## 行为验证

实际持久 Sim owner 产生原动作和回执，独立 Task 回放验证正常三动作完成、未完成 prefix、已成功 child 尚未 GoalAccepted、未提交的过期 World refusal、取消、安全停止、缺少物理来源、伪造完成、retimed source 和 foreign task。容量案例保留原 6 motions / 2 recoveries，先产生两个真实未提交拒绝，再完成三动作；全部原历史可以回放，但其完整进度正文拒绝 Capacity，原 5 motions / 2 recoveries 消耗不变。

所有新行为用 provider=none，不冒充实际模型证据。

固定源码七阶段全部通过：Worker/supervisor 构建、独立回放入口构建、协议生成一致性、格式、全工作区检查、严格 Clippy、全工作区测试。2,224 项测试 / 57 组，零失败、零忽略；13 crate 架构检查通过。固定全源码 1,169 个输入，其中 754 个编译/架构输入；相对第四十一检查点修改三个既有 Rust 文件，在既有 Task Memory 职责内新增一个普通实现文件。没有 crate、依赖边、第三方依赖或 schema 改动。

五个原事实行为标记全部经过最终测试日志独立核对，包括三个新增测试和两个既有历史回放测试的进度断言扩展。当前编译源码逐文件摘要与冻结输入一致，七阶段日志摘要、全部使用的二进制摘要及架构日志经过独立复核。

上一轮真实 DeepSeek H 的完整模型、物理以及 Task Memory/Context/规划关联历史已由当前构建、独立原 root 再次回放，三个 gate 均通过，实际原字节不变；全部原目标、预算、8 admissions、80k reservation、reported total=45,990、最大 input=7,704、三验证动作完成及原声明记录未改写再次核对。这个回放不发新 API 或动作，也不证明模型已经读取本轮进度投影。

资格与独立证据目录：`tmp/task-memory-progress-qualification-2026-10-14/`，总核验 `independent-verification.json`，冻结与七阶段 `qualification.json`，原实际 H 回放 `task-live-independent-replay.json`。尚未完成的生产来源和模型查询验收均在总核验中显式为 false。

## 后续必须完成

将完整原 Task prefix 与其独立 World/物理来源在既有 Worker 普通 IO 边界登记、冷重开和核验，接入 Task Memory 查询/Context 来源复查，覆盖进度更新及旧引用撤回。模型真实读取进度并据此决策的验证尚未执行；历史声明案例回放只证明兼容性。Knowledge、生命周期/压缩、长期容量、学习、OpenAI/GPT、实机/相机及完整愿景其他要求仍未完成。


下一步的既有来源锚点已确认：`EvidenceCapture::checkpoint` 在 owner idle 且 retained children 与写入数量一致时发布独占 `session-prefix-{index}.pb`，必要时同时发布 `world-prefix-{index}.pb`，不会从 tick 发起 IO。原 `transitions` 先冷重开 TaskTransitionArchive，再经 `transition_replay` 比较每个重建 record 的完整 canonical bytes。完整结束后的 `session_replay` 已通过原 session-close 绑定 origin、command extent、prefix、World 和每个 `step-{index}.pb`，但这个 close 不能冒充运行中的 prefix 完整性或实时 Task progress 来源。后续接入应复用这些原事实和普通来源工作线程，保留当前 scope、原查询收费/双期限、当前来源重查及撤回规则，不从模型文本或最终 phase 反推中间计划与目标事实。


另一个已核实的接入约束：现有 `MemoryIndex::query` 按 ID 确定性排序，并非按来源时间取最新；单次命中最多八条。因此生产接入不能简单为每个 prefix 插入新 ID 并假定检索到最新进度。需设计同一进度记录的 revision 更新，保留最初创建时间与第一原 prefix 证明，新 prefix 必须延续同一完整原声明及既有 transition 前缀，且当前/初始源都须独立冷重开与核验；原 query 不改写，Context 对旧 revision 撤回。当前 `MemoryTaskProjection` 仅生成一个静态已验证 prefix，record 创建时间等于该 prefix 原时间，尚无保留最初创建时间的进度 correction factory；在补齐这一点前不能直接将其接到生产更新入口。不能为绕过正确版本语义而修改全局查询排序或丢弃旧失败记录。
