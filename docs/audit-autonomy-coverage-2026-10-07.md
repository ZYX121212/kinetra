# 自主具身智能验收对照 — 2026-10-07

范围：对照愿景第 28 节及阶段 A–D；不替代第 1–27 节的全产品交付要求，也不是完成声明。保留原愿景基线，不以已经通过的子集重新定义目标。

本次直接读取愿景、0.9/0.11 方案、真实模型审计及保存后验证，并重新计算 DeepSeek 证据清单内全部 317 个文件的 SHA-256：缺失或不一致为 0。保存后验证文件 SHA-256 仍为 `7a94e3f9bddb1e7cce3aa9317934fc746c8e24bb48124af1338f82ee133812fe`。本次仅重新检查保存字节；没有重新发起 API、重跑回放、检查旧进程或运行 Rust 测试。

## 要求与证据缺口

| 愿景要求 | 可定位证据及其实际范围 | 当前结论 / 完成所需证据 |
| --- | --- | --- |
| 28.1–28.2 理解目标、规划、动作、检查、恢复；可信链 | [DeepSeek 正常/恢复审计](audit-0.8-deepseek-live-simulation.md)及[保存后验证](../tmp/deepseek-live-2026-10-07-1791378376584079000/saved-source-verification.json)：正常 6 次模型调用/3 个动作，恢复 8 次/4 个动作，原目标验证与停稳分别记录 | 有限移动底座仿真已取得证据；不能外推桌面整理、抓取、任意身体或真实机器人 |
| 28.3 供应商请求与工具桥接 | 同一审计记录 Runifold→DeepSeek 的真实请求、原工具结果和模型/Worker 历史关联 | DeepSeek 真实调用有证据；OpenAI/GPT API 尚无新增实际验收。用户允许 DeepSeek 不应改写为 GPT 已验收 |
| 28.3 越权、过期、重放、超时、取消与失联 | [实际 Worker 规划回放](audit-0.8-actual-worker-planning-replay.md)及既有受控故障资格 | 受控故障与真实正常/恢复证据需分开报告；不能把测试总数当作全部真实网络故障证据 |
| 28.4 通用上下文、有效性、坐标来源及容量 | 原任务保存目标/观察/反馈并有关联回放；[0.11 方案](proposal-0.11-context-memory.md)定义新增通用契约 | [有界上下文契约与原任务组装](audit-0.11-context-foundation.md)已取得本检查点工程资格，覆盖原计划、观察状态、回执窗口和历史复查；[独立版本完整上下文归档/实际字节上限/历史重开](audit-0.11-context-archive.md)已分项验收；[原任务 Context 预约/完成复核与 Agent 只读接口](audit-0.11-context-read.md)已分项验收；[Context 封闭查询协议/因果帧/独立记录](audit-0.11-context-query-wire.md)已分项验收；[Worker 实际仿真 Context 捕获/原任务预算/失败关闭](audit-0.11-worker-context-capture.md)已分项验收；[最近 Context 回执的实际 World 来源/当前完整字节复查](audit-0.11-context-receipt-sources.md)已分项验收；[实际开发会话的原已交付 Memory 查询与当前仓库/来源重读及 Robot/World/capability 联合捕获](audit-0.11-worker-context-memory.md)已取得本地资格；[模型 Context 工具与 Context/Memory/状态/动作联合回放](audit-0.11-model-context-joint-replay.md)已取得本地资格；生产查询路由、有界 IO、token 预算与最新仓库路由复查仍未验收 |
| 28.4 不持续堆入全部历史、供应商续接 | 现有完整任务历史受原轮数/字节/额度限制；恢复累计保守额度 97,796/100,000 | 必要 reasoning/call/result 链兼容的窗口或 checkpoint/压缩未完成；已撤回的四轮截断不能恢复为已实现结论 |
| 28.5 三类 Memory | 原 Task journal/Episode 是事实来源；[0.11 首批契约与索引](audit-0.11-memory-foundation.md)覆盖三类别、作用域、容量和内存查询 | 已有基础行为验收；原来源投影与平台持久发布已有分项资格；任务内有界服务已分项验收，[原任务绑定的 Agent 只读查询](audit-0.11-memory-query.md)已取得本检查点工程资格；[版本化只读查询、因果帧和独立历史记录](audit-0.11-memory-query-wire.md)已取得本检查点工程资格；[有界上下文组装与历史复查](audit-0.11-context-foundation.md)已分项验收；[原任务 Context 预约/双期限完成复核与 Agent facade](audit-0.11-context-read.md)已分项验收；[Context 查询 wire、因果帧与独立记录](audit-0.11-context-query-wire.md)已分项验收；[Worker 实际仿真 Context 捕获与失败关闭](audit-0.11-worker-context-capture.md)已分项验收；[最近 Context 回执的原 World/物理回放关联及失效排除](audit-0.11-context-receipt-sources.md)已分项验收；[World 专用经验提取与实际 Sim 跨任务历史索引读取](audit-0.11-world-memory-projection.md)已分项验收；[World 完整来源的普通线程重读/失效复查](audit-0.11-world-memory-io.md)已分项验收；[原查询双期限与普通 IO 子步骤/实际 Agent 组合](audit-0.11-memory-query-io-deadline.md)已分项验收；[实际会话关闭后的显式自动 World 经验导出](audit-0.11-world-memory-auto-export.md)已分项验收；[独立实际任务的显式共享经验追加/版本与墓碑保留](audit-0.11-world-memory-shared-publication.md)已分项验收；[独立 World/原任务/绑定来源保存及目录删除后冷回放](audit-0.11-world-memory-source-registration.md)已分项验收；[登记来源独立当前读取、原绑定核对与发布前重放](audit-0.11-world-memory-registered-lookup.md)已分项验收；[有界普通来源核验线程、原查询期限与冷发布接入](audit-0.11-world-memory-lookup-worker.md)已分项验收；[实际开发会话跨任务 World Memory 查询、当前仓库与来源联合复查、原停止路径](audit-0.11-world-memory-live-query.md)已分项验收；[模型只读 Memory 工具、完整历史投影和实际 supervisor→Worker 路由](audit-0.11-model-memory-tool.md)已取得本地工程资格，provider=none；[原模型/Memory 查询/Worker 交付、新状态及物理历史联合回放](audit-0.11-model-memory-joint-replay.md)已取得本地资格，规范模型 fixture 不升级为真实供应商；[原查询完整归档接入 Agent Context 与独立当前视图复查](audit-0.11-context-memory-record.md)已取得本地资格；[实际 Worker 原已交付查询与当前仓库/完整来源、Robot/World/capability 联合 Context](audit-0.11-worker-context-memory.md)已取得本地资格，实际停止与原期限/容量通过；通用 Context Memory/完整来源的联合复查、有界非控制发布、生产模型查询路由、有界 IO、Context token 预算/最新仓库路由与跨任务模型使用的完整链尚未验收；Episode 保存不能替代 Memory |
| 28.5 隔离、纠错、删除、保留和非控制 IO | 0.11 已获认可；首批受控行为测试覆盖作用域矩阵、内存纠错/移除和保留状态 | [归档与文件冷重开](audit-0.11-memory-archive.md)基础行为已验收；[平台单写者与原子发布](audit-0.11-memory-publication.md)API 已验收；[原来源适配与独立结果核验](audit-0.11-memory-source.md)已完成本检查点工程资格；[有界非控制文件服务及实际仿真停止组合](audit-0.11-memory-io.md)已取得本检查点工程资格；Agent 只读查询已取得本检查点工程资格；版本化查询 wire 与独立历史记录已取得本检查点工程资格；有界 Context 基础及完整历史归档/实际字节上限已分项验收；查询服务路由/模型工具、Context token 预算/最新来源路由、当前真实观察纠错、查询副本删除/保留与完整 IO 降级仍需实际证据 |
| 28.6 有界协调与实际结果判定 | 正常/恢复原 Worker 记录、模型历史和任务归档独立重开；失败未被结算为已访问 | 有限 VisitAndReturn 场景有证据；更多任务的状态、帮助/失败策略须逐任务验证，不承诺通用自主完成 |
| 28.7 真实机器人、校准、独占 owner、反馈、硬件保护 | 现有硬件软件审计仅提供各自软件/模拟串口资格 | 实机平台、安装条件、校准、真实动作/停止/断线/进程退出/设备错误和独立保护的现场原记录缺失；不得由仿真推导 |
| 28.8 因果记录、原事实与推断区分、离线不执行 | DeepSeek 原模型/Worker/物理记录、独立 roots/close 及公共离线回放 | 本次字节核对支持保存证据未变化；回放诚实标记 real_provider/authority 未评估、new_execution 不可用。[原 Context/Memory/Worker/状态/动作联合关联](audit-0.11-model-context-joint-replay.md)已取得本地资格，真实供应商跨任务引用仍待验收 |
| 28.8 自动训练、策略升级与回滚 | 原有模型部署机制不等于自动训练完成 | 训练/自动升级属于后续独立范围；需要候选验证、部署、回滚、授权与实际效果证据 |
| 阶段 A 真实模型多步仿真与反馈重规划 | DeepSeek 正常/恢复已有实际证据；受控故障资格独立保存 | 已取得真实 DeepSeek 子范围证据；严格 GPT 指定和全部验收矩阵不能笼统报完成 |
| 阶段 B 三类 Memory、跨任务、新观察纠错 | 0.11 已认可并实施契约/内存索引和归档冷重开基础；B1–B10 仍为逐项门槛 | 需完成持久来源链及真实独立任务 A→B 使用经验和纠错的原调用/物理结果，不能用受控适配器替代 |
| 阶段 C 真实机器人+真实模型 | 无本次现场联合验收 | 未完成；正常/恢复/取消/云超时/失联/实机停稳逐项记录任务、物理、归档、进程四类事实 |
| 阶段 D 相机、标定、遮挡、复杂任务、长期与迁移 | 有限视觉仿真与 ONNX 软件资格不等于真实相机 | 未完成；需要实际相机来源/标定与不确定性，并对每次能力扩展独立验收 |
| 28.12 参考检索、创作、隔离试演与反馈修改 | [0.9 参考学习审计](audit-0.9-reference-learning-simulation.md)及后续[学习来源独立重开](audit-0.9-learning-source-reopen.md)：第三版任务的六份原 Episode 回放通过，两个损坏副本拒绝 | 有限文本参考/平面仿真历史证据及独立源核对，不升级为当前源码完整资格；跨任务经验、视频、多关节与泛化仍须独立证明 |

