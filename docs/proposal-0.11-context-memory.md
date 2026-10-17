# 0.11 有界上下文与三类 Memory 架构方案

状态：项目所有者已认可，实施中；架构认可不表示接口或 Memory 已实现。日期：2026-10-07。

认可依据：项目所有者在本聊天针对本方案回复“确认修改”。按 B1–B10 推进，不重复请求同一架构认可。

## 问题与目标

真实 DeepSeek 已完成访问两个目标并返回起点，以及一次实际失败后的重观察与恢复，证据见 [真实模型验收](audit-0.8-deepseek-live-simulation.md)。现有模型会话、Worker task journal 和 Episode 保存了原始事实，但不具备通用的三类 Memory、跨任务索引、来源失效、纠错/删除及组装上下文的完整接口。恢复任务的保守累计保留量已达 97,796/100,000，不能靠重置预算、删除必要供应商续接或放宽上限继续。

本方案覆盖愿景 28.4、28.5 和阶段 B：任务记忆、长期知识、Episode 经验检索；容量、来源、隔离、纠错/删除、持久重开和不可用降级。复用 0.9 已认可的有限经验存储，不把该认可扩张为已经批准完整 Memory 领域或通用查询协议。本方案补充申请下面的模块职责与版本化接口；不新增 crate、第三方依赖或 Kinetra 依赖边。

## 当前结构和申请结构

当前 core 的 semantic/state/world 是纯契约；runtime semantic/autonomy 负责有限任务编排；Agent 只处理已解码的会话、技能和状态；protocol 负责版本化 DTO；platform 仅 core/protocol 的进程与记录 IO；supervisor 组合适配器，既不直接依赖 runtime，也不拥有设备。

| 既有 crate / 申请位置 | 职责与公开接口影响 | 明确不承载的职责 |
| --- | --- | --- |
| core `semantic/memory.rs`、`semantic/context.rs` 及现有 semantic 导出 | 验证 MemoryId/Revision、RobotId、MemoryScope、来源与有效性、有限 ContextPacket；窄 MemorySource/MemorySnapshot 契约 | 文件、Tokio、供应商、数据库、执行许可 |
| runtime `semantic/autonomy/memory.rs`、`context.rs` 及既有父模块导出 | 固定容量索引、确定性选择、纠错/删除语义、来源核对和上下文组装；内存数据规则 | 磁盘或网络等待、平台和模型后端依赖 |
| protocol 现有 Agent/recording 模块内普通实现文件 | 明确版本的 ContextQuery/ContextResponse、MemoryQuery/MemoryResult 及 MemoryArchive；有限编码和校验 | 检索策略、认证和设备行为 |
| agent 现有 state/state_service/task 模块内实现文件 | 接收由可信入口绑定的会话作用域，适配查询和有限 snapshot，调用 runtime 窄接口 | socket、文件、认证实现、模型/设备后端 |
| platform 现有 process/recording 内普通实现文件 | 有界 MemoryArchive 字节 IO、单写者锁、原子发布和重开；只提供保存/加载事实 | Memory 业务规则、置信度判定、检索排序 |
| supervisor 现有 brain_sim/learning_sim 入口内普通组合文件 | 操作者选择仓库和机器人/用户作用域；在非控制工作线程加载和发布 snapshot，组合 Agent 查询、模型和归档 IO | 新 supervisor→runtime 边、设备、授权或控制规则 |
| openai 既有 Brain 适配器 | 有限只读检索工具、ContextPacket 序列化与预算/来源记录；模型不指定用户或机器人作用域 | 文件后端、数据库、控制接口 |

只在上述既有目录内增加普通文件，调整相应 module/re-export。不移动旧文件，不增加顶层业务目录，不为 Memory、Context 或 RobotId 单独拆 crate。新 RobotId 是稳定的逻辑机器人作用域，与具体 actuator/device handle 分离；由可信入口显式配置，不能由模型建立或修改。每个实际设备会话仍独立核对当前身体/配置。

依赖方向维持现有机器声明；core 只使用 std，runtime 仅 core，platform 仅 core/protocol，Agent 仅 core/protocol/runtime，supervisor 通过 Agent 获取业务结果。使用现有 SHA-256 和协议编码，不加入向量库、SQLite 或外部服务。发现需要新依赖/边时另行提交具体评审。

## 数据和权限契约

三个类别共用版本、作用域、来源引用与有限保留策略，但没有相互替代关系：

| 类别 | 内容 | 隔离/生命周期 | 不允许的升格 |
| --- | --- | --- | --- |
| 任务记忆 | 原目标、计划版本、已尝试动作、回执引用、未解决问题 | 用户+机器人+原 task/session；任务结束后只作历史或按策略清除 | 旧任务许可、去重表或额度不能成为新任务授权 |
| 长期知识 | 用户偏好、场景知识及适用条件 | 用户+机器人；显式允许跨任务，保留到有限期限或撤销 | “通常在那里”不能成为当前物体位置 |
| 经验记忆 | 条件/身体版本、候选或技能版本、执行结果与 Episode 来源 | 用户+机器人；来自任务 A，可供独立任务 B 检索 | 模型总结或缺源成功声明不能成为验证过的经验 |

