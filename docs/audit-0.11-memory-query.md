# 0.11 原任务绑定的 Agent 只读 Memory 查询

日期：2026-10-08。承接已认可的 [0.11 方案](proposal-0.11-context-memory.md)、[原 Episode 来源核验](audit-0.11-memory-source.md)与[有界非控制文件服务](audit-0.11-memory-io.md)。本检查点实现可信入口使用的只读查询准入与完成接口；尚未完成公开查询 wire/tool、ContextPacket、真实跨任务模型使用或完整阶段 B。

## 原任务的累计查询预算

runtime 的既有 TaskPlanCoordinator 保留 Memory 子额度，每个存活原 owner 最多 48 次。每次成功准入同时使用原 TaskWorkKind::StateQuery 额度，因此原任务较小的总查询上限仍优先约束；普通状态查询与记忆查询共享原累计总量。读取不可用、下游错误、丢弃请求、超时都不退还已准入次数。重建 Agent 查询适配器或更换 snapshot 不重置计数。没有新 WorkKind、crate、依赖或依赖边。

原 StateQuery 预留继续记录在既有 TaskJournal。Memory 子计数和查询回执目前只属于存活 owner：原查询身份、Memory ordinal、完成/来源引用还没有新的版本化归档 DTO；不是重启后恢复任务、跨进程恰好一次或已持久化 Memory 查询历史。新建原任务协调器仍要求可信入口分配唯一任务并遵守既有禁止冷恢复的契约。

非 Clone/Copy 的 TaskMemoryReadReservation 携带完整原 TaskIdentity、原总查询预留、Memory ordinal、原 requested_at、至多 100 ms 的排他任务时钟期限，以及本机 Instant 期限。二者均取原任务剩余时间和 100 ms 的较小值，等待和传递不刷新。原 owner 和预留共享私有 Arc 身份，以指针等同性识别协调器替换；预留保留该身份，防止释放/复用身份造成混淆。相同 task/session 和相同 ordinal 的新协调器仍不能接受旧预留，没有全局状态或文件/熵调用。

## 只读入口和结果

AgentMemoryQueries 绑定操作者 scope 与完整原 TaskDeclaration，模型不能指定 principal/robot、文件路径或修改总额度。begin 先检查完整声明相等与有限关键词契约，再向原 owner 准入；模型不接收 owner 或预留。finish 消耗一次准入，并检查 owner 身份、原任务是否仍开放、原时钟/epoch/期限与本机等待期限。可信 body/skill 适用条件在等待期间改变也拒绝。

AgentMemorySnapshot 仅封装已验证 snapshot 的私有索引，不提供插入、纠正、删除或可变访问。可信加载组合入口交付已捕获的有限来源投影；MemorySource 实现必须是有界、无 IO 的视图，不能把文件读取塞进查询回调。Agent 不依赖 platform，不打开文件或调用模型。当前接口可供既有 runtime 依赖的可信 Worker 入口使用，没有通过 Agent 重新导出协调器以规避 supervisor→runtime 的限制；supervisor 接入仍需后续版本化只读 IPC。

结果有明确 Available、Degraded 或 TypedUnavailable，携带完整原 task/scope、Memory ordinal、原累计查询 ordinal、请求/完成时间及已加载 generation。Unavailable 不伪造空仓库或 generation；来源缺失、损坏、未检查或保留时钟不确定时给 Degraded 并保留原筛选计数。合法关键词零命中可为 Available；来源健康与当前适用性仍是不同判断。

扫描最多 256 条，返回最多 8 个 owned 历史 MemoryRecord，保留 omitted_count 和筛选原因。命中的原 source、创建时间和 revision 不被当前请求时间改写。generation 是所加载 snapshot 的版本，不宣称最新持久版本；所有命中仍是历史事实，不是当前观察、执行许可或物理成功。来源扫描和结果复制后再次检查期限，拒绝扫描过程中晚到的结果。Stop 仍使用原独立路径，不需要 Memory 查询额度。

## 行为证据

10 项公开 Agent 行为测试覆盖：

- 使用此前实际保存的原 Episode 字节，经独立委托的原任务/身体/技能/验收配置投影为任务 A 经验；独立任务 B 查询得到原历史引用和时间，已有一次普通查询时 Memory 首次查询的累计 ordinal 为 2。
- 48 次实际不可用查询在每次重建 facade 后仍累计计费，第 49 次拒绝；原 Stop 不消耗查询额度。原总查询上限为 1 时，丢弃首个准入也不能获得第 2 次。
- 缺失、损坏、未检查来源和缺失保留锚点给明确 Degraded；历史不进入命中。
- 超长/含控制字符关键词、修改完整原声明、不同机器人 snapshot 拒绝；拒绝作用域时不调用来源检查。
- 相同原 task/session/额度/ordinal 的替换 owner 拒绝旧准入，原 owner Stop 后拒绝晚到结果，均发生在来源扫描之前。
- 实际本机等待超出 100 ms，即使仿真时钟暂停也拒绝；等待期间 body/skill 变化拒绝。故意违反可信回调要求、延迟来源检查的测试验证最后一道期限检查，不能据此声称允许阻塞查询或实时保证。
- 跨 epoch、原任务排他到期和只剩 10 ms 的原期限拒绝，次数不退还。

测试使用保存原 Episode 和可信只读接口，没有供应商调用、执行新模型动作或持久化新任务 B Context；第一项不是 B9 的真实跨任务学习验收。

## 工程资格

macOS 固定源码完成七阶段资格：Worker/supervisor 构建、公共回放入口构建、固定协议生成检查、格式检查、全仓全目标 check、严格 Clippy 与全仓全目标 test，均退出 0。**2,003 项测试 / 50 组，0 失败、0 忽略**。实际配置 ONNX Runtime 与公共回放入口；没有以缺少原生库或忽略测试代替验收。13-crate 架构元数据检查通过。

独立核对当前与固定副本的完整编译输入集合均为 674 项，逐文件摘要完全一致；七阶段日志摘要一致，固定源码 1,051 项清单文件在整个资格期间未变。此前 1,993 项 IO 检查点的完整 1,047 项固定源码另行保留并逐摘要核对，本轮只改变 10 个编译输入文件，不改变 Cargo/依赖声明。见[资格记录](../tmp/memory-query-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/memory-query-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/memory-query-qualification-2026-10-08/test.log)与[检查点摘要](../tmp/memory-query-qualification-2026-10-08/checkpoint-summary.json)。实际存储故障/停止组合在本轮完整测试中再次通过，两个日志标记均已精确核对。

局部最初编译拒绝测试用枚举/ID 类型及不足的运动预算，随后修正夹具；静态检查修正文档标记、一次性准入消费、借用视图属性与测试条件帮助函数。最终资格使用修正后固定源码，局部失败不计为通过。这是 macOS portable workspace 资格，不增加 Linux、最低 Rust 版本、excluded native workspaces、真实供应商或实机执行资格。

职责保持在既有 task/coordinator 模块内的普通实现文件；Agent 查询文件负责只读适配，runtime 文件负责原 owner 预算与生命周期，两者不承载存储、认证、控制或后端。

## 下一步

增加版本化只读查询与引用记录，再组装有界 ContextPacket，并接入实际非控制 IO 与 Worker/模型入口。随后完成原观察冲突和新 revision、独立任务 A→B 的真实模型使用，以及供应商必要续接和累计预算验收。当前接口不是完整公开模型工具或完整 0.11，整体愿景仍未完成。