## 下一步与授权边界

项目所有者针对 0.11 回复“确认修改”，完整三类 Memory/通用上下文职责与版本协议已获认可并开始实施；已认可的 0.9 有限经验职责不重复申请。继续依 B1–B10 完成实现、行为测试、完整 Rust 四项检查及实际跨任务验收，保留原额度与可信执行链。架构认可和首批内存测试均不代表阶段 B 已完成。

第 28 节明确要求按 A–D 推进，未指定真实机器人时不假定型号。现阶段不能以仿真、证据归档、测试数量或架构方案替代实机与相机验收；整个愿景保持未完成。不按等权文档条数计算百分比，也不将正常/恢复或历史测试数相加作为完成率。

## 0.11 模型历史读取本地桥接检查点（2026-10-08）

`read_memory` 已进入有限原模型工具 allowlist 和记录重开验证；显式操作者仓库/robot 与独立原 TaskOriginArchive 绑定，历史结果不会提供执行权限或当前观察，行动前仍需新 read_state。实际两个 Worker 任务的来源读取、完整 snapshot、Unicode 原词、零 reader 动作、原查询冷重开及实际 Stop/退出通过。模型 fixture 验证原工具/反馈/续接和 closed history；provider=none，不作为 B9/B10 真实模型验收。固定源码 macOS 七阶段及 13 crate 架构通过：2,156 项测试 / 56 组，0 失败、0 忽略，725 编译输入一致。详见[第二十三检查点](audit-0.11-model-memory-tool.md)。原模型—Memory 查询—Worker 命令/物理联合关联及通用 Context Memory 组装继续实施，完整愿景 goal 保持 active。