MemoryScope 使用受校验的 PrincipalId、RobotId 和类别相关 TaskId/SessionId，不使用可任意拼接的路径/裸字符串。读取作用域来自可信会话，模型工具只提供有限检索词/语义条件，不接收任意文件路径或 principal/robot 参数。当前仿真使用明确标注的本地身份绑定；B 验收不自动宣称生产身份认证。

MemoryRecord 包含不可变 ID、原创建时间及 ClockDomain、Revision、来源记录版本/内容 digest、适用条件、可信类别、retention 信息和更正关系。正文最多 2 KiB，标签最多 8 个且每个最多 64 字节；模型生成的解释单独标为未验证总结。来源引用最多 8 个，必须保留原 Episode/Task/Execution 身份和独立文件内容摘要。

经验提取先通过既有原记录重开/因果回放，再生成事实投影。结果分别保留 VerifiedSuccess、VerifiedFailure、Cancelled、UnknownRecording 等语义；失败是可检索经验，不能改为成功；缺源或不完整记录只给 Unknown/Unavailable，不发布已验证经验。来源完整性不等于来源认证，也不证明当前适用性。

Memory、ContextPacket 和模型只保留数据和引用，不含 Device/Actuator、ExecutionPermit、AuthorityGrant 或 owner 写者。模型不能通过记忆工具纠正/删除原物理事实；写入和纠错由可信记录检查或已授权操作入口完成。再次执行始终重新获取当前状态、身体/技能版本、权限和安全判定，走原完整执行链。

## 时间、来源与上下文

采用既有 ClockDomain/Timestamp，记录原 monotonic/simulation/realtime 域，不比较不同 epoch。重开后的旧观察默认为 Historical/UnknownFreshness，不能把当前 now 写成旧 observed_at 或延长 valid_until。跨重启的保留管理使用显式可信 realtime 保留锚点；时钟回拨、不可信或缺失时不给 Fresh，返回 ClockUncertain 并限制使用，不通过相对进程时间延长保留期。

每份 ContextPacket 保留 ContextId、TaskId、计划版本、当前观察的时间/来源/有效性、当前能力和限制、至多 8 个相关 World 实体、至多 4 个最近原回执引用、至多 8 个 Memory 命中，以及截断/缺源/失效/冲突标记。机器人坐标转换必须引用原标定/变换版本；未知变换不推导坐标。图像、音频、点云和张量只保留有界句柄。

上下文最多 64 KiB；候选输入估算上限 8k token，输出 2k，原任务累计 100k，并区分估算与供应商报告。查询长度最多 256 字节，单任务查询最多 48 次，Memory 单次扫描最多 256 条；查询和存储 IO 受原任务剩余期限约束，单次 Memory 子步骤最多 100 ms，异步入出队固定 8 槽。任何记忆等待都不阻塞本地控制，Stop 保留原独立路径。

“最近 4 个回执”是决策快照，不等于直接丢弃供应商工具协议历史。保留当前活跃 reasoning/call/result 必需序列；全部跨任务历史不得堆入提示词。若必需续接加当前快照超过上限，明确 CapacityExceeded，保持停稳并结束/交还任务。首批不伪造压缩完成；供应商兼容压缩需显式 checkpoint、原记录引用、原额度连续验证和独立回放，另作为该里程碑的验收项；不能直接恢复已撤回的“最近四轮”试验。

当前状态与检索到的历史事实冲突时，保留二者来源，以当前独立有效观察供本次决策；历史条目返回 Contradicted 或 Stale。更新必须产生有新观察来源的新 Revision，不覆盖旧 observed_at。模型推测不会自动成为已确认事实。

## 检索、纠错、删除与持久化

首版是每用户/机器人最多 256 条的有限本地仓库，最多 4 MiB 完整归档，事实字段加有限关键词的确定性索引，不引入 embedding。查询按作用域、类别、适用身体/环境、期限和来源状态过滤，再按明确评分及 ID 稳定排序，至多返回 8 条。有限结果带 omitted_count 和筛选原因，不能把静默缺失当作零经验。

内存业务规则在 runtime，平台 IO 只处理 protocol MemoryArchive。模型与 Agent 不打开文件；可信入口在普通非控制线程加载并验证后提供 bounded snapshot。仓库有唯一写者，路径由操作者提供，拒绝符号链接和覆盖错误作用域；新版本写临时文件、sync、原子发布，避免读者看到部分版本。保存失败保留旧已发布版本，反馈 Uncommitted，不把内存更新称为已持久化。

纠错是带 expected_revision 的新版本，引用被更正条目和新证据；并发旧 revision 拒绝。删除是先发布墓碑、立即从可检索索引移除，再完成有界归档重写清除 Memory 正文；重开不能复活被删条目。独立原物理 Episode 不被 Memory 删除隐式改写，若源文件按其保留策略另被清除，检索明确 SourceMissing。损坏/未知版本/权限错误不读取部分事实，禁止默认为空仓库后覆盖；仓库满拒绝写入或执行明确保留操作，不无限增长。

