# 0.11 第二十五检查点：原 Memory 查询记录进入 Context 的 Agent 适配

沿用已认可的 Agent Context/Memory 边界，在现有模块内增加普通私有实现文件，公开两个窄类型；不新增 crate、供应商、依赖包、协议版本或 Kinetra 依赖边。

## 原查询与当前视图分开

`AgentContextMemoryRecord::from_archive` 严格解码完整 canonical MemoryQueryArchive，拒绝额外字节和损坏记录，核对完整原 TaskDeclaration、principal 和独立选择的 MemoryScope。查询词、conditions、retention 时间、完成时间、计费序号、generation、hits、omitted 与 exclusions 均来自原查询；ContextRecordReference 采用完整原字节摘要、原查询 cause 和原 archive version。不会重新填写、续期或用当前时间覆盖原字段。

原拒绝返回具名 Rejected 错误并保留完整原拒绝对象，不变成健康空历史。原 Storage/Source/Capacity 不可用记录保留相应原因、原时间、原引用和原计费。正常记录遇到当前仓库缺失同样显式 Storage 不可用。

`input` 要求调用方另外提供当前 MemoryIndex 和有限、无 IO 的 MemorySource 视图；外国当前仓库拒绝，不从旧结果恢复当前仓库。原 Context 预约与组装器继续核对 live owner 累计预算、scope/task、当前 generation/record、条件、保留时钟和完整来源。该适配器不运行查询、不加载文件、不操作设备，也不授予或恢复预算。完整原字节一致性不是来源认证或实际交付证据。

## 行为证据

既有实际保存 Episode A → 原 Agent 查询 B → Context B 测试改用新公开接口，去除手填 MemoryQuery、摘要引用、计费与 ReadView；整个 Context 和查询归档写入、同步并独立冷重开，保持原源事实、原查询时间/摘要和共享计费。上下文中历史使用保持 Historical，B 无动作和回执；这是受控 B Context 组装，不是新增 Worker Context 路由或真实模型使用。

新增四项行为测试覆盖：完整任务 limits 改变、外国机器人/当前仓库、归档尾随字节；当前墓碑删除、来源 Missing/Corrupt/Unchecked、body/skill 条件变化、过期和保留时钟回退排除；原三种不可用及当前仓库缺失保留原原因/时间/引用/计费；超时原查询保留逐字段相同拒绝。原来源适配为实际保存的 Episode projection；当前变化为独立受控视图，provider=none。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、原回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0；2,162 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。首次资格因测试 helper 可省略 lifetime 被严格 clippy 拒绝，原日志保留；修复后重新固定完整源码并重新执行全部七阶段，没有复用失败批次的通过结果。

固定源码 1,125 个输入，其中 729 个编译/架构输入。相对第二十四检查点四个编译输入变化，包括一个现有 Agent 模块内普通 helper 文件；Cargo.lock、依赖和协议版本不变。独立验证核对完整固定源码、七阶段日志摘要、全部既有实际查询/停止/联合回放标记和本检查点原记录接入标记。最终文档更新后再次核对当前编译源码摘要。

证据见[固定源码资格](../tmp/context-memory-record-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/context-memory-record-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/context-memory-record-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/context-memory-record-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

实际 Worker 的通用 Context 捕获仍使用 NotRequested；下一步需在原查询预算/双期限下接入独立当前仓库与完整来源捕获，并核对 Context 中当前机器人/World/capability 与历史冲突。此检查点完成原记录适配和独立当前视图的组装行为，不能升级为实际 Worker 的完整联合捕获。生产非阻塞持久发布、其他来源类别、纠错/保留/回收、真实 DeepSeek 跨任务使用及供应商窗口/压缩、实机和相机继续实施，完整愿景 goal 保持 active。