## 0.11 原模型与 Memory/物理历史联合回放（2026-10-08）

新增严格纯关联 API 与显式 `--memory-robot` 离线入口：完整原声明/机器人作用域、原模型消息和预算、独立查询归档、Worker 精确输入及实际 LocalWriteCompleted、后续独占消费的新 state 和原动作逐项关联。实际双任务 Worker、原模型记录门、公共 supervisor/Worker 独立物理回放通过；错序/遗漏/重复/外国 scope、八类重新封装 Worker stage 和仍能通过模型消息续接的投影替换均拒绝。原目标未完成状态保留，不产生新执行。模型响应为受控规范 fixture，provider=none。固定源码 macOS 七阶段与 13 crate 架构检查通过：2,158 测试 / 56 组，0 失败/忽略，728 编译输入一致；仅既有 Tokio dev process/io features，生产图和 Cargo.lock 未变。详见[第二十四检查点](audit-0.11-model-memory-joint-replay.md)。通用 Context Memory、生产持久交付与 B9/B10 真实供应商验收仍继续；完整愿景未完成。

## 0.11 模型 Context 与 Context/Memory/动作联合回放（2026-10-08）

显式 `read_context` 返回完整原上下文及可读 World/Memory 状态，未发布场景明确缺少目标观察，未请求 Memory 保留 NotRequested；读取后必须取得新状态再动作。实际 supervisor/Worker 桥接及双任务规范模型 fixture 完成有/无 Memory 两条原 Context→新状态→原动作链，公共离线回放保留原未完成目标和无新执行；重新封装仍通过普通反馈核对的嵌套 Memory 摘要替换被独立联合关联拒绝。provider=none，不作为 B9/B10 真实供应商验收。固定源码 macOS 七阶段及 13 crate 架构通过：2,172 测试 / 56 组，0 失败/忽略，735 编译输入一致。详见[第二十七检查点](audit-0.11-model-context-joint-replay.md)。实际模型跨任务经验使用/当前纠错、生产有界持久化、窗口/token、实机和相机继续实施；完整愿景未完成。

## 0.11 当前 World 与历史几何冲突判定（2026-10-08）