Memory 不可用返回 TypedUnavailable，ContextPacket 显式 memory_unavailable。当前任务若有独立有效观察且仍可满足原目标，可在原预算下继续；若缺少必要信息则停稳并请求补充，不因服务故障推测目标、恢复旧许可或默认为成功。

## 新 API 和版本影响

拟增加 MemorySource、MemorySnapshot、MemoryQuery、MemoryResult、MemoryRecord、MemoryUpdate、ContextPacket、ContextAssembler 和具名错误；字段封闭并按行为验证，内部存储不公开。Agent 仅导出窄只读 context/memory 查询；可信写入管理入口与只读模型工具分开。新 DTO/MemoryArchive 有独立版本和最大尺寸，旧消息/归档不隐式升级；旧 Brain 原请求/预算/关闭验证保留，新增 context/memory 引用要以明确版本记录，不能改写旧验收数据。

已有正常/恢复 brain-sim 与 learning-sim 都继续使用原 owner、任务 budget 和 stopped verification。首版增加显式可选 Memory 仓库配置；缺省路径不偷偷创建用户长期仓库。既有 0.9 经验字节是来源，不当作完整三类仓库迁移成功；读取旧字节后显式转换、保留摘要与未知字段拒绝，原文件不覆盖。

## 逐项验收与实施次序

| 门槛 | 要求 | 能证明它的权威证据 |
| --- | --- | --- |
| B1 领域/依赖 | typed scope/version/source/expiry；无设备/权限对象；依赖边未变 | 公开接口行为测试、元数据/依赖图及全目标编译 |
| B2 三类和容量 | 三类均能写入/查询；满仓、超正文、超结果、总归档界限 | 边界测试和实际仓库尺寸；不能只测一类经验 |
| B3 隔离 | task 记忆不跨任务；长期/经验按声明允许跨任务；不同用户/机器人拒绝 | 至少两用户、两机器人、两任务矩阵，匹配查询实际输出 |
| B4 Episode 来源 | 成功/失败/取消/未知分开；经验与独立原 Episode 原身份相符 | 保存后的 Episode 回放、源缺失/篡改/错序拒绝；摘要不是认证 |
| B5 当前纠错 | 旧位置/身体或技能版本不能覆盖新观察；新证据更新 revision | 实际仿真场景变化、原观察/Memory/ContextPacket 和新决策因果记录 |
| B6 删除/保留 | 删除与到期后检索/重开不复活；清除 Memory 正文；时钟变化保守 | 同作用域冷重开、并发旧版本拒绝、归档字节核对 |
| B7 不可用 | 存储损坏/权限/超时返回明确降级；不改变当前权限与 Stop | 实际文件故障和运行会话，分开报告停稳/记录/任务结果 |
| B8 上下文 | 目标/进度/能力、原观察、最近回执及 Memory 引用齐全且有界 | 独立 ContextPacket 重开与来源核对；超限停稳而非预算重置 |
| B9 跨任务真实模型 | 任务 A 提取经验，独立任务 B 检索并使用；旧经验被新观察纠正 | 真实 DeepSeek 原响应/工具结果，两任务不同身份、原绑定和最终物理结果；不得用替身通过 |
| B10 供应商续接 | 必要链保持、context/checkpoint 来源可核对、原预算不重置 | 实际 SDK 编解码行为测试与真实供应商超过窗口的连续任务；未完成压缩单独标未完成 |

实施依次完成 B1-B3 契约/索引，B4/B6/B7 归档/来源/变更，B5/B8 有界组装，B9 实际跨任务，B10 供应商兼容的窗口/压缩资格。每阶段保留已有正常/恢复及视觉/关节测试，Rust 修改执行 fmt/check/clippy/test 四项全仓检查、依赖图/协议一致性检查；Linux/Mac、真实模型与受控故障分别报告。没有真实 API、独立原源、实机、相机和相应逐项证据时，不能宣称全愿景完成。

## 认可决定与实施状态

