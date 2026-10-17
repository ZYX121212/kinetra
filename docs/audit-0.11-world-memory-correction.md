# 0.11 第二十九检查点：可信原 World 来源驱动的持久 Memory 纠错

沿用已认可的 runtime/Agent/Worker Memory 与 Context 模块职责，只增加现有模块内一个普通实现文件和一个集成测试 fixture；没有新增 crate、依赖、供应商、身体或协议版本。模型和 Agent 不获得写入入口或设备句柄。

## 纯候选与受信任持久入口

`MemoryEpisodeProjection::corrected_world_record` 使用两个独立完整 World/物理回放的结构化事实生成候选。它核对原条目与旧事实、准确 expected_revision、作用域、同实体和同几何 frame，要求新来源及严格后继的同 clock/epoch 完成时刻，新观察不早于旧来源完成时刻，并要求几何或类别实际变化。伪造正文、非 World 投影、重复来源、无几何变化、不同实体/frame 或无法比较的时间均拒绝。这是纯候选构造，不提供 IO、权限、设备或新执行。

候选保留原 MemoryId、created_at 和 retention，revision 递增；正文、条件、证据和来源来自新执行的规范投影。旧执行仍然是原来的失败或成功，不能把旧失败改称成功。当前仓库的新版本可以描述新的成功经验，不恢复历史执行许可、owner 或任务完成状态。

显式普通管理进程入口：

```text
kinetra-worker --memory-correct-world REPOSITORY ROBOT_ID MEMORY_ID EXPECTED_REVISION ORIGIN_FILE WORLD_FILE
```

两个 ID 必须是 32 位小写十六进制，revision 为规范十进制。仓库与来源属于已有严格本地 Sim 存储配置；源路径绝对、父目录规范且 0700，完整原文件要求 0600、单链接、同目录 UID 和稳定文件身份，有既有有限大小限制。新来源使用完整原 TaskOrigin 和 World 字节，重新建立既有 commissioned Sim profile，独立回放原动作/World/停止/结果。不从模型文字或当前 Memory 正文重建物理来源，也不支持未知身体或任意视觉/关节流。

管理进程取得现有 MemoryArchiveStore 的唯一仓库写者，重新加载完整当前仓库，确认原 revision，再完整复查旧登记来源；生成下一版本、登记新来源、重新捕获核验其完整当前字节，并在提交前复查新输入及旧/新登记来源。最后按原仓库 generation 原子发布，并冷加载确认新仓库。冲突、损坏、缺失、权限或容量错误不覆写已有仓库；已有登记关联必须逐字节一致，不能借纠错覆盖同摘要但不同关联的来源。

来源关联元数据使用来源本身的原 execution ID 和 recorded_at，避免用纠错后的旧 MemoryId/created_at 假冒新物理来源。普通自动导出的关联字节保持原样。归档、检索、Context、Stop 和本地设备控制仍在原职责边界内；这不是模型 mutation tool 或在线控制操作，也没有声称所有既有持久 IO 已转移到生产异步路径。

## 提交回执与旧查询

成功入口输出包含原因果 ID、实际发布时间、MemoryId、原/新 revision、原/新仓库 generation、原/新完整归档摘要及原/新来源摘要的 JSON 提交回执。回执明确 execution_authority=false、new_execution=false。这是可记录的管理结果，尚未新增独立持久 mutation journal、崩溃恢复或跨文件事务协议；发布后的目录同步失败仍沿用既有明确 durability-unknown 行为，不能把这类失败概括成总是保留旧版本。新来源登记完成而仓库提交失败时允许留下有限来源文件，不能据此声称 Memory 已提交。该本地入口使用已授权操作人员和原 scope，不是远端认证服务。

旧已交付查询完整字节保留。下一次 Context 读取最新仓库时，把其中已变更 revision 的原引用明确排除为 WithdrawnOrChanged，不重写旧查询、不重置原查询消耗。新的查询重新核验新版本关联的完整当前来源，才能返回该经验；来源丢失或损坏不由缓存冒充可用。

## 实际行为验证

两个实际仿真 Worker 和一个独立管理进程：A 的 scene_change_once 在原选择后实际改变实体位置，第一动作失败但停稳；新的 state/selection 驱动第二动作核验成功，原任务目标仍未完成。A 正常停止/关闭后导出两条完整原经验。独立 B 先查询旧失败经验；管理进程将同一原 MemoryId 从 revision 1 发布至 2，关联原第二动作的新成功来源。

冷加载验证新仓库 generation +1、旧身份/创建时间/保留策略保持、新正文/证据/来源对应第二动作。B 的下一 Context 排除原已交付旧 revision；新的 Memory 查询返回重新验证的新经验。旧失败完整物理来源和原 query bytes 保持原样。B 无需接触 A 的设备或恢复 A 的 owner，纠错也没有创建第三次物理动作。

实际独立管理进程拒绝旧 revision、重复新来源、不同 Robot scope、已删除旧登记源和损坏的新完整源，逐字节核对仓库未变化。另一个实际 Sim 来源的纯工厂测试独立回放两次原动作，核对 stale revision、重复源、伪造旧正文、同几何不同执行均被拒绝。命令与恢复由 fixture 控制，provider=none，不是模型决策或真实 API 证据。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,180 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,139 个输入，其中 739 个编译/架构输入；相对第二十八检查点 13 个编译输入变化，包括 2 个现有模块内普通实现/测试文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及三项新增实际进程/实际 Sim 标记；最终文档更新后再次核对编译源码。

证据见[固定源码资格](../tmp/world-memory-correction-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/world-memory-correction-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/world-memory-correction-qualification-2026-10-08/checkpoint-summary.json)及[完整测试日志](../tmp/world-memory-correction-qualification-2026-10-08/test.log)。

## 尚未完成

本检查点推进 B5/B7 中具有独立新来源的显式持久纠错；不是自动长期知识位置写入，也不表示三类 Memory 的来源、保留/回收和生产 IO 已完整实现。不同 Worker 各自地图 frame 不能直接比较，真正跨地图纠错仍需独立标定/变换来源。真实 DeepSeek A→B 检索、Context 与新观察决策、供应商续接/窗口/token 预算、完整持久变更日志及现场硬件/相机仍需独立实现和验收。完整愿景 goal 保持 active。