独立完整原 World/物理回放提供原结构化 selection，当前完整仓库/来源仍有效后，Context 自动比较同实体、同 frame 的有效当前观察；新任务查询→观察顺序保持原时钟，不能翻译历史 epoch。实际同一持久 Sim 身体服务不同任务 B 的 Context 将变化标记为 Contradicted，原 record/query/source/time 不变，B 无动作；实际独立双 Worker 的不同地图位置不被直接比较，恢复使用新 selection，原两动作公共回放仍保留未完成目标。完整响应超本地容量时记录原第九次查询 Capacity，会话可继续进度/停止，未截断 packet。provider=none，不是 B9/B10 模型决策验收，也不是新持久 revision、实机或标定来源证据。macOS 固定源码七阶段及 13 crate 架构通过：2,177 测试 / 56 组，0 失败/忽略，737 编译输入一致。详见[第二十八检查点](audit-0.11-context-world-conflict.md)；后续真实模型纠错、完整 Memory 与生产持久化继续实施，完整愿景未完成。

## 0.11 原 World 新来源的可信持久纠错（2026-10-08）

实际仿真 A 在场景变化后失败/停稳，重新观察后动作核验成功，原任务仍未完成；独立 B 已交付原失败查询。显式独立管理进程完整回放旧/新来源后，在唯一仓库写者与 expected_revision/generation 下原子发布 revision 2，保留原 MemoryId/创建时间/retention，使用新执行规范事实而不改写旧失败物理记录。B 的下一 Context 将原 revision 明确排除，新的查询重新核验来源后读到新经验。过期 revision、重复源、不同 robot scope、缺失旧源、损坏新源与伪造/同几何候选均拒绝。可记录的 timestamp/causal 提交回执不表示新增持久 mutation journal 或生产异步 IO。provider=none，尚非 B9/B10 真实模型和跨地图标定、实机或相机验收。固定源码 macOS 七阶段及 13 crate 架构通过：2,180 测试 / 56 组，0 失败/忽略，739 编译输入一致。详见[第二十九检查点](audit-0.11-world-memory-correction.md)；完整 Memory、真实模型检索/新观察决策与原预算连续性继续实施，完整愿景未完成。

## 0.11 供应商报告单次输入上限（2026-10-08）

原规范 model response 接受前落实 8,000-token 输入报告含边界上限，与 2,000 输出及原累计预算分开；超限/溢出拒绝建议，原 admission 保留量不变、tool_calls 不增加、失败续接不重启。实际文件 gate 保存完整原超限响应与 capacity 拒绝，close 后完整独立重开；接受前缀回放执行相同限制。锁定 SDK 原生 Responses encoder/event decoder/accumulator 验证受控原用量边界。这是 provider=none 的报告校验，未实现请求前精确估算、usage 缺失识别或供应商兼容窗口压缩，未替代 B9/B10 真实模型验收。macOS 固定源码七阶段及 13 crate 架构通过：2,184 测试 / 56 组，0 失败/忽略，739 编译输入一致。详见[第三十检查点](audit-0.11-model-input-budget.md)。完整愿景仍未完成，继续推进候选输入估算、原 checkpoint/预算连续和真实模型跨任务经验使用。

## 0.11 完整模型请求的原输入估算（2026-10-08）

在真实调用前对完整规范 ModelRequest 执行有版本候选估算：ASCII bytes 向上除四、非 ASCII UTF-8 bytes 向上除三，保持 8k estimated input 上限，超界无新 provider 调用/attempt/reservation。完整 byte+2k 原累计预算不缩小，供应商报告独立受限。新 root/request 保存原 method/version/limits/完整 bytes/estimate；接受前缀、续接及完整 closed history 重算核对，重封装伪造 estimate 仍拒绝，legacy 缺失明确 Unknown。估算不是精确 tokenizer 或报告用量，不表示供应商压缩完成。provider=none；原真实 DeepSeek 两链用本轮构建只读重放通过、311 原来源摘要一致，没有新增 API 调用。macOS 固定源码七阶段及 13 crate 架构通过：2,188 测试 / 56 组，0 失败/忽略，741 编译输入一致。详见[第三十一检查点](audit-0.11-model-input-estimate.md)。估算校准、usage 可用性、原 checkpoint/供应商窗口压缩及 B9 真实跨任务仍需实施，完整愿景未完成。

## 0.11 显式历史读取策略与真实 A/B 边界（2026-10-08）

增加既有入口 ExportOnly 与 BeforeState 策略：源任务继续自动导出，读取任务按已成功提交原反馈依次只开放 Memory、Context、原新状态/Skill。拒绝不推进，原可选行为、预算、取消与设备边界保留。实际 DeepSeek 新 scope Task A 三动作完整目标通过；Task B 首次冷查询过期，实际模型改变关键词后空快照，随后 Context/新状态/一动作通过，再在原 Capacity 拒绝后停止、goal=false。首次并行提案失败单独保留零动作。独立模型/动作/Worker 回放通过，但 B 的完整 Memory/Context/已消费状态联合回放仍拒绝，因此 B9 未完成。七阶段与 13 crate 架构通过：2,191 测试 / 56 组，0 失败/忽略；742 编译输入在文档更新后再次核对。详见[第三十二检查点](audit-0.11-model-history-policy.md)。完整愿景仍 active，继续原查询匹配约束、checkpoint/窗口/预算与失败尾证据；不重置预算或丢弃原历史。