项目所有者已认可上述既有 crate 内 Memory/context 模块职责、窄接口和独立版本 DTO/归档；该认可不包含新 crate、数据库/向量库、供应商依赖、supervisor→runtime 边、训练后端或硬件选型。首批契约与有界内存索引见[0.11 实施检查点](audit-0.11-memory-foundation.md)，归档与文件冷重开的基础行为见[第二检查点](audit-0.11-memory-archive.md)；平台单写者与原子发布见[第三检查点](audit-0.11-memory-publication.md)；原 Episode 字节适配与独立结果核验见[第四检查点](audit-0.11-memory-source.md)；有界非控制文件服务见[第五检查点](audit-0.11-memory-io.md)；原任务绑定的 Agent 只读查询见[第六检查点](audit-0.11-memory-query.md)；版本化查询/响应/拒绝、原因果帧及独立历史记录见[第七检查点](audit-0.11-memory-query-wire.md)；有界上下文契约、原任务组装及当前历史复查见[第八检查点](audit-0.11-context-foundation.md)；完整上下文独立归档、实际字节上限与历史冷重开见[第九检查点](audit-0.11-context-archive.md)；原任务上下文读取预约、双期限完成复核与 Agent 只读 facade 见[第十检查点](audit-0.11-context-read.md)；Context 查询封闭协议、因果帧与独立历史记录见[第十一检查点](audit-0.11-context-query-wire.md)；Worker 实际仿真捕获、原任务预算与失败关闭见[第十二检查点](audit-0.11-worker-context-capture.md)；最近 Context 回执的原 World/物理关联、每次当前完整源字节核对及失效排除见[第十三检查点](audit-0.11-context-receipt-sources.md)；World 专用原来源提取与实际 Sim 跨任务历史索引读取见[第十四检查点](audit-0.11-world-memory-projection.md)；World 完整原来源进入既有有界普通文件服务与实际失效复查见[第十五检查点](audit-0.11-world-memory-io.md)；查询原双期限贯穿普通 IO 子步骤与实际 Agent/Sim 组合见[第十六检查点](audit-0.11-memory-query-io-deadline.md)；显式实际仿真会话结束后的自动 World 经验导出见[第十七检查点](audit-0.11-world-memory-auto-export.md)；独立实际任务的显式共享 World 经验追加、版本/墓碑/唯一写者保留见[第十八检查点](audit-0.11-world-memory-shared-publication.md)；独立原 World/任务/绑定来源保存和实际目录删除后冷回放见[第十九检查点](audit-0.11-world-memory-source-registration.md)；登记来源的独立当前读取、原任务关联及发布前结果重放见[第二十检查点](audit-0.11-world-memory-registered-lookup.md)；八名额普通来源核验线程、继承原查询期限及冷发布生产接入见[第二十一检查点](audit-0.11-world-memory-lookup-worker.md)；实际开发会话 World Memory 查询、独立任务历史结果、当前仓库/完整来源联合复查及原停止路径见[第二十二检查点](audit-0.11-world-memory-live-query.md)；模型只读 Memory 工具、完整历史投影与实际 supervisor→Worker 桥接见[第二十三检查点](audit-0.11-model-memory-tool.md)；原模型/Memory 查询/Worker 交付、新状态与物理历史联合回放见[第二十四检查点](audit-0.11-model-memory-joint-replay.md)；原 Memory 查询完整归档进入 Agent Context、原元数据提取和独立当前仓库/来源失效复查见[第二十五检查点](audit-0.11-context-memory-record.md)；实际开发会话的已交付原查询、普通线程当前仓库/来源重读、Robot/World/capability 联合 Context 与停止/双期限见[第二十六检查点](audit-0.11-worker-context-memory.md)；模型只读 Context 工具、完整原上下文投影和 Context/Memory/Worker/新状态/动作联合回放见[第二十七检查点](audit-0.11-model-context-joint-replay.md)；独立原 World 几何/当前观察自动冲突判定、原坐标系边界及容量拒绝后的会话保留见[第二十八检查点](audit-0.11-context-world-conflict.md)；可信独立原 World 新来源驱动的显式持久 revision 纠错、旧查询排除与完整来源核验见[第二十九检查点](audit-0.11-world-memory-correction.md)；供应商报告的单次 8k 输入上限、原预算/拒绝记录和锁定 SDK 编解码校验见[第三十检查点](audit-0.11-model-input-budget.md)；完整规范请求的版本化有界输入估算、原预算 metadata 与独立完整/legacy 记录回放见[第三十一检查点](audit-0.11-model-input-estimate.md)；显式历史读取策略及真实 DeepSeek A 成功/B 预算停止与关键词未命中的证据见[第三十二检查点](audit-0.11-model-history-policy.md)；新任务按单 response 8k+2k 上限作 token 预约、旧 byte 预约规则保留与真实查询命中一经验后的 8k 输入拒绝见[第三十三检查点](audit-0.11-model-token-reservation.md)；完整 canonical Context 无损表示、结构化 scalar guide 与 legacy 投影关联，及真实 B 一动作后的 8,118 input 拒绝见[第三十四检查点](audit-0.11-context-compact-projection.md)；后续完成通用 Context Memory 组装与完整生产查询、有界非控制发布、token 预算、生产可信查询路由、有界非控制 IO、最新仓库复查和模型工具及实际跨任务验收。

工程依据：AGENTS.md 明确要求“Directory and crate changes require an approved architecture proposal.”；Rust 编码规范的目录架构变更流程要求“等待用户明确认可方案”，新的领域与 adapter 边界属于该门槛。本方案的完整三类 Memory/通用 ContextPacket 是超出既有有限经验范围的职责申请，而不是对所有普通辅助文件重复申请。


