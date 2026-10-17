# 0.11 第二十八检查点：独立当前 World 与结构化历史的冲突判定

沿用已认可的 core/runtime/Agent/Worker Memory 与 Context 边界；只增加两个既有模块内普通测试文件，不新增 crate、依赖、Kinetra 依赖边、协议版本、身体或供应商。

## 原来源与当前观察

MemorySource 增加默认返回 None 的只读结构化 World selection 接口。默认和普通 motion Episode 不提供几何，记录正文不会被解析成物理事实。World Episode 适配器从完整原 World/物理回放的原 intent 提取 selection，原实体、几何、场景、置信度、版本、来源、观察与有效期完整保留；只有原 source/record 事实关联核验通过才返回。当前普通 IO 捕获只在完整仓库与登记来源复查仍为 Verified 时转交该数据；删除/损坏后的缓存不会继续提供几何。事实投影正文、原 Memory/World 字节与版本保持不变。

Context 组装器在原来源、最新仓库/revision、身体/技能条件、保留期限都通过后，比较已选中的当前 World 与独立原结构化事实。只有当前 World 的时效、置信度、坐标系与场景全部有效，实体身份和几何坐标系相同，且观察不早于本任务原 Memory 查询完成时刻时，几何或类别变化才标记 Contradicted。相同历史时钟内的倒退观察不能取代原事实；不同历史 epoch 不比较时间数值或翻译时钟，只使用新任务内可核验的查询→观察顺序。没有结构化事实、未观测到该实体、容量遗漏、过期/未来/低置信度/未知变换/场景不匹配的观察不会冒充确定矛盾，当前 packet 仍保留相应观察评估和遗漏。原显式 trusted conflicts 路径保留。

Contradicted 表示历史几何对本次决策不适用，Memory health 为 Degraded；原历史 record、查询摘要、计费、完成时间和物理成败不会被改写。当前观察供新的决策使用，模型仍需新状态和完整可信执行链。该标记不是 Memory 仓库新 revision，也不是写入、纠错授权或新的物理动作。

## 坐标与实际行为证据

同一持久实际 Sim 身体/来源服务独立任务 B：任务 A 的真实动作和完整原 World/物理字节被独立回放，B 以不同身份、独立原查询/Context 预约读取原历史。操作者选定的环境变化发布新的 World 观察后，B 的 Context 自动标记原实体几何 Contradicted，并保存原 Memory/body/time/reference。当前 Robot/World 来自同一实际 Sim 身体，使用相同原坐标系，没有创建第二个 device 写者或恢复 A 的 owner/许可；B 的 motions=0、visited 为空。完整原 Context 冷重开一致。该实际 Sim/Agent 组合不是两个 Worker 进程或真实模型行动证据。

独立实际 A/B Worker 使用各自的不同地图 frame。它们不能直接比较坐标，不构造无来源的恒等变换。本检查点实际验证：B 的场景变化不会把 A 的不同 frame 位置冒充确定矛盾；B 的失败先记录真实运动/停止与未完成目标，再以新 state 读取的新 selection 恢复动作成功。原 query/body/source 保持不变。公共 Worker 离线回放确认原 physical_children=2、task_goal_verified=false、new_execution 不可用。这条链的命令由测试 fixture 控制，不是模型依据 Contradicted 作出恢复决策。

三项受控域行为测试覆盖几何变化、同几何、过期、未来、低置信度、外部 frame、旧 scene、未知当前 clock、查询前观察、相同 epoch 倒退及不同历史 epoch 的新任务排序。既有实际冷来源测试新增完整原 selection 比对，伪造正文不提供几何，普通 Episode 明确 None，当前来源删除后旧缓存不给出几何。

## 完整响应容量

实际恢复后的多个回执使完整 Context 超出既有本地 7,500-byte 原归档响应上限。原先该情况以 Scope 错误关闭会话，本检查点改为完整记录明确 Capacity 拒绝：保留原 TaskDeclaration、原因果 ID、已消耗 ordinal、原完成时间/测得 wall wait；不截断 packet、不返回健康空数据、不重置额度。不含 Memory 的直接 Context 与含 Memory 的 pending Context 交付路径均应用该检查。一般损坏编码仍保留错误，不冒充容量。

实际两回执测试确认原第九次查询的 Capacity、独立冷重开的相同拒绝、会话仍可读进度/停止并正常关闭；原两动作回放仍一致。查询交付继续使用原 task/wall deadline，容量拒绝不表示实际 stdout 已交付；原交付记录单独核验。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,177 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,136 个输入，其中 737 个编译/架构输入；相对第二十七检查点 17 个编译输入变化，包括 2 个既有模块内普通测试文件。Cargo.lock、依赖图和协议版本不变。独立验证完整固定源码、七阶段日志摘要、全部既有/新增实际进程与实际 Sim 标记及三项域边界行为；最终文档更新后再次核对编译源码。

证据见[固定源码资格](../tmp/context-world-conflict-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/context-world-conflict-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/context-world-conflict-qualification-2026-10-08/checkpoint-summary.json)与[全仓测试日志](../tmp/context-world-conflict-qualification-2026-10-08/test.log)。全部 provider=none，没有新增真实 DeepSeek/OpenAI、Linux、实机或相机验收。

## 尚未完成

本检查点推进 B5 的新观察/旧位置冲突标记，没有宣称自动持久新 revision 或当前知识仓库纠错已完成。跨不同地图的真实标定/变换来源、三类完整 Memory 来源/保留/回收、生产有界非控制持久发布/交付、真实供应商跨任务经验使用/纠错及窗口/token 预算、实机与相机仍需独立实现和验收。完整愿景 goal 保持 active。