## 0.11 token 预约单位与真实原文查询（2026-10-08）

新 model scope 不再将完整规范 request 的 JSON 字节当 token；保留完整 byte/估算 gate 后，按每次 declared reported input 8k+output 2k 上限预约 10k。原累计 100k 不变、无退款或上下文裁剪，第十一次在供应商前拒绝。root/request 显式 reservation profile，完整/前缀/continuation 依原版本重算，重封装伪造计数仍拒绝；旧 root 继续 byte+output 原规则，原实际链计数不重定价。实际 DeepSeek A 完整三个动作；B 原文冷重试选中一经验并读完整 Context/新状态，下一提案 reported input 8,958 超过 8k，原拒绝记录、零动作停止、goal=false。B9 尚未完成，仍需 Context/供应商兼容窗口和完整失败尾原关联。七阶段及 13 crate 架构通过：2,194 测试 / 56 组、0 失败/忽略，744 编译输入文档更新后再核对。详见[第三十三检查点](audit-0.11-model-token-reservation.md)。完整愿景 active。

## 0.11 完整 Context 的有界无损表示（2026-10-08）

默认 complete-typed-v2 将原时间 domain 去重和已知二进制改为有版本数据表示，生产逐字段还原完整 canonical packet，结构化 guide 引用反馈内完整原数据。64KiB byte、32 层深度、128 domain 及原 query/bridge/8k input/2k output/100k reservation 边界不放宽。独立 query/Worker 关联严格重算 v2，legacy 原 Debug 精确核对，不升级旧消息/预算或恢复权限。实际 DeepSeek B 冷原文重试命中一经验，读完整 Context 与新 State 后完成实体4，再次 fresh State 后第二提案 input=8,118 越8k拒绝，原 bytes 保存、goal=false、一 physical child。反馈从前样本10,055 bytes降至6,197，不能把一动作进展当完整学习/目标。严格最终未消费状态的完整 Memory/Context 联合回放仍拒绝；其余 model/原动作/Worker 回放通过。七阶段与13 crate 架构通过：2,197 测试/56组，0失败/忽略；747 编译输入文档更新后再核对。详见[第三十四检查点](audit-0.11-context-compact-projection.md)。继续原完整窗口/失败尾/跨任务真实纠错，愿景 active。


### 2026-10-08：状态窗口离线实验（尚未接入运行时）

见[带原始来源的状态窗口设计与离线原型](design-0.11-source-linked-state-window.md)。从第三十四检查点两条实际 Task 的原始闭合记录重建全部 13 个请求；Task B 超限请求的候选从 23,050 缩至 21,579 bytes，最新状态、完整 Memory/Context、动作提案与回执原生消息保留。24 项受控边界检查通过，两条原闭合模型公开回放 exit=0，原来源与 747 个编译/架构输入集合和 SHA 不变。没有新 API 或动作，实际候选 token 数未知；没有窗口运行时集成或新的完整跨任务成功证据。正式实现仍需版本化 root/request profile、完整来源重算、原预算与 opaque 续接检查，以及源码冻结后的全仓资格和真实闭环验收。


### 2026-10-09：第三十五检查点，真实跨任务 nominal 完整目标

见[完整状态窗口与实际目标证据](audit-0.11-source-linked-state-window.md)。新 v2 Root/request 窗口仅历史引用已消费且有更新同域状态的旧 State；完整原响应/反馈保存，最新 State、Memory/Context/动作回执保持原生。真实 DeepSeek A 三动作完成，B 读取一条原经验、一次 Context、三次新 State，完成两个目标与原 home；最后 input=7,950<=8,000、原 reservation=90k<=100k，9 个原接受反馈/三个仿真动作，完整 Memory/Context/fresh State/Worker 联合来源回放通过。第一版 v1 最后 input=8,184 的原拒绝与失败未覆盖或重新定价。最终固定全仓七阶段、2,202 测试/56组、13crate metadata 通过，编译输入749项。仅本次有限仿真链已完成；真实新观察纠错、故障与 Memory 联合、学习效果/创作、长期容量、完整 Memory 生命周期及实机/相机仍未验收。


## 0.11 有界来源准备与交付过期（2026-10-13）

既有八名额普通来源线程在启动时准备有限历史来源，每次实际查询仍独立重开当前完整归档与来源，不产生新查询或授权。证据保存后跨过原交付检查期限时，保留准备结果并返回原 cause/charge/wall wait 的 Expired；Context 只使用实际交付的 Response。macOS 固定源码七阶段、2,207 项测试 / 56 组、13 crate 架构全部通过；749 编译输入中十个既有文件变化，无新增 crate/依赖边/schema。真实 DeepSeek A 完整目标；B 首次 Memory Available、完整 Context、一次实际故障后新观察及两个目标成功，但 home 提案 reported input=8,098 超过原 8k，发布前拒绝并原 Stop，goal=false。原 100k reservation 不重置，完整恢复/Memory/Context/目标联合验收尚未完成；严格未消费状态回放保持拒绝。详见[第三十六检查点](audit-0.11-memory-source-preparation.md)。完整愿景 active，继续容量、真实纠错、学习、三类 Memory 生命周期及实机/相机验收。