2026-10-09 后续：已完成[第三十五检查点：带原始来源的状态窗口与真实跨任务目标完成](audit-0.11-source-linked-state-window.md)。真实 DeepSeek 在原预算内读取一条跨任务经验，经过完整 Context 与每步新 State 完成两目标/home，完整 Memory/Context/Worker 来源联合回放通过。最终 2,202 项测试通过；这不代表新观察纠错、学习收益、长期容量或实机完成。


2026-10-13 后续：已完成[第三十六检查点：有界来源准备与查询交付过期](audit-0.11-memory-source-preparation.md)。原普通来源线程提前准备最多八个来源，实际查询仍核对当前完整仓库/来源及原双期限；保存证据后过期返回原收费查询的 Expired，未交付结果不能用于 Context。最终 2,207 项测试 / 56 组和 13 crate 架构检查通过。真实 DeepSeek B 首次 Memory 即命中，并在故障后重观察、完成两个目标；最后 home 提案 8,098/8,000 输入拒绝，完整恢复仍未完成，原失败和严格回放拒绝均保留。


2026-10-13 后续：已完成[第三十七检查点：历史来源表与真实 Memory 故障恢复完成](audit-0.11-state-window-table.md)。v3 历史来源表可精确展开全部 v2 历史标量，完整来源 metadata/native journal 保留，旧 v1/v2 及 legacy 原规则继续回放。真实 DeepSeek B 在原 8k/100k 下首次 Memory 命中、完整 Context、一次实际故障后重观察、完成两目标与 home；最后 input=7,949，完整 Memory/Context/State/动作/物理联合回放通过。2,210 项测试 / 56 组和 13 crate 架构检查通过。有限恢复完成不代表持久纠错、学习收益、完整三类 Memory、长期容量、OpenAI/GPT 实际 API 或实机/相机完成。


2026-10-13 后续：新增[第三十八检查点：真实模型读取期间的持久 Memory 纠错与旧引用撤回](audit-0.11-live-memory-correction.md)。复用同一实际 Task B 的失败及新观察/成功来源，通过原显式管理入口将 revision 1→2；真实 Task C 已交付旧查询保持原样，后续 Context 明确 WithdrawnOrChanged，模型用新 State 完成两目标/home。完整 Memory/Context/State/动作/物理联合回放和新 Worker 冷重开 revision 2 通过。管理暂停仅作用于非控制模型进程，原 Worker/时钟/预算持续；不代表模型获得写入权限或自动学习。无 Rust 改动，749 编译输入与第三十七检查点资格一致，完整愿景仍 active。


2026-10-14 后续：已完成[第三十九检查点：显式持久删除、墓碑与真实旧引用撤回](audit-0.11-memory-removal.md)。原管理边界新增 --memory-remove，以独立原根绑定用户/机器人 scope、准确 revision、唯一写者和原子墓碑发布删除当前正文；模型仍只读。真实 DeepSeek E 的旧查询保留，删除后 Context 明确 WithdrawnOrChanged，再用新 State 完成两目标/home；经验追加后墓碑保持，新 Worker 冷查询为空。2,213 项测试 / 56 组及 13 crate 架构通过，749 编译输入仅六个既有文件变化。仍需完整 Task/Knowledge 生产来源、保留/压缩、长期容量及其他原愿景要求，不把经验删除等同完整三类 Memory。

2026-10-14 后续：已完成[第四十检查点：记忆交付容量拒绝与真实查询细化](audit-0.11-memory-delivery-capacity.md)。完整准备结果超过既有 7,500 byte 交付上限时，保留原归档，返回原 cause/charge 的 Capacity；原 Expired 优先级及期限不变，Context 仅引用实际交付结果。真实 DeepSeek G 收到 Capacity 后按任务指定词细化查询，读取单条真实经验及完整 Context，再用每步新 State 完成两目标/home；9 次原收费 admission、90k/100k reservation、最大 input=7,875/8,000，完整模型/Memory/Context/动作/物理联合回放通过。2,215 项测试 / 56 组及 13 crate 架构通过，749 编译输入仅四个既有文件变化。细化策略由任务提示给定，不证明自主学习；完整 Task/Knowledge 来源、生命周期、长期容量及完整愿景仍待完成。


2026-10-14 后续：已完成[第四十一检查点：原任务声明的真实 Memory 来源](audit-0.11-task-memory-source.md)。可信入口显式发布原 TaskOriginArchive 支持的 declaration-only Task 记忆，完整任务身份、原时间、全部目标和预算保持；模型仍只读，当前来源缺失/损坏撤回引用，Task 不替代新 State 或授予权限。真实 DeepSeek H 读取 Task/Context 后以每步新 State 完成两目标/home，三个动作验证成功；8 次原 admission、80k reservation、45,990 reported tokens、最大 input=7,704。完整模型/Memory/Context/规划/物理冷回放通过，八个历史回放与核验脚本通过且原失败保留。固定七阶段、2,221 测试 / 57 组和 13 crate 架构检查通过；753 编译输入，19 个既有文件修改及四个既有模块内新增文件，无 crate/依赖边/schema 变化。完整 Task 计划/进度、Knowledge、生命周期、学习、实机/相机及完整愿景仍未完成。