## 0.11 历史来源表与真实 Memory 恢复完成（2026-10-13）

新 v3 窗口把重复历史来源表达为有列名的表和精确 clock-kind/frame 字典，完整原 metadata、最新状态、Memory/Context、动作与成功/失败回执保持原样；旧 v1/v2/legacy 按原版本回放。真实 DeepSeek A 完整目标；B 首次检索原 A 经验、读取完整 Context，实际失败后取得新状态并完成两个目标/home，四个 physical children、三个 verified success、一次 recovery，最终 Completed/stationary=true。最后 input=7,949/8,000，十 admissions 原 reservation=100,000，reported total=60,575；没有扩大预算。完整原 Memory/Context/新状态消费/动作/物理反馈联合冷回放通过。macOS 固定源码七阶段、2,210 项测试 / 56 组、13 crate 架构全部通过；749 编译输入中两个既有文件变化，无新增 crate/依赖边/schema。详见[第三十七检查点](audit-0.11-state-window-table.md)。原第三十六检查点 8,098 拒绝及未完成结果继续保留。完整愿景 active，继续真实持久纠错、三类 Memory 生命周期、学习/创作与实机/相机验收。


## 0.11 真实查询期间持久纠错与撤回（2026-10-13）

同一实际 DeepSeek Task B 的失败和后继新观察/成功来源经原显式管理入口发布 revision 2；新的真实 Task C 原查询已交付 revision 1，完整原字节保留，后续 Context 撤回该旧引用为 WithdrawnOrChanged，模型使用每步新 State 完成两目标/home。八 admissions 原 reservation=80,000、reported total=40,795、最大 input=6,865，三个实际成功动作，完整 Memory/Context/State/物理来源联合冷回放通过。另一个 provider=none 的新 Worker 冷读当前 revision 2，零动作停止且仓库不变。原 B 全来源、原失败及旧查询 SHA 保持。管理提交由操作者控制，并非模型 mutation 或学习收益；约 466.8ms 纠错期间仅暂停非控制模型进程，原 Worker/任务时限/预算继续。无 Rust 改动，749 编译输入/二进制与第三十七检查点七阶段、2,210 测试 / 56 组资格一致。详见[第三十八检查点](audit-0.11-live-memory-correction.md)。完整三类 Memory 生命周期、mutation/crash 恢复、学习/创作、OpenAI/GPT 实际 API、实机/相机仍需继续，完整愿景 active。


## 0.11 显式删除、墓碑与真实引用撤回（2026-10-14）

管理入口按原 scope/expected revision 删除当前 Memory 正文，原子发布 revision+1 墓碑；原物理来源/旧查询不改写，模型不获得 mutation 权限。三项实际进程/Sim 测试覆盖当前正文缺席、旧查询撤回、新查询为空、冷重开、后续实际任务不复活、失效版本/非规范输入/错误作用域/活动写者拒绝，以及缺失来源仍可删除。真实 DeepSeek E 首次读取旧 revision 1 后，显式管理删除将 generation 8→9；Context 撤回旧引用，模型完成三个动作及两目标/home，八 admissions 原 reservation=80,000、reported total=40,618、max input=6,835。其后经验追加至 generation 12，墓碑保持；新 provider=none Worker 两次原收费查询（首次 Expired，第二次健康空）且零动作停止。完整 Memory/Context/新状态/物理联合冷回放通过。固定源码七阶段、2,213 测试 / 56 组、13 crate 架构全部通过；749 编译输入中六个既有文件变化。详见[第三十九检查点](audit-0.11-memory-removal.md)。完整三类生产来源、mutation/crash 恢复、保留/压缩、长期容量、学习/创作、实机/相机和完整愿景仍 active。

## 0.11 记忆交付容量与查询细化（2026-10-14）

第四十检查点保持原 7,500 byte 本地交付上限和原查询收费/双期限。过大准备结果完整留档，实际交付明确 Capacity，Context 不引用未交付结果；独立回放拒绝小结果伪造容量、替换原因果/收费/时间、损坏或双拒绝归档。真实 DeepSeek G 的 11,185 byte 宽查询结果返回 328 byte Capacity，后续按任务给定的精确词获得单条真实经验，再经过完整 Context 和每步新 State 完成两目标/home，三个动作均 verified success。原 9 次 admission、90k/100k reservation、reported 总 tokens=48,777、最大 input=7,875；模型、Memory/Context/规划和物理历史独立回放通过。来源准备的两个实际 Sim 任务各三动作独立回放通过，准备阶段 provider=none；首次脚本启动拒绝保留为 Source(Incomplete)，没有冒充完整来源。

固定源码 1,161 个输入，749 个编译/架构输入；四个既有文件变化，无新增 crate/依赖边/schema。七阶段全部通过，2,215 项测试 / 56 组、0 失败/忽略，13 crate 架构检查通过。原各次实际来源字节不变，回放不发新 API 或动作。详见[第四十检查点](audit-0.11-memory-delivery-capacity.md)。剩余输入余量只有 125 token，有限提示下的查询细化成功不构成任意长任务、三类 Memory 完成或学习收益证据；完整愿景保持 active。



2026-10-14 后续：已完成[第四十一检查点：原任务声明的真实 Memory 来源](audit-0.11-task-memory-source.md)。可信入口显式发布原 TaskOriginArchive 支持的 declaration-only Task 记忆，完整任务身份、原时间、全部目标和预算保持；模型仍只读，当前来源缺失/损坏撤回引用，Task 不替代新 State 或授予权限。真实 DeepSeek H 读取 Task/Context 后以每步新 State 完成两目标/home，三个动作验证成功；8 次原 admission、80k reservation、45,990 reported tokens、最大 input=7,704。完整模型/Memory/Context/规划/物理冷回放通过，八个历史回放与核验脚本通过且原失败保留。固定七阶段、2,221 测试 / 57 组和 13 crate 架构检查通过；753 编译输入，19 个既有文件修改及四个既有模块内新增文件，无 crate/依赖边/schema 变化。完整 Task 计划/进度、Knowledge、生命周期、学习、实机/相机及完整愿景仍未完成。


2026-10-14 后续：[第四十二检查点：Task 历史计划与进度事实投影](audit-0.11-task-memory-progress.md)完成领域部分。纯 runtime 接口先独立回放原完整 Task prefix、计划和 World/物理结果，再提取原目标/计划身份、尝试/原收费、未解决目标及最终返回确认；child success 不等于 GoalAccepted，取消/停稳不等于完成，2 KiB 超限明确拒绝、不删历史。2,224 项测试 / 57 组、固定七阶段及 13 crate 架构检查通过；754 编译输入，三个既有文件变化及一个既有模块内普通新文件，无 crate/依赖边/schema 变化。原真实 DeepSeek H 的模型/Memory/Context/物理历史用当前构建再回放通过，无新 API 或动作。本轮尚未接入进度原字节 producer/当前来源核验/持久版本更新与模型查询；已确认查询按 ID 排序，不能以追加快照代替正确版本语义。完整 Task/Knowledge、生命周期和完整愿景仍未完成。


2026-10-14 后续：[第四十三检查点：Task 进度版本更新与原创建锚点](audit-0.11-task-memory-progress-update.md)完成领域版本更新。新 prefix 必须延续完整原声明/home/configuration、全部旧 transition/物理事实/已用 capability，并有新工作与新 digest；first/current 两个引用保留最初创建时间，准确 revision 更新保留 ID/类别/retention。五项 provider=none 测试验证实际 Sim 事实上的 revision 1→2→3、合并原子发布与仓库冷重开、当前查询及旧 Context 撤回，以及旧 source 必需、相同时间新工作和篡改/越 scope 拒绝。固定七阶段、2,229 测试 / 57 组、13 crate 架构全部通过；755 编译输入，三个既有文件变化及一个普通测试文件新增，无 crate/依赖边/schema 变化。原真实 DeepSeek H 完整记录用当前构建回放通过，无新 API 或动作。进度原字节 producer/reader、当前来源复查和真实模型读后决策仍未接通；查询收费自身不能触发 revision 更新，否则会撤回刚交付引用。完整愿景仍未完成。


2026-10-14 后续：[第四十四检查点：完整 Task 进度来源字节与独立回放](audit-0.11-task-memory-progress-bytes.md)完成完整来源离线格式及 reader。Task prefix/原 origin 与完整 World/physical children 由同一 whole-file digest 绑定，64 MiB/32 children 及原任务限额有界；checksum/结构合法不等于进度，必须完整 canonical Task/World/物理重建。实际 Sim 三动作样本 557,817 bytes、15 原记录/三 children 由实际 Worker 只读入口及独立根/SHA 复核，错误摘要/根/参数拒绝，源字节不变。固定七阶段、2,235 测试 / 58 组、13 crate 架构通过；758 编译输入，六个既有文件变化及三个普通源码/测试文件新增，无 crate/依赖边/live schema 变化。原 DeepSeek H 全记录当前构建回放通过，无新 API 或动作。自动来源生产/私有登记、first/current 全 root/current-availability 查询复查、进度触发发布和真实模型读取仍待接通；完整愿景未完成。