2026-10-14 后续：[第四十二检查点：Task 历史计划与进度事实投影](audit-0.11-task-memory-progress.md)完成领域部分。纯 runtime 接口先独立回放原完整 Task prefix、计划和 World/物理结果，再提取原目标/计划身份、尝试/原收费、未解决目标及最终返回确认；child success 不等于 GoalAccepted，取消/停稳不等于完成，2 KiB 超限明确拒绝、不删历史。2,224 项测试 / 57 组、固定七阶段及 13 crate 架构检查通过；754 编译输入，三个既有文件变化及一个既有模块内普通新文件，无 crate/依赖边/schema 变化。原真实 DeepSeek H 的模型/Memory/Context/物理历史用当前构建再回放通过，无新 API 或动作。本轮尚未接入进度原字节 producer/当前来源核验/持久版本更新与模型查询；已确认查询按 ID 排序，不能以追加快照代替正确版本语义。完整 Task/Knowledge、生命周期和完整愿景仍未完成。


2026-10-14 后续：[第四十三检查点：Task 进度版本更新与原创建锚点](audit-0.11-task-memory-progress-update.md)完成领域版本更新。新 prefix 必须延续完整原声明/home/configuration、全部旧 transition/物理事实/已用 capability，并有新工作与新 digest；first/current 两个引用保留最初创建时间，准确 revision 更新保留 ID/类别/retention。五项 provider=none 测试验证实际 Sim 事实上的 revision 1→2→3、合并原子发布与仓库冷重开、当前查询及旧 Context 撤回，以及旧 source 必需、相同时间新工作和篡改/越 scope 拒绝。固定七阶段、2,229 测试 / 57 组、13 crate 架构全部通过；755 编译输入，三个既有文件变化及一个普通测试文件新增，无 crate/依赖边/schema 变化。原真实 DeepSeek H 完整记录用当前构建回放通过，无新 API 或动作。进度原字节 producer/reader、当前来源复查和真实模型读后决策仍未接通；查询收费自身不能触发 revision 更新，否则会撤回刚交付引用。完整愿景仍未完成。


2026-10-14 后续：[第四十四检查点：完整 Task 进度来源字节与独立回放](audit-0.11-task-memory-progress-bytes.md)完成完整来源离线格式及 reader。Task prefix/原 origin 与完整 World/physical children 由同一 whole-file digest 绑定，64 MiB/32 children 及原任务限额有界；checksum/结构合法不等于进度，必须完整 canonical Task/World/物理重建。实际 Sim 三动作样本 557,817 bytes、15 原记录/三 children 由实际 Worker 只读入口及独立根/SHA 复核，错误摘要/根/参数拒绝，源字节不变。固定七阶段、2,235 测试 / 58 组、13 crate 架构通过；758 编译输入，六个既有文件变化及三个普通源码/测试文件新增，无 crate/依赖边/live schema 变化。原 DeepSeek H 全记录当前构建回放通过，无新 API 或动作。自动来源生产/私有登记、first/current 全 root/current-availability 查询复查、进度触发发布和真实模型读取仍待接通；完整愿景未完成。


2026-10-15 后续：[第四十五检查点：Task 进度的当前双来源查询核验](audit-0.11-task-memory-progress-query.md)将完整进度来源接入既有普通 Memory source worker。first/current 文件须分别当前存在并通过 whole digest 与完整回放，再比较完整原 root 字节和历史延续；任一文件删除/损坏、扫描后丢失锚点或同 Task 身份但运行根被改写均排除，原 deadline/收费不变。四项实际 Sim 来源查询测试通过，样本由 fixture 手工登记，自动 producer 和真实模型进度查询未验收。第二轮固定七阶段、2,239 测试 / 58 组、13 crate 架构通过；759 编译输入，七个既有文件修改和一个普通测试文件新增，无 crate/依赖边/live schema 变化。完整来源实际 CLI 与旧真实 DeepSeek H 三条全记录回放串行通过，无新 API/动作。首轮既有联合校验 Binding 失败和并行只读回放超时完整留存，原因未证明，未放宽门槛；仅增强测试失败时保留现场。下一步为可信 idle 边界的 meaningful-progress 自动生产/登记/版本发布及预准备，再做真实 Worker/模型读取和原预算目标验收。完整愿景仍未完成。


2026-10-15 后续：[第四十六检查点：可信 Worker 自动生产与发布 Task 进度](audit-0.11-task-memory-progress-publication.md)接通显式 direct Worker 配置下的完整来源自动生产、私有登记、同 ID 连续 revision 更新和原 source worker 的有界异步预准备。收费自身不触发 revision，首次锚点/creation/retention 原样保留，当前仓库只允许 open、绝不因丢失而创建空替代；缺失来源、持久删除、损坏存储均拒绝且物理证据保留。实际三动作自动形成 revision 1→2→3，实际 Memory 工具交付进度；失败/stop 不制造完成。固定最终源码七阶段、2,244 测试 / 58 组、13 crate 架构通过，761 编译输入，11 个既有文件修改和两个普通文件新增，无 crate/依赖边/live schema 变化。918,227-byte 自动来源、20 个原记录/三 children、原查询/Context 拒绝、原使用 [3,0,1,7,0,0,0] 及已有来源和真实 H 全记录串行复核通过；这些只读复核无新 API/执行，仿真动作已按测试事实单独记录。发现完整进度 Context 超过原 7,500-byte local transport 上限，正确返回 Capacity，未扩大/截断/退款；完整 Context 紧凑表示、Supervisor 配置、真实模型读后决策、细化 Memory 故障降级和长期容量仍待完成。首份候选回归日志保留，人工复核补上缺失仓库路径后重新完整资格；最终结论只针对 r2 当前源码。完整愿景仍未完成。