2026-10-15 后续：[第四十五检查点：Task 进度的当前双来源查询核验](audit-0.11-task-memory-progress-query.md)将完整进度来源接入既有普通 Memory source worker。first/current 文件须分别当前存在并通过 whole digest 与完整回放，再比较完整原 root 字节和历史延续；任一文件删除/损坏、扫描后丢失锚点或同 Task 身份但运行根被改写均排除，原 deadline/收费不变。四项实际 Sim 来源查询测试通过，样本由 fixture 手工登记，自动 producer 和真实模型进度查询未验收。第二轮固定七阶段、2,239 测试 / 58 组、13 crate 架构通过；759 编译输入，七个既有文件修改和一个普通测试文件新增，无 crate/依赖边/live schema 变化。完整来源实际 CLI 与旧真实 DeepSeek H 三条全记录回放串行通过，无新 API/动作。首轮既有联合校验 Binding 失败和并行只读回放超时完整留存，原因未证明，未放宽门槛；仅增强测试失败时保留现场。下一步为可信 idle 边界的 meaningful-progress 自动生产/登记/版本发布及预准备，再做真实 Worker/模型读取和原预算目标验收。完整愿景仍未完成。


2026-10-15 后续：[第四十六检查点：可信 Worker 自动生产与发布 Task 进度](audit-0.11-task-memory-progress-publication.md)接通显式 direct Worker 配置下的完整来源自动生产、私有登记、同 ID 连续 revision 更新和原 source worker 的有界异步预准备。收费自身不触发 revision，首次锚点/creation/retention 原样保留，当前仓库只允许 open、绝不因丢失而创建空替代；缺失来源、持久删除、损坏存储均拒绝且物理证据保留。实际三动作自动形成 revision 1→2→3，实际 Memory 工具交付进度；失败/stop 不制造完成。固定最终源码七阶段、2,244 测试 / 58 组、13 crate 架构通过，761 编译输入，11 个既有文件修改和两个普通文件新增，无 crate/依赖边/live schema 变化。918,227-byte 自动来源、20 个原记录/三 children、原查询/Context 拒绝、原使用 [3,0,1,7,0,0,0] 及已有来源和真实 H 全记录串行复核通过；这些只读复核无新 API/执行，仿真动作已按测试事实单独记录。发现完整进度 Context 超过原 7,500-byte local transport 上限，正确返回 Capacity，未扩大/截断/退款；完整 Context 紧凑表示、Supervisor 配置、真实模型读后决策、细化 Memory 故障降级和长期容量仍待完成。首份候选回归日志保留，人工复核补上缺失仓库路径后重新完整资格；最终结论只针对 r2 当前源码。完整愿景仍未完成。


2026-10-15 后续：[第四十七检查点：完整 Task 进度 Context 交付](audit-0.11-task-progress-context-delivery.md)解决初次和更新后两源进度的实际 Context 容量问题。独立 Context archive v2 无损共享重复字段/子树，保留 v1 原字节和原未压缩/编码容量；实例内 canonical 字节缓存不保存当前可用性。可信 publisher 的已验证 immutable facts 经原 source service/八 credits 预准备，查询仍核验当前文件；Context 仅复查原查询准确记录，换版先于无关 source IO 撤回。实际 first/updated Context 为 6,198/7,072 bytes，对应等价 v1 为 8,139/10,232；原 7,500 ceiling/原期限/费用不变，旧 revision 撤回且原查询摘要保留，恢复场景两收据完整交付。固定七阶段、2,248 测试 / 58 组、13 crate 架构通过；762 编译输入，17 既有文件修改和一个普通 codec 文件新增，无 crate/依赖边/第三方依赖/实时 schema 字段变化，明确新增独立归档 v2。11 份实际证据、21 原 Task 记录/三 children、原使用 [3,0,1,8,0,0,0]、既有来源与真实 H 全记录串行复核通过；只读回放无新 API/动作，仿真动作单独记录。Supervisor 配置、真实 provider/模型进度读后决策及其他长期愿景仍未完成，不能以实际 Context 成功替代真实模型或硬件验收。


2026-10-15 后续：[第四十八检查点：Supervisor 进度配置与模型可读 Context 路由](audit-0.11-supervisor-task-progress.md)接通可信 `--record-task-progress-memory`，与旧声明 flag 互斥/唯一且继续要求原仓库/robot/录制 scope。修正模型适配器对 transport v2 body 的错误假设：从完整解码领域数据生成不变 v1 DTO/既有模型 compact 表示，原 Query digest 仍绑定实际 transport bytes，不暴露内部字典。实际 Supervisor 工具路由读取初次/更新后的进度和完整 Context，并以每次原新 State 的完整 scoped Invoke 完成三个仿真动作；provider=none/model_calls=0 明确保留，不伪造模型记录。固定七阶段、2,250 测试 / 58 组、13 crate 架构通过；763 编译输入，三个既有文件修改和一个普通测试文件新增，无 crate/依赖边/协议字段变化。独立复核 103 原文件、十条实际路由事件、两份 v2 Context 完整模型还原、原调用字段/command bytes/Query digest、同 ID revision/retention 与实际物理 source replay；旧真实 H 全记录串行回放通过，原字节/预算不变。真实模型读后决策及完整 model-record 联合验收和其他长期愿景仍未完成。