2026-10-15 后续：[第四十七检查点：完整 Task 进度 Context 交付](audit-0.11-task-progress-context-delivery.md)解决初次和更新后两源进度的实际 Context 容量问题。独立 Context archive v2 无损共享重复字段/子树，保留 v1 原字节和原未压缩/编码容量；实例内 canonical 字节缓存不保存当前可用性。可信 publisher 的已验证 immutable facts 经原 source service/八 credits 预准备，查询仍核验当前文件；Context 仅复查原查询准确记录，换版先于无关 source IO 撤回。实际 first/updated Context 为 6,198/7,072 bytes，对应等价 v1 为 8,139/10,232；原 7,500 ceiling/原期限/费用不变，旧 revision 撤回且原查询摘要保留，恢复场景两收据完整交付。固定七阶段、2,248 测试 / 58 组、13 crate 架构通过；762 编译输入，17 既有文件修改和一个普通 codec 文件新增，无 crate/依赖边/第三方依赖/实时 schema 字段变化，明确新增独立归档 v2。11 份实际证据、21 原 Task 记录/三 children、原使用 [3,0,1,8,0,0,0]、既有来源与真实 H 全记录串行复核通过；只读回放无新 API/动作，仿真动作单独记录。Supervisor 配置、真实 provider/模型进度读后决策及其他长期愿景仍未完成，不能以实际 Context 成功替代真实模型或硬件验收。


2026-10-15 后续：[第四十八检查点：Supervisor 进度配置与模型可读 Context 路由](audit-0.11-supervisor-task-progress.md)接通可信 `--record-task-progress-memory`，与旧声明 flag 互斥/唯一且继续要求原仓库/robot/录制 scope。修正模型适配器对 transport v2 body 的错误假设：从完整解码领域数据生成不变 v1 DTO/既有模型 compact 表示，原 Query digest 仍绑定实际 transport bytes，不暴露内部字典。实际 Supervisor 工具路由读取初次/更新后的进度和完整 Context，并以每次原新 State 的完整 scoped Invoke 完成三个仿真动作；provider=none/model_calls=0 明确保留，不伪造模型记录。固定七阶段、2,250 测试 / 58 组、13 crate 架构通过；763 编译输入，三个既有文件修改和一个普通测试文件新增，无 crate/依赖边/协议字段变化。独立复核 103 原文件、十条实际路由事件、两份 v2 Context 完整模型还原、原调用字段/command bytes/Query digest、同 ID revision/retention 与实际物理 source replay；旧真实 H 全记录串行回放通过，原字节/预算不变。真实模型读后决策及完整 model-record 联合验收和其他长期愿景仍未完成。


### 第四十九检查点：受控模型进度联合记录

受控归一化模型 fixture 的八次原调用、实际进度查询、完整 v2 Context、新 State、三个仿真动作及最终原目标已通过独立联合重放；export-only 进度模式不提示禁用读取。七阶段全部通过：2,252 tests / 58 groups，零失败/ignored，13 crate 架构通过。没有真实 provider 新进度调用，不代表自主决策、硬件或完整愿景验收。详见 [联合审计](audit-0.11-model-task-progress-joint.md)。


### 第五十检查点：来源关联的模型 Memory 去重

v4 窗口仅将与后续完整 Context 中原 query digest/全部 record 精确匹配的重复 Memory records 改为原 journal/source 引用；普通 assistant text 与所有查询事实保留，含文字 ToolCall 的已消费 State 退休仍满足原来源约束。旧 v1/v2/v3 精确重放兼容，重封引用攻击拒绝。2,257 tests / 58 groups、七阶段和 13 crate 架构通过。两次真实 DeepSeek 新进度读取已关联，但实际后续输入分别 9,791/8,485 超过原 8,000，提案拒绝，原目标均未完成；不得称完整真实进度验收通过。见 [容量审计](audit-0.11-model-task-progress-window.md)。


### 第五十一检查点：真实进度闭环与有来源 Context 窗口

完整标量共享 v3 保持全部字段和原 World 字节；窗口 v5 在完整 Context 先交付、随后原 fresh State 满足关联后，以原 journal 引用替代重复 packet，同时保留完整 Memory/guide。旧 v1/v2/v3/v4 窗口与旧 Context 规则继续兼容。2,263 tests / 58 groups、七阶段及 13 crate 架构通过。真实 DeepSeek 八次原调用、80,000 reservation、39,408 reported tokens、最高 input 7,593≤8,000，三个仿真动作与原目标完成，完整独立模型/Memory/Context/planning/physical 重放通过。旧容量失败记录保留，未消费 State 的严格 planning 拒绝不被弱化。完整愿景及硬件/Knowledge/学习创造仍未完成。见 [真实闭环审计](audit-0.11-context-scalar-sharing.md)。


### 第五十二检查点：有来源的 Knowledge 声明与纠错

已接通历史 Preference/Scene 声明、完整原 Task 来源、有界八修订 archive、可信发布、跨任务查询、完整旧前缀纠错和持久墓碑。模型总结保持 UnverifiedSummary；操作者 RecordedFact 仅证明录制陈述，不是场景物理事实。原创建/retention 不刷新，first/current 来源每次复查；纠错撤回旧 Context，删除后同 ID 不复活。固定七阶段、2,269 tests / 58 groups、13 crate 架构及 14 个独立核验脚本通过，773 编译输入、21 既有文件变化/七普通文件新增，无 crate/依赖边/live schema 变化。128 个原文件的独立核验覆盖六查询、两 Context、缺失/不安全权限与恢复；均为合成陈述和实际进程测试，无新 API/运动。旧真实 DeepSeek 名义仿真任务本轮只读重放通过，不代表 Knowledge 真实模型验收。真实模型读后决策、生命周期/GC、学习、实机与完整愿景仍未完成。见 [Knowledge 审计](audit-0.11-knowledge-memory.md)。


### 第五十三检查点：真实模型使用 Knowledge 与旧场景冲突

两个真实 DeepSeek 任务跨任务读取合成 Preference/Scene 来源与完整 Context。偏好任务按知识选择 5→4→home，八次调用/80k reservation/最高 input 6,331；旧场景任务依当前 Task 和新 State 执行 4→5→home，十次调用/100k reservation/最高 input 6,773，两次额外状态查询提案准确拒绝且收费保留。两原目标、六动作和完整模型/Memory/Context/planning/physical 独立重放通过；六类缺失/替换/错误 scope 检查拒绝。知识正文和证据不被自动写成当前事实；合成声明不是真实用户偏好或模型产出的知识。本轮 18 次真实模型 API、一次 catalog；无 Rust 变更，773 编译输入及三个二进制与第五十二检查点资格一致，复用其七阶段/2,269 tests/13 crate 验收。不是 GPT、硬件、自动知识更新或学习创造验收；完整愿景仍 active。见 [真实 Knowledge 模型审计](audit-0.11-knowledge-real-model.md)。


### 第五十四检查点：显式原子到期正文清除

MemoryIndex/可信 Worker 管理入口补齐过期正文持久清除：最多 256 条全批预检，缺时间/非 civil/异 epoch/回拨或 revision 溢出均无部分修改；准确保留未过期记录、旧墓碑、原创建与 retention。expected generation、单写者和原子发布继续生效，零过期不重写；身份名额不释放，原来源与历史查询保持。实际五秒保留期内交付的已纠错 Knowledge，到期后形成墓碑 revision 3、撤回旧 Context、空查询且同 ID 不复活。固定七阶段、2,275 tests / 58 groups、13 crate 架构及 16 独立脚本通过；775 编译输入、七既有文件修改/两个普通文件新增，94 原文件独立核验与三个零动作 Worker 重放通过。两个既有真实 Knowledge 任务的原模型/Memory/Context/planning/physical 及六项拒绝用本轮构建重放通过，原字节和预算不变；本轮零新 API。来源 GC、长期身份容量、学习与实机仍未完成，完整愿景 active。见 [到期清除审计](audit-0.11-memory-expiration.md)。


### 第五十五检查点：有界 Knowledge 来源回收

显式可信入口仅回收原 retention 已过、对应更高 revision 墓碑、无任何当前引用的 canonical Knowledge 来源，每次一份；完整预检、私有单链接/原文件身份/SHA、原 scope/时钟、expected generation 和 sole-writer 保持。固定持久 intent 先于 unlink，残留 intent 或 archive pending 拒绝重试；不改 Memory archive、Task/World/物理格式或身份墓碑。六项实际进程测试及真实子进程 Intent helper kill/reap 验证通过。第二轮七阶段、2,282 tests / 58 groups、13 crate 架构与 17 独立脚本通过；777 编译输入、七既有文件修改/两个普通文件新增，73 原文件证明两份来源准确回收、原 history 可重放、无复活。首次既有视觉 fixture 原生发布 WorldCandidate(Deadline) 失败完整留存，同源码/限制三次单项复核和第二轮全仓通过，根因未确认。既有真实 Knowledge/进度模型、原查询/物理及失败记录均以当前构建复核，零新 API。本次不是通用来源 GC、长期身份容量、自动崩溃恢复、学习或实机验收，完整愿景仍 active。见 [来源回收审计](audit-0.11-knowledge-source-collection.md)。
