# 0.9 仿真自主学习与动作创作方案

日期：2026-10-05。状态：架构已认可，实施中；本文是设计与验收要求，不是实现或 AGI 证明。

认可依据：项目所有者在本聊天明确回复“OK 架构认可了”。以下既有 crate 内
的扩展按本文范围实施，不再重复请求同一架构认可。新供应商、视频依赖、
新身体或训练后端仍按下文具体边界审查。

用户明确选择先用仿真，并要求机器人收到“跳个舞”后自行理解、寻找参考、
学习和行动。目标是可扩展的自主具身智能；舞蹈是首个验收任务，不把产品
限定为舞蹈应用，也不把固定动作脚本、模型口头完成或工具调用成功称为 AGI。

本方案扩展 [0.8](proposal-0.8-real-gpt-autonomous-simulation.md)。0.8 已认可
真实模型与持续仿真任务，但未批准搜索、跨任务 Memory 或模型创造的新动作
执行。原阶段 A 尚未完成，必须先接通并验收，不以本方案替代原验收。

## 第一具身体与最终任务

第一具身体复用同一持续存活的 SimMobileBase，学习的是用移动、转向、停顿
表达节奏的底座舞蹈。仿真 pose/velocity 来源明确标为仿真真值；不冒充摄像头。
底座没有手臂或腿，人的动作必须映射为适合其能力的表达。多关节或人形身体
是后续独立范围，不能以底座演示宣称人形舞蹈、平衡或动作迁移已完成。

用户只给目标与有限约束，例如“学一段舞蹈，跳二十秒，结束后停稳”。生产
入口不提供完整动作答案。模型可查询身体能力、检索参考、生成候选动作、
接收试演反馈并修改；无法适配时明确说明原因。首次任务结束后保存有来源的
候选和证据；第二个独立任务检索经验，并用当前身体和环境重新验证。

## 能力闭环

```text
用户目标（首批文本；语音入口另行接入）
  -> 身体能力与当前状态
  -> 搜索参考 / 检索经验
  -> 理解参考、生成适合身体的有界动作候选
  -> 本地候选验证与隔离仿真试演
  -> 真实模型依据试演反馈修正
  -> 发布任务作用域的候选技能版本
  -> 原授权、安全、控制、仿真设备与反馈验证
  -> 独立任务评估、记录和经验保存
```

搜索资料和试演记录属于非可信输入，不能修改系统规则、授权、校准或控制
期限。模型可创造新方案，但只能通过已验证的类型化动作表达提交；不生成
或运行任意 Rust/Python/shell，不接触设备句柄或自行部署控制策略。

这里的首批“学习”是理解参考、生成和修正动作组合、保存可复用经验。
不是在线修改模型权重。训练新运动策略、自动模型升级属于后续独立方案。

## 当前结构与拟扩展职责

当前：core 表达领域契约；runtime semantic/autonomy 维护任务预算、子计划
与目标判定；sim 提供底座/夹爪/关节；Agent 提供已授权技能/状态接口；OpenAI
适配器拥有供应商请求；worker 独占仿真设备；supervisor 监督并组合非控制大脑。
公开 Agent 当前只路由 Motion、WorldMotion、Gripper，没有 Dance 路由。
MoveSequenceSkill 能产生有序 MoveTo，不具备拍点、试演或舞蹈完成判定。

拟在现有 crate 内扩展，不新增 crate，不移动旧目录，不增加依赖方向。

| 位置 | 拟扩展职责和 API 影响 |
| --- | --- |
| core 既有 semantic 契约 | 身体描述、有限动作候选、参考/试演引用、候选版本、舞蹈任务条件；纯领域类型，无网络、IO 或供应商字段 |
| runtime 既有 semantic/autonomy 与 motion_plan | 候选验证、任务内技能版本、试演/执行阶段、舞蹈评估；复用原预算、计划、授权、安全和可信结算 |
| sim 既有底座适配器 | 复用底座；独立试演实例不能改写正式设备状态，不扩展为新的物理引擎 |
| protocol 既有 schema/agent/recording | 显式新版本的候选、试演、任务和引用消息；旧工具与旧单次模式不隐式放宽 |
| agent 既有任务/状态/服务职责 | 查询身体、提交候选、查询试演、调用已验证候选的窄接口；仍没有 socket、认证、文件或设备 |
| openai 既有非控制适配职责 | 类型化学习工具协议与受限只读资料适配；检索身份、内容容量、超时和原 call_id；供应商字段仅在此边界 |
| worker 既有持续仿真任务职责 | 单一正式 owner、独立试演生命周期、当前反馈、执行与停止证据；网络与文件 IO 不进入控制线程 |
| platform 既有 process/recording 职责 | 有限任务帧、试演/执行阶段身份和归档 IO；依赖仍仅 core/protocol，不承载 Memory 业务规则 |
| supervisor 既有入口与非控制任务组合 | 组合资料检索、模型和任务；按显式机器人/用户作用域读写有限经验文件，不拥有设备；不增加 supervisor->runtime |

这些是已认可的既有职责扩展及必要私有实现文件。具体接口需行为测试和文档。
首批使用当前批准的供应商网络依赖，不引入数据库、浏览器自动化或新视频 SDK。
若真实搜索需要不同供应商依赖/权限，先提交具体审查，不把聊天里的搜索工具
当作 Kinetra 生产检索能力。

## 搜索、理解与视频阶段

首批检索公开文本教程和有结构的动作参考。SearchResult 保留原 URL、获取
时间、内容摘要、实际内容引用和适用性；模型生成的链接不算成功检索。任务
所用资料必须实际获取并留存可核对内容。用户内容和外部网页均为数据。

检索只读，不支持账号操作、发帖或任意文件访问。适配器执行 HTTPS、拒绝
私网/本机目标、受限重定向和响应体上限；这些是可访问范围的实现约束，
不是靠提示词约束模型。具体搜索后端、认证和接口在实现前完成审查。

“理解舞蹈视频”单独作为必需的后续里程碑：实际获取许可范围内的视频，
记录原素材和时间段，提取动作/节拍，再生成候选。解码、视频模型、骨架估计
或音频分析依赖需先评审。只有文本检索验收时，必须标明 video_learning=false；
不能把模型记忆中的舞蹈描述包装成观看了视频。本方案保留视频目标，不以
文本版缩小用户提出的完整能力。

## 动作候选、试演与执行

候选表达使用有限姿态目标、停顿和时间窗；适合底座的局部坐标须由本地当前
起点/坐标系变换产生，并保留变换来源。模型不能提供任意速度命令、permit
或源时间。时长、点数、空间范围、速度/角速度及可验证约束在构造时检查。
具体拍点约束需新增受审查的契约；现有逐点到达/停稳语义不能冒充节拍控制。

试演使用隔离设备、独立 generation/资源/执行身份，以及声明的初始状态和
环境版本。试演自身也走可信执行链，返回实际轨迹、节奏误差、限界/失败、
最后停稳及原 Episode 引用。试演成功只表示该条件下可执行；正式执行前
复核当前状态和环境，不能把试演许可或回执直接用于正式执行。

模型可按真实失败反馈修正；每次候选有不可变版本与摘要。通过验证后，仅
在原任务与身体能力作用域发布解释型技能实例，执行复用可信运动原语。
没有动态代码加载或任意控制器安装。所有新版本继续消耗同一父任务预算。

完成评估分别报告：资料获取、候选适配、试演、正式执行、节奏表现、停稳、
记录完整性。动作安全不等于舞蹈质量；质量采用声明的节拍/时长/动作覆盖
标准，不能声称独立验证了审美。模型文字、Accepted、ACK 或最后停稳单独
都不能满足全部任务条件。

## 预算、上下文与记忆

沿用 0.8 同一 TaskId、期限、去重、lease 和有界队列。新增检索、候选、试演
次数和字节预算须纳入同一总账；不能另建会话重置次数。原 0.8 默认值不会
悄悄放宽，舞蹈配置需显式验证并记录。取消不依赖查询余额；Stop 有保留容量。

记忆首批保存资料引用、不可变候选、适用身体/环境、试演及执行 Episode 引用、
失败类别；固定容量、有保留策略，并提供查询、纠错和删除。原始事实与模型
总结分开保存。重开、损坏、任务隔离、来源缺失和容量满均需定义行为。
经验写入须经过可信记录检查，不能把未完成任务升格为已学会。

经验只能帮助选择新候选；再次执行重新授权、验证与获取当前反馈。历史成功
不授予当前权限，文件存在不证明录制完整，经验更新不改变系统控制策略。

## 实施顺序与验收门槛

| 里程碑 | 必须完成的可观察验收 |
| --- | --- |
| L0 持续真实大脑 | 完成原 0.8 阶段 A：同一设备多步、真实 API、原始返回/停稳、过期后的真实重观察和重规划、完整独立重开 |
| L1 参考驱动的动作创作 | 真实检索至少一项实际资料；无内置完整舞蹈脚本；模型生成新候选；试演与正式动作独立身份且同一正式设备状态持续 |
| L2 反馈修正 | 独立故障任务提供不可执行候选/环境变化，真实模型依据原拒绝修改后试演；未恢复如实失败，不用预置恢复答案补成功 |
| L3 跨任务经验 | 第二个任务重开并检索第一任务证据；改变身体限制后重新验证；错误经验可纠正/删除，损坏或不可用时明确降级 |
| L4 视频理解 | 原视频与时间段、实际提取结果、身体适配和动作因果可核对；不能用文本资料通过这一门槛 |
| L5 更广泛泛化 | 使用未见参考、改变节奏/空间及另一类目标；独立报告成功率和失败原因，不以单任务成功宣称 AGI |

每阶段还要验证取消、云端超时/失联、资料不可访问、恶意资料指令、未知工具、
错误候选、过期状态、重复调用、试演结果替换、身份错配和预算耗尽。
真实 API/搜索与受控替身分开报告；离线回放不重新驱动设备。

Rust 修改执行仓库规定的 fmt/check/clippy/test 四项全仓检查、依赖图与协议
一致性检查；必要的 Mac/Linux 和原生路径资格保留。舞蹈新能力有独立行为
测试，既有视觉与关节资格不替代它。是否有 API 凭据、搜索访问、视频模型
和实际成功结果必须现场核查，不能沿用旧检查点推断。

## 认可范围与尚未完成事项

已认可上述现有 crate 内的学习契约、Agent/协议扩展、独立试演、只读检索
适配和有限经验存储；不新增 crate 或依赖图边，不自动批准新供应商、视频
依赖、多关节身体或训练后端。后者在确定具体方案后分别提交评审。

工程依据：AGENTS.md 要求“Directory and crate changes require an approved
architecture proposal”；Rust 规范要求涉及新的架构边界先说明现状、目标、
迁移、依赖和 API 影响并获得认可。此处从只调用已有技能扩展到候选发布、
检索和 Memory，超出原 0.8 的认可范围，故不先修改生产接口再补批准。

本文写入不表示 L0-L5 已实现。架构认可后已开始实现
[参考候选、身体适配与学习预算基础](audit-0.9-learning-candidate-foundation.md)。
该基础不包含真实 API、资料搜索、舞蹈试演/执行或 AGI 验收结果。


### 第五十六检查点：失败学习试演的原始物理 Episode

已认可 0.9 的持续学习路径补齐已启动、无 loss 且可终止失败 Episode 的 exclusive 持久保存、冷重开与完整 causal replay。失败 summary 保存原 task/body/reference/candidate、compiled source/version/time/frame、实际失败设备观察与原预算；父任务时间前进到实际停止时间，不退款或刷新期限。归档异常直接 Stopped/禁止重试；后续新候选成功不改写旧失败。最终七阶段、2,284 tests / 58 groups、13 crate 架构与 18 独立脚本通过；779 编译输入，五既有文件修改/两个普通文件新增。18 原文件、一个 Terminal/PolicyDeadlineExceeded 及六个后续 Completed Episode 独立重开；截断拒绝，原 SHA 不变。反馈测试副本的一个坐标有 1 ULP JSON 舍入，明确区分于精确原物理/保存 JSON，不扩张原数据容限。首份检查因修正两项旧取消测试的错误链读取而主动中止，其日志保留，最终重新完整资格。旧真实模型/查询/物理及失败记录以本轮构建复核，零新 API。部分失败停顿样本、完整学习模型日志、跨任务失败经验迁移、视频及实机仍未完成，完整愿景 active。见 [失败试演审计](audit-0.9-failed-learning-episodes.md)。


## 学习模型原记录检查点

既有非控制模型记录器支持明确学习配置、原任务绑定和封闭离线核验。旧导航额度不变；不增加 crate 或依赖边。受控样本与真实模型验收分开，物理档案须另外核验。见 [第五十七检查点](audit-0.9-learning-model-records.md)。真实学习记录任务及学习模型到物理 Episode 联合核验继续实施。

## 第五十八检查点：真实失败学习记录

现有录制入口经两个真实 DeepSeek 学习任务验证，均未完成；三个失败试演的九份 Episode 与已交付模型反馈、原候选/参考/预算独立关联，十类故障副本拒绝。末尾无反馈提案保持不可用，不推断执行。新增只读现有 tools 文件不引入 crate/依赖边，Rust 资格复用完全相同源码/二进制的第五十七检查点。发现候选耗尽后仍宣称可重试，后续按原额度修正恢复/终止及候选时序反馈。见 [真实失败联合审计](audit-0.9-real-learning-failure-joint.md)。完整成功学习联合核验和跨任务经验仍未完成。


## 第五十九检查点：原预算继续资格

Worker 在候选/试演/正式阶段检查完成原目标的必要剩余额度与原期限；失败或拒绝在额度不足时明确 Stopped/不可重试，不扩展预算，不预留未来执行权。最后一次试演成功仍可使用原正式运动额度，Supervisor 保留 Worker 原终止状态。七阶段、2,296 tests/58 groups、21 独立脚本通过。一个新增真实 DeepSeek 任务经两次失败反馈修正，在第三次试演成功后正式完成，原 9 次模型调用/10 Episode/完整反馈及两组各 554 停顿采样独立核验。真实样本没有预算耗尽关闭；此边界有确定性实际进程测试。通用联合重放、跨任务经验、视频/实机仍待继续。见 [继续资格审计](audit-0.9-learning-continuation.md)。


## 第六十检查点：已停稳失败来源投影

新增显式 stopped-motion-v1 经验投影和 Agent 只读字节接口：只在完整原失败/中断与停止 ACK、实际零速度反馈、原 fallback 验证一致时产生已验证的历史失败。旧普通终止投影仍 UnknownRecording，不自动改写旧记录或授予当前权限。实际保存的原学习失败 Episode 在测试任务 B 中完成冷重开查询、身体条件排除及冷删除/墓碑不复活；公共只读入口九类错误来源/参数拒绝。七阶段、2,301 tests/60 groups、22 独立脚本通过。任务 B 与 retention 为接口 fixture，无新 API；完整学习参考/候选来源、生产注册/每次冷查与真实模型跨任务检索仍待继续。见 [停稳经验来源审计](audit-0.9-stopped-experience-source.md)。

## 第六十一检查点：注册来源与实际 Worker 冷查

既有 Worker 仓库和非控制来源组合支持显式停止失败注册：独立关联、原 Episode、固定本地 Sim commissioning、独占写者、expected generation、不可变三来源和原子 Memory 发布。实际独立任务查询历史失败，当前缺失/损坏/格式冲突撤回，删除后冷查询空且墓碑拒绝复活。没有增加 crate/依赖边；来源完整性不认证生产者。学习模型 Memory 路由及完整候选/参考上下文仍待继续，本轮零 API、零新运动。见 [注册来源审计](audit-0.9-registered-stopped-experience.md)。

第六十一检查点最终资格：七阶段、2,306 tests/60 groups、13 crate 架构和 23 独立核验通过；完整愿景仍 active。首次旧快照测试中止及独立脚本 epoch 表示错误记录保留，最终源码与档案核验通过。

## 第六十二检查点：学习 Worker 原任务查询

既有学习任务接口增加明确 local v2 Memory 命令，沿用实际 DanceTaskDeclaration、原 StateQuery 账本及独立有界来源线程；不伪造导航任务，不扩展预算/权限/依赖边。实际学习进程完成旧失败来源读取、当前缺损撤回与删除冷查；parked IO 的原期限/名额与取消分别验证。完整 sealed admitted/completed 档案只证明结果准备，不证明模型交付，学习模型工具路由和完整来源束仍待继续。见 [学习 Worker 查询审计](audit-0.9-learning-worker-memory.md)。

第六十二检查点最终资格：七阶段、2,313 tests/60 groups、13 crate 架构、24 独立核验全部通过。旧快照检查中止日志保留，最终 22 份新查询档案与源码/四个二进制摘要核对一致；模型记忆工具路由和完整愿景仍未完成。

## 第六十三检查点：学习模型 Memory 路由与消费关联

既有模型适配器支持独立 bounded-learning-memory-v1 类，原 24 次/250k 上限不变；Supervisor 显式仓库/robot/录制配置后先 body、一次 ReadMemory，再走原参考与 trial/formal 路径。完整 original dance goal/limits/scope/clock/收费和 canonical Worker 回执严格校验。闭合记录必须确认 feedback 并在下一已接受归一化模型请求包含它；只有保存/commit 的前缀拒绝。无新 crate/依赖边；受控实际 Worker+归一化 callback 尚非真实 provider/学习迁移/物理结果验收。见 [第六十三检查点](audit-0.9-learning-memory-model-route.md)。

第六十三检查点最终资格：七阶段、2,322 tests/60 groups、13 crate 架构与 25 独立核验通过；完整 28 文件与前缀 23 文件独立重开，公开联合入口接受完整/拒绝前缀，原 Source 与四二进制 SHA 保持。无新 API/检索/注册查询运动，真实模型学习及完整愿景仍未完成。

## 第六十四检查点：生产原响应来源

学习 Worker 在现有普通归档阶段 exclusive 保存完整 memory-read-N-wire.json，再输出；不增加工具、额度、依赖边或设备权限。原文件与实际收到字节比对，碰撞保留原文件并禁止无档案反馈。prepared source 仍须与模型确认/下一请求关联，不能当作已消费。真实 provider/当前参考/新候选/实际 trial/formal 验收继续推进。见 [原响应审计](audit-0.9-learning-memory-original-wire.md)。

最终七阶段、2,323 tests/60 groups、13 crate 架构与 26 独立核验通过。真实 DeepSeek 读取旧失败且下一真实已接受响应关联通过；新任务三个候选被拒绝、无 trial/motion，第七次报告输入 8,215 超过原 8,000 上限，任务失败保留。此处只验收历史消费，尚无记忆引导新动作成功或学习迁移；后续紧凑投影必须明确版本并保留既有 v1 历史重放。

## 第六十五检查点：紧凑历史与时序说明

现有 Memory 模型边界以独立 v2 根省去重复 hex，完整原 wire 与 decoded snapshot/receipt 元数据/SHA 保留；闭合核验按原根选择投影，保持 v1 重放。Worker 按同一固定身体限制为被拒 bounded 候选报告每段可用移动时间/最低平移与转向时间，包含前段 hold 占用，仅作必要下界。原预算、权限、依赖边与 trial/formal 不变。最终验收见 [紧凑历史审计](audit-0.9-learning-memory-compact.md)。

最终七阶段、2,327 tests/60 groups、13 crate 架构及 28 独立核验通过；真实 DeepSeek 八次响应均接受，最高输入 6,707/8,000，原历史及三次时序反馈进入后续已接受请求。候选四静态通过后隔离 trial 的末段失败，三份 Episode 独立关联，candidate_budget 停止、无正式执行。候选/模型额度未重置，失败未改写；完整学习上下文、任务成功和泛化仍待推进。

## 第六十六检查点：执行配置上下文

当前 Worker 的真实比例策略构造和模型描述共用原配置，身体查询公开减速与策略停止阈值，且关联初始化时记录的原任务完整 SHA。每次查询保留原收费、检查原源未替换，并在输出前持久完整回复；不将静态配置当作新鲜状态，不放宽 Stop、verifier 或原预算。仍在现有模块内，无新依赖边。验收与完整学习上下文来源束的剩余边界见 [执行上下文审计](audit-0.9-learning-execution-context.md)。

最终七阶段、2,330 tests/60 groups、13 crate 架构及 31 独立核验通过。新真实任务的原执行配置确实进入下一已接受请求，八次响应最高输入 7,551/8,000；第四候选隔离 trial 第二段失败，两份 Episode 完整重放，原候选额度耗尽停止，正式执行为零。末次失败无下一模型请求，未声明已消费、学会或任务成功；完整来源束和跨任务经验闭环继续实施。

## 第六十七检查点：真实学习任务的上下文数据边界

现有 core Context 模块新增绑定原 DanceTaskDeclaration 的类型化上下文，保留原额度、观测 lineage、时间分类和有限来源关系，不伪造导航任务；独立 protocol 档案保持原数据为 Historical，离线入口要求调用方选择原 scope。构造/解码不验证物理结果、不恢复权限。真实 Worker 捕获、来源内容重查、模型交付与经验存储继续实施，详见 [上下文契约审计](audit-0.9-learning-context-contract.md)。


第六十七检查点最终七阶段、2,342 tests/60 groups、13 crate 架构及 32 独立核验通过。两轮测试失败的记录保留，测试使用真实交付与原累计额度，未放宽生产期限或控制策略。新增上下文仍是领域/档案基础，真实学习来源组装、模型消费和经验闭环继续实施。


## 第六十八检查点：实际 Worker 来源组装

现有 learning adapter 的显式 v3 Context 共用原查询额度，通过普通单槽 IO 冷核验 owner 原字节与复合 trial 子档案，再读取实际 formal-device 观测组装类型化 Context。失败、取消、Memory prepared/current 与交付/模型消费仍区分；不新增 crate 或依赖边，不改变控制或原期限。真实模型消费和 aggregate 经验来源继续实施，见 [Worker 上下文审计](audit-0.9-learning-context-worker.md)。


第六十八检查点已在第十一轮固定源码资格中通过七阶段、2,359 项测试/60 组、13 crate 架构与 33 组独立证据检查。验收仅限实际 Worker 来源组装和历史回放；下一阶段在现有 model adapter/supervisor 内建立明确版本的学习 Context 工具与投影，关联原完整来源摘要、下一次模型输入和接受响应，保持原 24 次调用、8k 单次输入及总预算、原查询计费和所有执行安全边界。尚未实现或验证该模型消费入口，不据此宣称模型学习或聚合经验完成。


### 学习模型 Context 接入：纯校验与完整投影（实施中）

现有 `kinetra-openai` 新增 `learning_context_tool_feedback`，在独立原 DanceTaskDeclaration 下重开完整 Context，核对原 scope/时间/费用/status、每份材料的原 UTF-8、完整 SHA/extent、复合 children 与原父文档关系，再生成明确版本的完整投影。原 packet、所有材料和 source manifest 均保留；可读 pose/velocity 只作原观测辅助视图，原观测字节仍保留。超出原 64KiB 模型上下文容量直接拒绝，不截断来源或更新预算。原始回复全文摘要与档案摘要分别保留，当前有效、交付、认证、物理真值和权限均不提升。

使用第六十八检查点原 Worker 资料的回归核对完整来源、26 类篡改、删除仓库后的 PreparedHistory；候选撤回变体另标为构造的领域测试，历史 accepted revision 不归零。此阶段仅为纯投影 API；尚未注册新的 learning conversation/profile/tool、接入 Supervisor 或关联下一次已接受模型请求，不作为模型消费或完成证明。记录与执行的旧 profile、查询计费、控制路径和依赖边均保持。新阶段全量检查目录为 `tmp/learning-context-model-binding-qualification-2026-10-18/`，与已验收第六十八检查点分开。


该阶段首轮固定检查前六项通过；OpenAI 135 项通过、1 项旧导航联合测试失败，尚未运行后续 Supervisor/Worker 全量。保留 157 份原资料与 SHA；原两次 Memory 交付均为真实 Expired（111.987792ms、105.260042ms），原 Context 正确保留无历史，但旧引用篡改测试强制要求存在嵌套引用。仅正向测试编排增加最多四次独立付费读取，真实 Expired 才等待后发起新请求；每次实际模型/Worker 记录保留，原 deadline、查询和模型总额度不更新。Context、动作和重新封装的负向验证按实际原档案及精确模型结果定位，不固定某个输入/attempt；仍必须实际获得带原引用的 Context，否则失败，不跳过负向测试。修正后该联合用例定向通过；新纯投影四项回归通过。新完整固定检查目录为 `tmp/learning-context-model-binding-qualification-2026-10-18-r2/`，尚未完成该阶段全量验收或模型消费。


第二轮前六阶段通过，OpenAI 135 项通过、1 项旧进度联合用例失败；83 份原资料已保留。原 Context 20.316375ms 准备完成，持久化/冷重开后的交付为 153.779333ms，明确 Expired，原收费 ordinal=3 不变。先尝试在原 admission 前间隔并未证明充分：定向运行另一 Memory 查询仍过期，日志和原资料另保留；该间隔方案不作为修复或生产优化。

旧进度联合测试改为把每个真实 Expired 作为原工具结果写入原模型历史后，才允许下一次模型决定和独立收费读取；Memory 与 Context 共享最多两个额外模型调用，原 100,000-token reservation 上限保持。原基础八次调用之外最多两次，累计 reservation 必须 <=100,000；原 Worker 24 次模型上限、48 次查询、30 秒动作读取窗口和首次动作前的 60 秒模型生命周期都不扩大。非 Expired、费用/耗时异常、额度不足或未取得实际完整结果仍失败。当前读取、后续模型请求的 Memory 去重/Context 退役引用、最终物理反馈、冷重开和公开回放按实际原记录定位；三动作、完整 Memory/Context 和所有篡改拒绝断言均保留。定向运行通过，实际八次调用/80,000 reservation、零额外重读，不能据此宣称真实重读消费已验证。

已从独立检查程序调用纯公开 API，处理第六十八检查点保留的原 27,870 字节回复并生成 21,922 字节完整投影；没有模型请求、tokenizer 或下一次接受响应，不把该字节结果当作 8k 输入预算或模型消费证明。第三轮固定检查为 `tmp/learning-context-model-binding-qualification-2026-10-18-r3/`；新纯 API 的跨原 Worker 回复和负向独立检查将在完整时间敏感测试结束后执行。


第三轮前六阶段通过，OpenAI 135 项通过、1 项进度联合用例观察超时；177 份原资料及 SHA 保留。原资料确认一次 Context Expired 已作为原工具结果保留，随后独立收费 Context 成功并进入后续模型请求；最后返航在原 21.003573875 秒已提交，但旧 30 秒测试观察窗耗尽，没有原最后交付结果或完成证明。原模型根声明生命周期 59.999925500 秒，原任务和模型期限均未耗尽，不能把失败前缀说成最终回家成功。

仅这个三动作测试的初始观察窗改为在读取 bootstrap 前一次性声明 60 秒，与既有模型生命周期匹配；其他测试仍为原 30 秒。不是延长运行中原请求或模型/Worker 任务：Worker 原任务、24 次模型/48 次查询、100ms 只读查询、所有设备和本地安全期限及 100k reservation 仍保持。完成回收另外要求该初始观察 deadline 不晚于首次动作前捕获的原模型 deadline，模型期限也不更新。第六十八检查点有关 30 秒观察窗的历史证据仍为当时结果，不再描述为当前这个三动作测试仍用 30 秒。定向实际三动作/返航与完整来源通过，33.57 秒包括模型归档和冷检查；实际八次调用/80k reservation，没有额外重读，本次不证明成功任务中的实际重读消费。独立读取该原资料亦通过。第四轮完整固定检查目录为 `tmp/learning-context-model-binding-qualification-2026-10-18-r4/`，仍需通过全量与独立复核。


第四轮前六阶段、模型 136 项和 Supervisor 36 项通过；Worker 268 项通过、1 项视觉故障注入准备失败，后续会话未运行，未验收。原现场 20 份文件及 SHA 保留。SDK 在 fault=Time 进入注入前拒绝 InvalidTime(BeforeStart { start_nanos: 6414379541, end_nanos: 5050730958 })，没有故障注入 trace 或实际调用档案；它对应 4 秒请求结束点超过原选择有效期，不是该选择在请求时已经过期。由原错误和原 4 秒参数推得请求时间 2.414379541s、剩余来源窗口 2.636351417s；派生时间不冒充未产生的原请求字节。

仅收紧这个回执故障测试的请求窗口：取原选择剩余有效期与原最大 4 秒中的较短值；不改变生产捕获的 5 秒有效期，不更新观测、场景版本、请求起点或身份。每例仍必须真正收到 Succeeded 原回执后才注入，并核对原精确错误、停止、最终 ACK 和物理回放。14 项定向通过，每例新记录原请求/来源/截止；本次实际缩短窗口的例数为零，不宣称已验证短窗物理执行。另用失败现场原 WorldSourceArchive 调用公开 SDK 做只读复核：原请求拒绝，原剩余窗口请求构造有效，原完整来源字节未变；使用受控 SDK 身份且没有 session/执行权或新动作。历史第六轮提前 EOF 原因仍未确认，不能用本次不同的准备错误关闭旧问题。Worker 严格静态检查通过；第五轮完整固定检查目录为 `tmp/learning-context-model-binding-qualification-2026-10-18-r5/`。


学习 Context 纯校验与完整投影层已在第五轮通过七阶段、2,363 项测试/60 组、13 crate 架构和 34 组独立复核。公开 API 对本轮 9 份实际 Worker 原回复和 29 项负向输入完成核验；原 packet、UTF-8 来源和完整摘要保留。限定验收及历次失败见 [纯模型投影审计](audit-0.9-learning-context-model-projection.md)。新模型工具、下一次请求绑定和真实模型消费继续实施；不将纯投影通过当作模型学习或愿景完成。


### 独立学习 Context 模型配置及闭合消费关联（受控验收通过）

新增明确 `bounded-learning-context-v1` 记录类型和任务绑定 conversation/journal 构造入口，沿用原 24 次调用及 250k 累计预算，只允许学习工具与只读 Memory/Context；旧 learning/Memory 配置不能通过该入口获得 Context 工具。原 bootstrap 的闭合校验提取为共享解析；Context 不要求启用 Memory，旧 Memory 入口仍要求启用并独立选择 robot scope。该解析不读取路径、认证生产者或授予执行权。

新闭合历史 API `verify_learning_context_feedback` 先核验完整模型记录，再将独立提供的原 Context 回复逐次重算完整投影，核对原任务、原 model-call 号、严格递增的原查询号、已确认工具结果，以及下一次 normalized request 和已接受 response。缺失/额外/重复/替换来源或只有记录没有后续接受，均不能算消费。新 Context 配置内的 Memory 延用 compact-v2 投影，并单独核对 Memory 原 scope/原回复和后续接受。这里只验证准备成功的 Context；拒绝投影、长任务上下文整理、Supervisor 实际驱动与真实供应商任务尚未接通。

定向 9 项通过（含 5 项新配置/消费回归和原纯投影 4 项），旧 Memory 10 项回归通过。两份实际 Worker 场景使用受控 normalized 模型回调：Context→下一次接受，和 Memory→Context→下一次接受；原回复完整字节保存，分别 2 次/20k、3 次/30k reservation，查询累计不重置、动作零。另实际构造“工具结果已记录但没有后续请求”的有效闭合记录，消费检查仍拒绝。没有真实供应商或物理执行证明。测试进程读取设固定字节上限加 sentinel 和原 5 秒观察期限，超长/不完整行不能进入记录。

新阶段完整固定检查目录为 `tmp/learning-context-model-profile-qualification-2026-10-18/`，与已验收的纯投影范围分开；完整检查和独立来源复核完成前不将这些定向结果计为阶段验收。


本阶段首轮六项前置检查及架构通过，全量测试在 55 组中 2,235 项通过、1 项旧进度发布正向用例失败后停止。原四次收费 Context 均准备完成但在交付时超过原 100ms，104 份现场文件已保留，公开历史关联验证原 scope/ordinal/期限拒绝正确，耗时根因未确认。新增五项行为回归及两份实际 Worker 的公开组件关联复核通过；组件报告明确 full_qualification_passed=false，不代替全量验收。35 组全量独立检查尚未执行通过，不扩大重读、期限或通过范围。完整组件范围和失败记录见 [模型投影审计的后续配置记录](audit-0.9-learning-context-model-projection.md)。


相同编译输入的第二轮完整资格仍未通过：六项前置检查和架构通过，52 组中 1,875 项通过、1 项旧 Supervisor 进度用例在三次动作结果断言后等待退出耗尽原 35 秒观察窗。105 份原文件保留，公开接口确认原 180 秒任务声明、29.220478500 秒关闭记录及三个子记录，但不证明进程退出或物理结果。首轮失败用例在恢复原四份资格二进制并保持源码/额度/期限后定向通过；不覆盖任一完整失败，不确认延迟根因。未扩大期限或跳过断言，35 组独立全量复核仍未运行通过；详见模型投影审计。


后续诊断抓到进度发布内 EpisodeArchive 对每个事件重复扫描前缀的二次成本，已改为有界 ID 集合和增量时间/joint 前缀事实，保持原版本、规范字节和拒绝规则；外部 stream 原扫描入口用作 512 组独立时序对照。Worker 本次 typed Context 持久化改为同步后冷读完整原字节比较，外部严格解码保持。两项原失败用例在原 35s/100ms 等约束下分别于 13.91s/13.51s 通过，未扩观察窗、额度或重读次数。协议 91 项、Context 九项及严格 Clippy 通过；新第三轮完整资格尚待完成，见模型投影审计的性能诊断记录。


第三轮受控验收通过：七阶段、2,372 tests/61 groups、13 crate 架构和 36 组独立核验全部通过，832 份编译输入与四份运行程序摘要核对。两个初始 Context 模型场景分别使用两次/20k、三次/30k reservation，最大估计输入 1,980/3,576；Memory 独立范围、原完整字节和下一次接受均关联。前两轮完整失败及诊断现场共 501 份文件保留；新性能修正未扩大原 35s 观察窗、100ms 查询、收费次数或控制额度。限定为本机受控 normalized 模型与实际 Worker 仿真，不代表试验后复杂 Context 模型链、Supervisor 学习 Context 驱动、拒绝/长任务窗口、真实 provider、经验聚合或完整愿景完成。完整证据见 [最新受控消费验收审计](audit-0.9-learning-context-model-projection.md)。


### Supervisor 学习 Context 与有界 v2 模型历史

显式 Supervisor Context 驱动、明确拒绝投影及完整来源包含关系下的历史整理已通过本机固定源码七阶段：2,385 tests/61 groups、零失败/ignored、13 crate 架构和 37 组独立核验。实际 Worker 隔离试验后的完整原历史超过旧 64 KiB，下一次模型输入仍在原 8k 内；三段原仿真 Episode 及 SourceUnavailable→下一次受控模型输入分别重放。旧根不能自动升级，来源/期限/额度失败仍停止。首轮旧 Supervisor 超时 93 份、次轮旧 Worker 超时 102 份、采样失败 103 份现场保留；现有 SHA-256 依赖仅调整调试优化，保留断言、原校验、期限和次数，没有新依赖边。真实供应商完整 Context 任务、v2 Memory/试验后组合、经验聚合、训练、视频和硬件仍未验收，完整愿景保持未完成。详见 [本阶段完整审计](audit-0.9-learning-context-model-projection.md)。


真实 Supervisor→DeepSeek 首次 Context 运行已独立复核：6 次/60k 原调用，两份原 Context 进入下一次真实请求及接受响应；最高估计/报告输入为 4,289/5,536。原任务在第六次全局未知工具名处严格失败，候选、试验和正式执行均为零，完整记录保留。此为真实输入与拒绝证据，不是自主学习任务完成；下一步为显式版本的非执行错误恢复。见 [实际运行审计](audit-0.9-learning-context-model-projection.md)。


### 显式 v3 未知提案的非执行纠正

新增额外启用标记 --learning-proposal-recovery，旧 Context 标记及 v2 Root 保持严格未知名称拒绝。新版本只把有界未知名称作为非执行拒绝反馈，给出唯一当前工具/schema；原两次纠正机会、模型/候选/查询额度和期限不变，不映射别名或增加执行权限。实际 Worker 的受控三次/30k 模型、两次查询、零候选/试验/运动历史公开重放通过；原真实 v2 六次调用的失败继续保留。七阶段、2,391 tests/61 groups、13 crate 和 39 组独立核验通过，无新依赖/编译配置/控制路径变化；真实 v3 完整任务及余下愿景仍待独立验收。详见 [v3 纠正审计](audit-0.9-learning-context-model-projection.md)。


真实 v3 Flash 已触发拒绝/继续分支：8 次/80k 原调用、三份 Context 的真实后续输入关联通过。两次错误纠正后，第八次候选中的 heading_milliradians 900/-1100/1000 超出原 [-500,500]；第三次 schema 错误仍按原上限停止，候选/试验/正式执行/运动为零。证明真实错误恢复，不代表完整任务成功；原范围、次数和期限不变。详见 [真实 v3 运行审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：拒绝候选修订计数的实现验收

原 DeepSeek Pro 任务的 typed 候选被 body 范围规则正确拒绝，编号和额度已消耗但没有已接受候选；随后旧 Context 绑定错误导致任务失败。现只在既有适配器中核对已接受最高修订 ≤ reported revision ≤ 原候选额度，current 与来源仍独立表示接受事实。七阶段、2,393 tests/61 groups、13 crate 架构与 40 组独立复核通过；无依赖/控制/预算/范围变更。实际 Worker 受控后续消费通过，原 Pro 最后一份 Context 可只读投影但仍不可计作原模型已消费，原 CallerFailed 不变。本轮无新增 API；新真实任务、经验聚合、训练和实机仍是后续独立门槛。详见 [上下文审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：原生学习工具说明与真实容量限制

在既有适配器补充 Context、能力、参考、候选、试演和正式执行说明，保留名称/schema、原预算、控制路径和权限；不固定候选、不扩大范围。第二轮七阶段、2,394 tests/61 groups、13 crate 架构与 41 独立检查通过。首轮原生记录封存超时完整保留，两次原目标复跑和第二轮通过不等于确认其根因或原两秒封存成功。

修订计数修复后的首次真实 Pro 已核验 9 次/90k 与四 Context 延续，任务仍因时序/错误函数和最终 input 8,178 超限失败。新说明的独立对照为 8 次/80k，8 次均返回当次 offered 函数，首候选仍因必要时序失败；修订响应 input 8,008 超过原 8,000 被拒绝。四份原 Context 只前三份存在后续接受响应，完整消费声明继续拒绝；无已接受候选、试演或运动。说明送达不证明可靠规划改善，完整任务和经验迁移仍待完成。详见 [上下文审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-19：可逆上下文窗口 v7

新 v3 Root 明示窗口 v7，以有界字典与精确原文配置引用减少重复；原 journal、完整投影和原始文档保留。旧 v3/v6 继续原算法重放，新旧混用拒绝，原预算/期限/权限不变。原 input 8,008 失败请求的离线同输入表示从 25,242 减至 23,687 字节，不能追认旧任务成功。第二轮七阶段、2,397 tests/61 groups、13 crate 架构及 42 独立核验通过；首轮 Context 原准备约 13.5ms、交付到期约 441.6ms 的 74 份现场和两次原程序复跑保留，原 100ms 未延长，根因未确认。

新真实 Pro/v7 任务完成 11 次原调用/110k reservation，字典及 body 配置原值还原经核验，四 Context 有下一次接受响应。任务仍因越界候选、两次原非执行纠正和最后 input 8,147 超原 8,000 上限失败；最后一份已发送 Context 的下一响应被拒绝，完整消费声明仍拒绝。无试演或运动，完整学习与迁移不因此成立。详见 [上下文审计](audit-0.9-learning-context-model-projection.md)。


### 已实施：候选必要可行性拒绝反馈

在既有 Worker 增加有界纯数据反馈，报告原半径、每段必要 transit、总必要时间下界、原时长/cue 数/回家条件；原提交接纳和控制路径、timing 反馈、预算、schema 与权限保持不变。数学检查不是试演或执行授权，系统不替模型修复动作。第三轮七阶段、2,400 tests/61 groups、13 crate 架构及 43 独立核验通过；首轮中断和第二轮两项视觉失败保留，未改源码/期限，根因未确认。真实 Pro 新任务 10 次/100k，一份候选接纳，但第三次工具误用耗尽原纠正额度，零试演/正式执行/运动，任务失败。四 Context 的下一次接受关联通过；本次未触发新增拒绝数据，不能宣称真实模型利用该反馈。此实施不增加架构授权或预算，完整学习与迁移仍未完成。见 [详细审计](audit-0.9-learning-context-model-projection.md)。


后续同程序真实 Pro 任务确认首份新增拒绝反馈进入下一次接受响应和修订请求；修订修正第三段不足，但最后回家段又不足，仍拒绝。9 次/90k、8 接受响应/8 反馈，最后 input 8190 超过原 8000 被拒绝；四 Context 完整关联通过，无接纳候选/试演/运动。单独供应商诊断正确返回指定名称，不证明此前错名原因；无架构或预算变更。下一步处理重复反馈的有界表示并保留全部原始资料，不以本次反馈消费声称完整学习或迁移。见 [后续实证](audit-0.9-learning-context-model-projection.md)。


### 已实施：window v8 候选反馈原值表格

新 v3 Root 声明 v8，旧 v3/v6、v3/v7 按原版重放，plain v2 不变。重复 segment 字段使用可还原列式数据，完全一致的规则可引用较早原反馈；旧解析器改变数值字面量或未知格式时保留原文。没有依赖、控制、schema、预算、期限或权限变化。第五轮七阶段、2,405 tests/61 groups、13 crate 架构及 44 独立核验通过；原未知格式中断、浮点完整性问题、87 文件到期与 68 文件 v6 容量失败均保留，不追认为通过。

真实 Pro 新任务 12 次/120k，表格反馈进入下一次接受响应，随后修订候选被接纳，但试演请求因 input 8602 > 原 8000 在 Worker 前拒绝。四份 Context 有下一次接受关联，最后一份没有，完整消费仍拒绝；零试演/正式执行/运动，不能证明可靠学习或迁移。后续继续解决容量、参考深度及完整学习闭环；本实施不扩展既有架构许可。见 [v8 详细审计](audit-0.9-learning-context-model-projection.md)。


### 已验收基础：显式决策视图与历史证据切片

既有模型适配模块新增纯决策投影及 Context/digest/offset 绑定的至多 4,096-byte UTF-8 证据片；明确省略文档正文，保留完整原始类型字段、scope/time/version 和历史/无权限标记。完整投影逐字节兼容，来源可精确重组。七阶段、2,410 tests/61 groups、13 crate 架构及 45 独立核验通过，无新依赖边。原真实捕获离线由 10,519 缩至 6,405 bytes，不等于模型输入或任务通过。

这是既有接口内部的基础实现；模型分发、证据工具、查询计费、当前来源访问撤销与送达关联尚未接入，默认 v3/window-v8 不变。零新增供应商调用或执行，上一真实任务 input 8602 超限仍失败；后续集成必须显式版本化并守住原预算、权限及消费证据，不扩展既有架构许可。见 [基础验收审计](audit-0.9-learning-context-model-projection.md)。


### 已实施待完整验收：Worker 的有界证据读取

既有本地协议 version 4 增加 Context/source/digest/offset 绑定的 Evidence 读取，至多 4,096-byte UTF-8 payload，消耗原共享查询账本，普通有界 IO 重新核对当前来源。到期工作未真正完成前保留槽位，停止不等待 IO；原来源时间和权限不续期。没有增加依赖边。新增七项行为测试和真实 Worker 的三次 Context/48 次查询独立核验通过，无模型调用、候选或运动；模型工具和默认 v8 尚未改变。新入口的 MemoryReply 全部拒绝，当前 Memory 访问核验待接入。

完整回归尚未通过：两轮失败均保留，第二轮三项既有用例未过；补齐其余五个目标后为 2,414 passed/3 failed、61 groups。原程序单独复测通过不能替代整轮通过。关闭记录缺少 ingress_end 的原事实、StaleFeedback 和所有原资料保留；未放宽期限或预算。下一步修复收尾/时效问题，再推进当前访问及模型交付集成；这不是新增架构许可或学习成功证据。见 [实施与失败审计](audit-0.9-learning-context-model-projection.md)。


### 已验收：目标拒绝后的原动作记录与 EOF 分离

过期目标继续按原 100ms 拒绝，但已结算的 Sim 子动作现在先保留原包并回放核对，再返回明确的目标失败回执。原 Goal 错误、评估时间及可能的记录错误同时保留；进度 JSON 原文不经浮点重解析。Stop 和进程退出不冒充输入结束；完整恢复回放以真实 EOF 结束，另有 stdin 保持打开的停止测试保护不等待输入的行为。

最终第三轮通过七阶段、2,420 tests/61 groups、13 crate 架构及六项独立公共核验。前轮失败、浮点反例与严格检查失败均保留；未放宽时效、预算或权限，没有新增依赖边。当前模型窗口和工具不变，Memory 证据访问与模型工具/交付仍待完成；原自主任务不追认完成，无新供应商或真机验收。见 [完整证据及限制](audit-0.9-learning-context-model-projection.md)。


#### 2026-10-20：已实施当前 Memory 分段访问核验

在既有 Worker Evidence 普通 IO 边界内，以操作员原配置绑定仓库和范围，每段重新读取当前整档、核验全部原命中和来源及保留期限；旧记录删除、版本变化或来源不再可核验即拒绝整份旧文档。零命中也不能跳过当前仓库检查。保留原文与原时间，只附所选来源的点时证明，不刷新整份 Context 或授予持续租约/执行权。原查询账本、100ms/任务余量、有界槽和停止行为未改。无新 crate、依赖或边。

七阶段、2,425 tests/61 groups、13 crate 架构及独立公开接口核验通过；固定源码与原失败资料保留于 `tmp/learning-memory-evidence-qualification-2026-10-20-r1/`。实际 Worker 的 13 次查询证明来源撤回/恢复和公共 CAS 删除后的分段拒绝。模型 Evidence 工具、新会话版本和送达关联尚未接入；不能据此宣称原 v8 供应商任务成功、深度参考阅读、自主学习迁移、训练、视频或真机完成。


#### 2026-10-20：证据读取的适配器参数与回复绑定

已有协议的有限 selection 现在可作为 `read_evidence` 类型化工具声明，纯适配 API 把实际 Worker 读取结果与独立原任务、Context、精确窗口和费用记录关联；不重新打开来源、不授予权限或认证、不代替模型送达验证。旧学习 profiles 仍拒绝该工具，新会话/window 与实际 Supervisor 调度尚未启用，原 24 次模型/250k reservation/8k 输入及 48 次查询/100ms 限制不变。

七阶段、2,433 tests/61 groups、13 crate 架构通过；21 份历史及 21 份新实际读取回复经独立公开 SDK 核验。各三份涉及未配置 Memory 却有查询费用的旧 Context 继续被原门槛拒绝，该模型兼容缺口尚未解决。完整证据为 `tmp/model-evidence-reply-qualification-2026-10-20-r1/evidence-reply-acceptance.json`。没有新增依赖、Worker 控制代码、真实供应商调用、模型读取送达、学习/迁移或实机完成证明；下一步继续新版本模型路径与完整记录关联。


#### 2026-10-20：显式 v4 证据会话已接入，真实端到端仍受容量阻断

在已批准的适配器/普通 Supervisor 编排边界内，显式 `--learning-context --learning-proposal-recovery --learning-evidence` 现启用 v4 会话和 window-v10。最新 Context 提供历史决策与来源引用，完整原文留 journal；Evidence 使用既有 Worker 计费与当前来源核验，wire/pin 在反馈前保存。可逆元数据字典保留精确数字和选择字段，已有消费证明的旧切片/Memory 才转历史引用。新公开 SDK/只读 CLI 关联全部原结果和后续已接受模型输入；旧 profiles 不隐式升级。原预算、100ms、权限与依赖图不变。

最终七阶段、2,443 tests/61 groups、13 crate 架构，以及实际 Worker 48 查询、Memory 13 查询、公开受控 SDK/CLI 和旧历史兼容检查通过，证据见 `tmp/learning-evidence-v4-qualification-2026-10-20-r2/learning-evidence-v4-acceptance.json`。但实际 DeepSeek v10 两项独立任务仍在读取首段后，以 8,902/8,545 输入超出原 8,000 上限；后一项明确使用 512-byte Reference 分段。均无后续已接受消费、候选、试验或正式动作。v9 原七调用容量失败仍保留，不被新格式追认。辅助 runner 输出覆盖事故如实记载，原模型与 Worker 数据未变；详见 [完整审计](audit-0.9-learning-context-model-projection.md)。下一步须继续解决累计模型上下文容量，深入参考、自主学习闭环、迁移、训练、视频与真机仍未完成。


#### 2026-10-20：window-v11 已实施，局部分段送达经真实模型验证

显式 v4 的新会话使用 v11 消费账本和精确来源引用；旧 v9/v10 回放不变。旧已消费 Evidence 对用有限账本关联原范围/费用/摘要，最新待消费切片保留，原阅读/候选反思笔记继续提供；重复搜索正文必须与 Context 完整来源匹配才替换。原完整 journal、24/250k/8k、48 查询、100ms、权限、控制路径及依赖图不变。

最终七阶段、2,446 tests/61 groups、13 crate 架构和独立公开核验通过；原专项 fixture 重组错误与上一候选严格 Clippy 失败保留。真实 v11 任务有两段 Memory 来源共 1,024 bytes 进入后续已接受规范化响应；但 Reference 首段后仍以 8,607 > 8,000 拒绝，11 调用/110k、零候选/试验/动作。只读完整消费验证仍拒绝，完整外部全文深读、自主学习、迁移、训练、视频和实机均未完成。下一步处理原 Memory health 与访问租约标志的清晰区分、有界工作笔记和异常尾项保留。完整证据为 `tmp/learning-evidence-v4-qualification-2026-10-20-r4/learning-evidence-window11-acceptance.json`，详见 [审计](audit-0.9-learning-context-model-projection.md)。


#### 2026-10-20：v12 显式有界工作笔记与历史健康状态已接入

在既有非控制适配器中，模型可在原 Evidence/候选响应中给出不超过 1,024 UTF-8 bytes 的累积笔记，须精确覆盖已返回的最近 Evidence 查询；有效显式摘要才替代已覆盖的旧阅读说明，未知/无效格式及未识别读取仍保留原文。原来源、完整 journal、最新切片、语义未验证标志、原额度与权限不变，无新工具、协议字段、crate、依赖边或训练声明。退休 Memory 引用区分原 Available/Expired 等 health 与不授予持续租约，异常不成对尾项也保守保留；旧版本按原规则回放。

七阶段、2,453 tests/61 groups、13 crate 架构及独立公开核验通过，受控实际 Worker 历史验证了显式笔记退休及后续送达。但一项真实模型任务在三次当前未提供工具的提议后，按原两次纠正上限退出（8 调用/80k），没有 Evidence、有效累积笔记、候选或动作。不能以此次输入均低于 8k 追认容量已修复。下一步澄清当前工具集合与历史 expected_tools 的作用域，保留原失败和原预算。证据见 `tmp/learning-evidence-v4-qualification-2026-10-20-r5/learning-evidence-window12-acceptance.json` 与 [审计](audit-0.9-learning-context-model-projection.md)。完整参考、自主试演/正式完成、迁移、训练、视频和真机仍未完成。


#### 2026-10-20：v13 当前工具快照和历史纠错引用已验收

在既有模型适配器内，新 v4 请求在真实 Native tools/choice 设置之后追加一份本请求限定快照，绑定原定义摘要；历史纠错仅在紧随请求保留完整 schema，后续回合改为明确历史引用，原 journal 和两次纠正额度不变。笔记指导只提当前提供的函数并给出实际最近 Evidence query，不填应用虚构发现。没有扩大工具权限、预算或依赖边，旧 v9-v12 保持原回放。

七阶段、2,458 tests/61 groups、13 crate 架构及独立公开核验通过。一项新真实任务的十次提议均匹配当前工具集合和 Named choice，未再耗尽纠正额度；但 Reference 首 512 bytes 后仍以 8,514 > 8,000 拒绝，总计 10 调用/100k，未产生有效笔记、候选、试验或动作。不能把这一单次工具遵循结果当作完整学习成功。原最新 Context 仍占 6,024 serialized bytes，后续推进显式可核验的精简决策表示并保留原状态时效/版本/来源，不增加原预算。完整证据为 `tmp/learning-evidence-v4-qualification-2026-10-20-r6/learning-evidence-window13-acceptance.json` 及 [审计](audit-0.9-learning-context-model-projection.md)。完整阅读、自主闭环、迁移、训练、视频和实机继续实施。


### 2026-10-20：window-v14 精简决策视图与完整保留参考记录送达

显式 v4 新会话采用 v14：只向模型提供选定决策字段和可用来源引用，完整原 packet/source metadata 留存 journal。原 scope、状态、观测时间/版本/来源/有效期以及数字原始表示保留，省略项明确标识；未知格式保持 opaque，不提升新鲜度、权限或完整消费。代表 Context 从 5,282 降至 3,225 UTF-8 bytes。旧 v9–v13 按原版本回放，原 24 调用/250k 预留/8k 输入/2k 输出、48 查询、100ms 和两次纠正上限不变，无新增 crate、依赖边、工具或控制路径。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r7/` 七阶段全部 exit 0，2,462 tests/61 groups、零失败零忽略；879 编译输入/1,322 全输入及四份入口程序摘要核对。架构、实际 Worker 48 查询、Memory 13 查询、受控公开 SDK/只读 CLI、旧公开 API 和真实 v9–v13 历史冷回放通过。受控验证不算真实模型服从或物理任务成功。

一项新真实 DeepSeek 任务在 29.3 秒后 Supervisor exit 2，非超时：13 实际请求、13 已接受响应、13 确认反馈，130k reservation。Reference 原保留 JSON 共 1,866 bytes，四次读取覆盖 [0,512)、[512,1024)、[1024,1536)、[1536,1866)，均逐字节匹配独立原来源，且进入后续已接受规范化响应。该 JSON 的外部内容本来仅保留 1,600 bytes 且 truncated=true，所以只证明整个保留记录送达，不是外部全文深读、理解或学习。12 次精简视图出现均与原完整结果核对了选定状态和观测 lineage。

attempt 11 的 submit_dance_candidate 首 cue.arrive_ms=0，原 schema minimum=1，正确拒绝，executed=false、candidate_revision=0。candidates=1 是被收费的拒绝提议，不是有效候选；trials=0、motions=0、task_completed=false。attempt 12 刷新 Context 后以 Capacity 退出，未记录 attempt 13；原运行没有精确 Capacity 分支观测，不能虚构具体估算值或宣称是供应商报超限。全部已返回供应商输入最高 7,716。有效显式笔记为零，容量问题尚未解决。完整 all-outcome 送达核验继续因末 Context 无后续接受响应返回 Binding；四段较早 Reference 的逐项送达事实独立成立，不放宽公开验证门槛。

限定验收见 learning-evidence-window14-acceptance.json、actual-v14-verification.json、actual-v14-failure-diagnosis.json 与 final-source-verification.json。开发失败和旧真实失败原样保留。下一步处理有效候选的接口约束表达与拒绝后的有界上下文恢复，继续保留原预算；不预填候选或绕过安全校验。外部全文、真实笔记、自主试演/正式完成、未配置 Memory 正查询费用的既有 Context 兼容、学习迁移、训练、视频、真机和完整愿景仍未完成。


### 2026-10-20：window-v15 带原状态的历史纠错与有界投影校验元数据

显式 v4 新会话使用 v15。原真实纠错带有 status，旧 v13 规则只识别不带 status 的精确形状，导致该类旧完整 schema 留在历史。新规则只在后续完整确认回合之后，将已识别的旧 schema 转原 journal 引用，逐项保留原计费、phase、candidate_revision、task_completed 等 status，明确 current_status_verified=false。原 assistant 文字、候选参数和实际结果不摘要或删除；紧随纠错的完整定义、未知/扩展字段、错误身份及非 error 结果保持原文。所有历史失败继续按原版本重放。

新请求的重复投影校验明细用确定性摘要关联：公开闭合核验从完整原消息、原版本算法重建全部明细并校验摘要与投影消息；不是丢弃来源，也不降低后续接受响应、原 Scope/clock/费用/selection/精确字节绑定要求。显式笔记元数据和必要计数保留，投影不能证明资料语义、当前访问或执行权。当前候选提示的 arrive_ms 最小/最大值来自实际 Native tool schema，明确第一点也必须符合到达时间下界、heading 使用毫弧度；不提供应用预填候选。没有新增 crate、依赖边、工具、协议字段、Worker/控制源码或预算。

原 v14 已录制请求逐项精确回放，离线重建其下一请求 34,408 bytes，按原估算规则确实 Capacity；新版本同一后续请求为 30,501 bytes、7,631 estimated tokens，低于原 8,000 上限。所有非纠错消息与 v14 相同，原思考/阅读文字、参数和最新 Context 保留。不得以此离线复现声称供应商输入或真实恢复已通过。三项新行为测试加入全量；初次仅退休 schema 仍超限的失败、旧测试依赖完整 metadata list 的失败、默认并发适配器运行的九项期限/来源过期失败均保留。按既有逐项验证方式，原期限未改，209 项适配器测试全部通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r8/` 七阶段 exit 0、2,465 tests/61 groups、零失败零忽略；882 编译输入/1,325 全输入及四份入口程序核对。13 crate 架构和九项独立核验通过，覆盖实际 Worker 48 查询、Memory 13 查询、公开 SDK/只读 CLI，以及原真实 v9–v14 冷回放。v14 四段保留 Reference 的送达和末 Context 未消费的失败结论保持，未追认为整个旧任务成功。

一项新真实 DeepSeek v15 任务约 10.4 秒后 Supervisor exit 2，非超时：7 次模型调用/70k reservation、7 接受响应、6 确认反馈。第 7 响应 finish=stop、output_tokens=285，只含 809 字符文字及不完整 DSML 尾标记，没有原生工具调用，并非 2k 输出耗尽。应用没有从文字伪造函数调用，正确报告 model text cannot complete a dance task。公开送达核验通过的范围仅为 3 Context 和 1 Memory；Evidence=0、有效显式笔记=0、候选/试验/动作=0、task_completed=false。当前请求 Native ToolChoice=Auto，虽文字要求恰好一个工具，仍允许只返回文字；下一步检查并修复学习路径的原生必选工具约束，保留旧版本和原预算。此次没有触发历史候选纠错恢复场景，不能宣称真实容量问题已解决。

最终限定验收见 learning-evidence-window15-acceptance.json、actual-v15-verification.json、actual-v15-outcome-diagnosis.json、final-source-verification.json。另已定位检索固定只保留 1,600 bytes，而当前协议内容上限为 4,096 bytes；next-research-gap.json 保留确切源码摘要，尚未修改该部分。外部全文、真实笔记、独立试演与正式完成、既有未配置 Memory 正查询费用兼容、学习迁移、训练、视频、实机和完整愿景仍未完成。


### 2026-10-20：window-v16 原生必选工具已真实核验，重复阅读耗尽原预算

新显式 v4 使用 v16：多个当前工具时设置 Native ToolChoice::Required，单工具仍精确 Named；不从文字或 DSML 尾标记构造函数。模型缺少原生 ToolCall 时，本地 InvalidResponse，原响应先保存，原预留仍收费，不提交历史消息、call 或执行。旧 v15 对同一原文字响应的接受语义保持，旧 Supervisor 仍拒绝把文字当任务完成。新根的公开冷回放拒绝将该文字伪造为接受，也拒绝把 Required 降级成 Auto；旧 v9–v15 继续按原版本处理。并行、schema、身份、期限、8k/2k、24/250k、48 查询、100ms、两次纠正与执行边界不变，无新依赖、crate、边或 Worker/控制修改。

已检查锁定 Runifold 0.10.1 的 Chat encoder 将 Required 编为 JSON required；DeepSeek 官方接口文档说明 Required 与 Named 需关闭 thinking，现有配置正是 disabled。依据：https://api-docs.deepseek.com/api/create-chat-completion/ 。此源码与文档检查不是实际 HTTP 请求体捕获；没有据此虚构传输强制或认证证据。

三项新行为测试保留原 v15 stop/285-output-token/纯文字失败响应，验证新本地拒绝、原 10k reservation 不退款、原单工具 Named、旧多工具 Auto、新多工具 Required、完整失败记录零接受/零反馈冷重开，以及伪造接受和 Auto 降级拒绝。初次测试误用不存在的 Uncertain 名称而编译失败，改为原 UncertainResponse；失败日志保留，生产门槛未放宽。逐项运行 212 项适配器测试与严格检查通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r9/` 七阶段全部 exit 0、2,468 tests/61 groups、零失败零忽略；883 编译输入/1,326 全输入、13 crate 架构和四份入口程序核对。十项独立核验通过，含实际 Worker 48 查询、Memory 13 查询、公开受控 SDK/只读 CLI、旧公开 API 与真实 v9–v15 冷回放。原 v15 7 调用/6 反馈/纯文字退出保持失败；其 3 Context/1 Memory 的有限送达不被新规则撤销或追认为任务完成。

一项新真实 DeepSeek v16 任务约 40.9 秒后 Supervisor exit 2，非超时。24 请求/24 接受响应/24 确认反馈，原 reservation=240k；独立逐次检查每个响应恰好一个原生工具，全部属于当时集合，单工具 Named 均匹配。这是单项运行的事实，不是供应商普遍可靠性。

任务没有提交候选、试演或动作：18 次 read_evidence 始终选同一 Context 的同一 Reference/source SHA，按 [0,512)、[512,1024)、[1024,1536)、[1536,1878) 完整循环四次后，又读取前 1,024 bytes；原准备读取共 8,536 bytes，唯一保留记录仍只有 1,878 bytes。17 次读取有后续已接受响应，至少一次全保留记录的字节送达经独立原来源核验。但该记录内外部内容原本 truncated=true，不能算外部全文或学习；本次 Evidence 响应均无文字笔记，有效显式笔记为零。没有可观察的模型文字解释循环原因，不能将推测当作已确认根因。原 24 次模型上限正确终止，未重置预算或继续第 25 次调用。最高原供应商输入低于原 8k，没有重现候选纠错后的容量场景，不宣称总体容量问题已解决。

末次重复切片没有下一已接受响应，完整 all-outcome SDK/只读 CLI 因 Binding 拒绝，门槛未放宽；较早已完整送达保留记录的事实独立成立。最终候选/试验/动作=0、task_completed=false。限定验收见 learning-evidence-window16-acceptance.json、actual-v16-verification.json、native-tool-selection-verification.json、actual-v16-reading-loop-diagnosis.json 和 final-source-verification.json。下一步补足完整外部文档及可核对的阅读进度表达，避免把仍未取得的外部全文与已覆盖保留字节混为一谈；不伪造理解、笔记或候选。完整愿景、学习迁移、训练、视频和实机仍未完成。


### 2026-10-20：window-v17 完整有限文档与原字节进度，真实任务仍未完成

ReadOnlyResearch 新增 search_complete，只在原两候选仓库、65,536-byte HTTP 与 4,096-byte 内容上限内接纳完整读完的 UTF-8 文档。超过内容上限的候选跳过；无合适完整文档时明确失败，不把前缀改标完整。旧 search 仍按原 1,600-byte UTF-8 边界保留 excerpt。仅显式 Evidence Supervisor 选择完整模式，原 URL/DNS/TLS/重定向、搜索费用、任务期限及控制隔离不变。协议仅修改字段文档说明，没有 wire/容量变更、新依赖、crate 或依赖边。

新 v4 默认 window-v17：从原已保存 Prepared Reference 结果与原 Context 校验选择、完整来源摘要、scope/clock、查询 cause/费用窗口、原 source/manifest record、精确 UTF-8 区间。合并覆盖区间和重复量，保留缺口及原 truncated 标记；不是生成模型理解或授权。当前实际切片保持原文，旧 ledger 由可重算进度替代；未知/篡改的结果保留全部原消息并放弃派生结论。读取完整保留记录后才提供对应精确 retained_reference_text、原 URL 与 reference_id，避免旧片段退休又没有模型笔记时，只剩最后一段资料。未返回的正文不提前注入，已覆盖不等于理解、当前访问或实际完整消费。旧 v9–v16 按原表示回放。原 8k/2k、24/250k、48 查询、100ms、两次纠正及完整可信执行链不变。

三项新检索行为测试和七项新进度行为测试覆盖原 v16 实际请求全值兼容、缺口/重叠、唯一字节、后继拒绝与历史覆盖分离、原文只在完整覆盖后出现、未知/字节/摘要/scope/查询 cause/clock/期限/游标变更的 opaque 保留，以及原实际所有读取输入前缀仍符合原候选估算。原 v16 样本保持完整正文后请求 29,218 bytes、估算 7,307/8,000；这是离线样本，不证明所有新文档的供应商输入都合格。最终逐项 222 项适配器测试通过。开发中的 Optional SHA JSON 类型错误、局部编辑脚本匹配失败、严格 Clippy 的相近命名和测试分号问题均保留原日志，未放宽检查。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r10/`：七阶段 exit 0，2,478 tests/61 groups、零失败零忽略；886 编译输入/1,329 全输入、13 crate 架构、四入口程序核对。十一项独立核验通过，含实际 Worker、Memory、受控公开 SDK/只读 CLI 和真实 v9–v16 冷回放。原 v16 的 24 调用重复阅读和末切片未消费失败保持，不被新格式追认成功。

一项新真实 DeepSeek v17 任务约 41.9 秒后 Supervisor exit 2，非超时：23 请求/23 接受响应/23 确认反馈、原 reservation=230k，零候选/试验/动作。返回原生工具不等于都匹配当前 offer：逐项原选择记录保留在 actual-v17-capacity-reading-diagnosis.json；当前未提供的搜索提议仍由原拒绝路径处理，未执行或增权。

本次完整获取了 https://api.github.com/repos/dennisss/tansa/readme 的 3,701-byte 原正文，truncated=false，参考 JSON 共 4,039 bytes；内容摘要、原 Worker 文件与模型原搜索结果精确匹配。完整参考对象确实出现在第 6 个零基请求（attempt 06），其后模型响应接受，证明这一有限规范化送达；没有独立 HTTP 请求体捕获、理解或物理执行声明。

后续 16 次证据读取仍发生重叠及重读。唯一准备字节覆盖完整 4,039-byte 记录，但只有 3,836 个唯一字节有下个已接受模型响应；最后补齐尾段的结果已确认反馈，其下一请求尚未发布即 Capacity。最高已返回供应商 input=7,940，原日志没有未发布请求的精确估算，不虚构为供应商报超限。完成覆盖后应显示的原文因这次本地 gate 未进入已发布进度视图。原 model-call 余量没有重启或扩额，整体 SDK/只读 CLI 继续 Binding 拒绝，不能追认完整 Evidence 消费或学习成功。

实际每个进度视图已由独立脚本从原 Worker 选择、区间、正文重算核对；这些事实不解释模型为何回退或重读，没有模型文字就不宣称根因已知。限定验收见 learning-evidence-window17-acceptance.json、complete-reference-source-verification.json、actual-v17-verification.json、actual-v17-capacity-reading-diagnosis.json、final-source-verification.json。下一步减少重复读取元数据并给出明确未覆盖起点，必须继续保留完整参考原文、原始 journal、全部限制和安全边界；不改成只看进度计数或应用虚构摘要。学习迁移、训练、视频、实机及完整愿景仍未完成。


### 2026-10-20：window-v18 精确读取视图通过，真实候选因供应商输入容量被拒绝

新 Evidence 会话采用 window-v18：只对已经由原 Context、原选择与精确字节区间校验的 Prepared Reference 结果提供紧凑读取视图。保留原切片正文、selection、status、任务/会话/主体/时钟、查询 cause/次序/时间、原来源版本/记录时间/修订和摘要；完整响应与元数据仍保存在原 journal。进度增加 next_uncovered_offset，完整覆盖时为 null；未知字段或不一致结果保留全部原消息。完整覆盖后的原参考正文继续保留，不生成理解或授权。旧 v9–v17 精确回放行为不变，新视图修正实际投影消息摘要。公开送达核验仍先校验完整原始结果，再对照下一已接受请求的对应视图；缺少原来源或篡改正文继续拒绝。原预算、可信执行路径、crate、依赖边和协议容量均不变。

五项新增测试包括保留原 v17 实际请求与失败历史、精确原文/来源/时间、重复读取后的未覆盖位置、未知状态/manifest/变更字节保留，以及实际 Worker 配合受控模型的下一请求和公开 SDK 送达核验。原 v17 未发布下一请求的离线重建为 32,302 bytes；新视图为 31,284 bytes、估算 7,821/8,000，完整 3,701-byte 正文保持。这是离线样本，不是供应商真实 token 上限保证。最终 227 项适配器测试通过。开发编译/严格检查失败日志和锁定依赖缓存补取日志均保留，无新增依赖或检查放宽。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r11/` 七阶段全部通过，2,483 tests/61 groups、零失败零忽略；889 编译输入/1,332 全输入、13 crate 架构及四入口程序核对。十三项独立复核通过，含新紧凑读取的公开 SDK/只读 CLI、实际 Worker 与 Memory、旧公开 API 和真实 v9–v17 冷回放。受控模型记录明确不算实际供应商或物理学习。

一次新真实 DeepSeek 任务约 38.14 秒后 Supervisor exit 2，非超时：17 请求/17 响应、16 接受/16 确认反馈，原 reservation=170k。首次检索明确 Content 失败，第二次取得完整 3,701-byte README、4,039-byte 参考记录、truncated=false；原搜索结果、Worker 原文件及 request 07 的完整参考对象精确一致，其后响应接受。这一有限送达不等于理解或独立 HTTP 捕获。

本次 8 次 Evidence 读取从 0 连续到 4,039，重复字节为零。完整阅读进度与精确参考正文确实进入 request 16，最后返回的原生工具是引用匹配原来源的 6 段舞步候选；但供应商报告该请求 input=8,532，高于原 8,000，响应在本地 Capacity 检查被拒绝。此处是供应商响应后拒绝，不是 v17 的请求发布前 Capacity。原始候选没有被接受、校验可行性或交给 Worker；候选入库/试验/动作均为零。只有 3,584 个唯一 Evidence 字节有后继已接受响应，完整 all-outcome SDK/只读 CLI 继续 Binding 拒绝，未将原始候选或已发布请求冒充完成。

限定验收见 learning-evidence-window18-acceptance.json、reference-view-verification.json、actual-v18-verification.json、complete-reference-source-verification.json、actual-v18-capacity-reading-diagnosis.json 和 final-source-verification.json。下一步需要在保留完整资料、原始证据与原 8k 上限的前提下继续压缩重复上下文，验证真实供应商容量，再进入独立试演与反馈修订。该次顺序读取与原始候选是有限进展，不能宣称自主学习闭环、学习迁移、训练、视频、实机或完整愿景完成。


### 2026-10-20：window-v19 合并已被替代的 Context 引用；两种真实目标均未完成

新会话将已经被后续 Context 替代、并有后续已接受消息的历史 read_context 原生消息对合并成有界引用表。表中保留原 call_id/raw_arguments、原 turn、替代 turn 和原 wire SHA；投影证明保留原消息对与被合并表示的摘要。最新 Context、完整参考正文、最新实际读取切片、用户目标和不可变任务声明不变。未知元数据/结构/多种内容不作为可合并引用；未知 Evidence 仍保留全部原消息。新版本不授予访问、来源认证或执行权。应用运行说明精简为 1,400 UTF-8 bytes，原预算与全部执行约束保持，旧 v9–v18 按原表示冷重开。

五项新增行为测试覆盖原 v18 全历史摘要和实际请求全值重现、最新完整正文/切片逐消息不变、引用标识与原消息摘要、未知内容保留、实际 Worker/受控模型的 Context 送达与缺失来源拒绝，以及原任务/用户文本不变。原失败样本仅合并引用后为 25,480 bytes（原 26,704），不是供应商 token 保证。固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r12/` 七阶段通过，2,488 tests/61 groups、零失败零忽略；892 编译输入/1,335 全输入、13 crate 架构与四入口程序核对。十五项独立复核通过，包含新增 Context 引用表的公开 SDK/只读 CLI、实际 Worker/Memory 和真实 v9–v18 冷回放。开发中的 fixture 构造、缺失测试文件、枚举拼写及严格函数长度检查失败均保留；函数抽取后原门槛不变，无新增依赖、crate、依赖边或协议容量。

详细目标的一次真实 v19 任务约 33.17 秒、Supervisor exit 2，非超时：17 请求/响应、16 接受/反馈、170k reservation。仍完整取得 3,701-byte 原 README（参考 JSON 4,039 bytes、truncated=false），8 次连续读取、零重复。完整正文进入 request 16，但供应商 input=8,007，仍高于原 8,000，最后原生候选因 Capacity 拒绝。原始候选有 7 cues，还超过当时 schema 的 maxItems=6；该事实是离线字段对比，生产流程先因容量拒绝，没有执行候选参数校验、入库或试验。唯一有后继接受的 Evidence 字节为 3,584，完整 all-outcome SDK/CLI 继续 Binding 拒绝。本轮比原 v18 的 8,532 减少 525 tokens，但容量问题尚未解决。

另用同一固定源码和同一每任务限制运行一项独立的简短目标，将重复的应用自拟说明从 735 缩为 314 UTF-8 bytes；仍要求公开参考、完整 Reference、每读至多 512 bytes、当前身体/schema 限制、试演、真实反馈修订及仅正式执行通过版本。该任务有独立任务/会话/目录，未续跑上一失败任务，原始两份日志不覆盖。它约 49.47 秒、24 接受/24 反馈、240k reservation 后用尽原模型次数，没有搜索、外部 Reference、候选或动作。18 次 Evidence 查询读取 TaskOrigin/MemoryReply，发生重复读取；最高供应商 input=7,075，但未取得完整外部 Reference，不能据此宣称容量已恢复或任务变简单后成功。末次读取无下个接受响应，整体送达仍 Binding 拒绝。模型没有解释选择来源的原因，不能将推测当成已知根因。

两项独立任务合计 41 次供应商响应、410k 原 reservation，40 接受/40 反馈；两者候选入库/试验/动作均为零，未建立自主学习闭环。下一步同时处理剩余重复元数据和来源种类/任务阶段的明确表达；简短目标的失败说明产品仍依赖过于详细的应用提示，不能只追求长提示下的单次成功。原预算、安全边界和完整原文继续保留。证据见 learning-evidence-window19-acceptance.json、actual-v19-capacity-reading-diagnosis.json、context-ledger-verification.json、concise-goal-live/concise-goal-outcome-diagnosis.json 与 final-source-verification.json。完整愿景、迁移、训练、视频、更多身体与实机均未完成。


### 2026-10-20：window-v20 限定验证补记

当前来源状态与紧凑提示已实现，2,493 tests/61 groups 和17项独立检查通过，原预算与可信执行路径不变。同一简短目标的真实任务仍在24次调用后失败：一次公开检索 Content 失败，未取得 Reference，任务/Memory 来源查询及两个旧 Context 拒绝没有产生候选、试演或动作。附加核验脚本的旧 Context 假设单独修正，生产 SDK 与全部原记录不变；原协调器失败日志保留。来源提示正确不等于模型规划正确，完整参考后的容量与自主学习闭环仍未验收。详见 [window-v20 原始证据审计](audit-0.9-learning-context-model-projection.md) 和 r13 限定记录。


### 2026-10-20：window-v21 当前工具用途限定补记

当前工具说明从原始来源重算，新说明替换可被冷验证拒绝，原工具集合/schema、正文、预算与执行链不变。七阶段、2,499 tests/61 groups和18项独立检查通过。同一普通目标的真实任务仍失败：两次搜索Content失败，两片TaskOrigin送达；下一提议额外notes参数被拒绝，随后未发布请求即Capacity。限定查询送达SDK/CLI通过，但没有Reference、候选、试演或动作。需继续处理有界决策状态和笔记/参数边界；不能将会话接受、查询送达或协调器exit0当成任务成功。详见[原始来源审计](audit-0.9-learning-context-model-projection.md)及r14记录。


### 2026-10-20：window-v22 有界决策数据实施补记

新的 LearningEvidence 记录以最多八个最新命名结果槽位、原始 system/task、精确来源覆盖和当前 offer 组成决策数据，完整原日志保留；可逆字典在交付比较前还原，未知原文不改写。原工具/schema、Required/Named、provider 选项、预算、依赖边和执行权不变，旧 v9–v21 按原版本回放。r15 两处适配失败保留并修正；r16 七阶段、2,507 tests / 61 groups 与19项独立检查通过。

一轮真实普通目标仍失败：11 次模型响应、10 次确认反馈、110k 预留，三次 Content 搜索失败后第四次提议触及原研究限额，Supervisor exit 2。五个 Context 和一个 Memory 的交付通过 SDK/CLI 核验；无 Evidence read、Reference、候选、试演或动作。最高输入4,654 tokens；这不是完整 Reference 容量、规划或学习的完成证据。需继续对齐当前工具与真实研究剩余额度、处理额度拒绝反馈及公开参考查询语义。详见[原始来源审计](audit-0.9-learning-context-model-projection.md)与 r16 原始记录。


### 2026-10-20：原研究额度衔接实施补记

既有 Supervisor 以已验证 typed Context 的原 searches 用量收窄当前搜索提供项；实际预留仍由 Worker 再核准。预留原行/pin先保存，明确拒绝作为精确反馈而非丢弃待处理提议，未预留不启动公开检索。Evidence指引恢复历史字面查询与公开动作主题词区分。无新crate/依赖、window表示、provider选项、schema、Required/Named、预算或权限变化。r17七阶段、2,511 tests/61 groups、21项独立检查通过，旧v22失败保持原样。

真实任务的额度衔接已核验，但学习仍失败：三次动作主题查询均Content失败，额度为零后模型仅获提供取消工具并留下完整确认反馈；11次响应/11次反馈/110k预留，无第四次搜索。Context5/Memory1交付通过SDK/CLI，Reference、候选、试演、动作均零。需要继续提供可区分的真实检索失败事实及验证参考驱动试演/修订/正式结果，不能以取消或测试通过替代原目标。详见[原始来源审计](audit-0.9-learning-context-model-projection.md)及r17记录。


### 2026-10-20：有界检索失败诊断实施补记

新增model-adapter具名诊断接口，区分有限仓库候选页、传输/HTTP/容量、完整README保留失败；未知保留null，失败不含正文。原接口、两候选/65,536响应/4,096完整参考、原额度、schema、provider、window-v22与设备权不变。r18七阶段、2,519 tests/61 groups、23项独立核验及六阶段有限协调器通过；16个受控诊断案例不是真实HTTP证据。

真实任务仍失败，但三份诊断均送达下一次已接受输入：前两个候选页为空，第三次返回两项合法候选，其README客户端报告4,787/7,151字节，超出原完整保留上限。模型查询曾缩短为两词，额度用尽后仅获提供取消且完整反馈。11响应/11反馈/110k、Supervisor exit2无超时；Context5/Memory1交付核验通过，Reference、Evidence读取、动作候选、试演和动作均零。需继续澄清仓库/README检索范围并完成参考驱动闭环，不能以分类诊断或取消替代学习目标。详见[原始来源审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-20：已配置检索能力与实际完整参考读取补记

既有adapter新增无I/O的版本化仓库/README能力契约，向Evidence原始上下文提供准确范围、限定符和原上限，并保留原任务/用户字节；当前连接和执行权均未获验证/授予。公共接口、guide、实际输入独立比对通过，无新图边/schema/provider/window算法或额度变化。r19七阶段、2,522 tests/61 groups、25项独立核验和七阶段有限协调器通过。

真实第三次查询带in:readme并取得完整3,148字节正文，保留记录3,467字节且7次分片读完。随后5节点原始候选响应input=8,048超过8,000而拒绝，未编译、接纳、试演或动作。18响应/17接受/17反馈/180k，Supervisor exit2无超时。前3,072字节有后续接受，最后395字节没有，SDK/CLI拒绝全量送达。冷查全文只有一份；本地估算7,064与供应商8,048差984。需要压缩可还原包装并核校输入计数边界，不能用读完文件、原始候选或阈值上调代替成功。完整参考驱动学习及全愿景仍未完成；详见[来源审计](audit-0.9-learning-context-model-projection.md)。


### 2026-10-28 implementation checkpoint: reversible window-v23 envelopes

Within the approved existing model-adapter boundary, v23 wraps the unchanged v22 selection/view with exact reversible elision of known normalized tool-result headers. Extra metadata remains opaque; text, is_error, original proposal arguments, lineage and read coverage remain exact. Entry digests move from model text into the source-rederived manifest. No crate, dependency edge, vendor, device access, tool schema, original budget or control path changed. Four new behavioral tests and the r19 original capacity-refusal fixture pass; old v22 replay and rejection remain unchanged.

The fixed r20 source passed seven gates, 2,526 tests/61 groups, and 26 independent checks. Its initial live launch stopped before Worker/model/provider startup at research initialization; the failed coordinator is preserved. On 2026-10-28 the source and qualified Worker/Supervisor hashes still matched. Missing example programs were restored from exact qualified archives after separately preserving rebuilds and the pre-execution driver failure. One fresh task after a successful no-HTTP preflight produced 11 accepted responses/feedback and 110k reservation, then cancelled after three unsuccessful searches: two empty eligible pages and two complete README bodies over the original 4,096-byte bound. No reference, Evidence read, candidate, trial or motion resulted. Context5/Memory1 normalized delivery and all seven separate recovery verification stages passed; actual Supervisor exit2 and task_completed=false remain failures. Maximum reported input was4,699; full-reference decision capacity and reference-driven learning remain unaccepted. Source audit and r20/recovery records distinguish integration qualification, startup recovery, exact query delivery and actual outcome; full vision completion remains false.


### 2026-10-28 checkpoint: current query semantics, positive original Memory delivery

Window-v24 adds recorded current-function descriptions for the already configured GitHub/README research semantics and complete-literal Memory matching. v23 messages and source views are reused; schemas, tool eligibility, provider options, queries, original limits and authority are unchanged. Two new tests and all seven r21 gates pass: 2,528 tests/61 groups, 28 independent checks, including old v23 failure replay and exact controlled/native contract comparison. Independent build storage/debug settings do not enlarge runtime budgets or add a dependency edge.

The single real task queried exactly stopped-motion-v1, retrieved one original failed experience and delivered its full 3,994-byte normalized result to the next accepted input; selected Episode digest, principal/robot, foreign original task/session, failure/time/conditions remained intact. This proves historical query delivery, not learned skill or current truth. Three model-chosen searches used in:readme but all six bounded README alternatives exceeded original complete-document/response limits. The task cancelled: 11 accepted responses/feedback, 110k reservation, 30.388995s, Supervisor2, no timeout; Context5/Memory1 verified, no Reference/Evidence/candidate/trial/motion, max input6,256. Original coordinator failure from old auxiliary-description assertions is preserved. Separate repaired and downstream read-only checks pass without another provider task. Reference-driven creation/revision/learning/transfer and the full vision remain unaccepted.


### 2026-10-28 checkpoint: bounded observed-failure recovery advice

Within the approved existing research adapter, the additive pure ResearchFailure::recovery_guidance API separates suggested strategy from observations and original task eligibility. Smaller-repository syntax is offered only after observed README size rejection; N is model-selected repository KB, never a README-size/relevance guarantee. Policy enums preserve original queries, require a new charged/model-admitted attempt and grant no extra budget or execution authority. No legacy method, diagnostic/window/schema, resource bound, vendor or dependency edge changed. Four new tests, 2,532 workspace tests/61 groups, thirty independent checks and all eleven r22 coordinator stages passed.

One real task used the size advice in subsequent queries (size:<200, then size:<50); all three original advice results reached a following accepted input. Original README alternatives still exceeded complete-reference/response limits, and the task cancelled: 11 accepted responses/feedback, 110k reservation, 21.704915s, Supervisor2, no timeout. Context5/Memory1 delivery verified, no Reference/Evidence/candidate/trial/motion, max input6,322. This proves observable query adaptation and bounded refusal, not learning or task success. Full reference acquisition/capacity, feedback-driven creativity, experience transfer and the full vision remain unaccepted; larger-document support needs explicit bounded source/handle/reading/version design.


### 2026-10-28 checkpoint: separate complete-document owner/read interface

Within the approved existing research adapter, search_document returns a complete bounded owner rather than a larger legacy learning Reference. It uses the original one-page/two-candidate/fixed-host65,536-byte transport; metadata/handle identifies full provenance, bounded UTF8 windows remain local and bodies cannot be Serde snapshots. CallerMustBind/HistoricalUntrustedText/authority None is explicit. No task, schema, original budget,4,096 Reference or old v1 behavior is widened; new fetch failures have separate version2 diagnostics. Nine new tests, all seven gates,2,541 tests/61 groups,32 independent checks and four finite coordinator stages passed.

A separate public source QA with zero model/Worker tasks fetched16,226 complete bytes and reconstructed32 at-most512-byte windows exactly, matching a prior rejected body digest. Entire-source review identified a game-mod README with lexical overlaps, not a usable movement/dance reference; it was not activated or promoted. This is source transport/reading evidence only. Task source registration/access binding, relevance review/activation, bounded model reading and reference-driven candidate/trial/revision/formal execution remain unfinished, alongside the full learning/transfer/video/hardware vision.


### 2026-10-28: rejected-source preview integration (r25)

Evidence research now preserves complete oversized UTF-8 sources rejected by the original 4,096-byte Reference limit and returns at most512 bytes per original eligible candidate. The same charged one-page/two-candidate search is used; failed, partial or invalid-UTF8 bodies are excluded. Complete bytes stay in the private original-task archive, outside model/state snapshots. Task/session/principal, original reservation/model-call ordinal, candidate ordinal, original query/URL/time and whole-source identity are recorded; exclusive0600 files in0700 directories are cold-checked. Source storage is bounded by original searches times two candidates, with body and provenance files. Filesystem work runs outside the async executor and control process. The original deadline is checked before/after retention.

Previews explicitly remain incomplete historical untrusted text, without producer authentication, Reference activation, extra read permission or execution authority. Inspection may inform the next model-selected query; there is no automatic query rewrite, retry, relevance approval or fixed replacement reference. Public restore_complete checks original complete bytes/metadata/time only; it never refetches, authenticates provenance or renews access. The original4KiB Reference, window24,24calls/250k reservation,8k/2k model bounds,3 searches/48 queries, tool schemas and control/safety path remain unchanged. No new crate, dependency or architectural edge was introduced.

All seven gates passed: **2,549 tests /61 groups**,35 independent checks,11 repaired/resumed coordinator stages (the original coordinator stopped at an erroneous external JSON-order assertion and its failure is preserved). Controlled tests cover exact source/preview identity, original candidate order, no additional requests, unchanged small-reference success, invalid-order/deadline rejection, original storage capacity, no overwrite, symlink-directory refusal and archive tamper rejection. Previous source/failure records remain preserved.

The preceding r24 full run remains failed (2,548 passed/1 failed): the original command archive and physical causal replay show a completed child but304,978,542ns-old feedback rejected against the unchanged100,000,000ns goal limit. The named case then passed a single fresh reproduction; this r25 run is a separate complete qualification with unchanged source and limits, not relabelling r24. The wall-scheduling delay cause was not established.

Actual-run boundary: both README candidates declared238,045/443,825 bytes, beyond the unchanged65,536 response ceiling, so neither body was downloaded completely and no preview was produced. The sixth accepted model call requested Context; its Worker query was Prepared within the original100ms, but the Supervisor roundtrip expired before feedback delivery. The caller closed with pending feedback; whole normalized delivery is Binding/false and the readonly CLI exits2. One stopped-motion Memory record was exact in an earlier accepted input. The real preview path was therefore NOT exercised and no preview-delivery or learning success is claimed. Controlled archive/preview checks and the product-code qualification remain distinct. The external verifier repair compares complete JSON values without discarding fields; it changes no product source or policy.

One unchanged-goal real task ran for11.704735s: Supervisor exit2, attempts/accepted/feedback=6/6/5, reservation=60000, highest reported input=5757. Complete rejected sources archived=0; previews in following accepted normalized inputs=0. Reported candidates/trials/motions={'candidates': 0, 'trials': 0, 'motions': 0}; reported task completion=False. These are distinct from general relevance, model understanding, successful learning and full-vision acceptance. Full-document task read/activation, reference-driven candidate/trial/feedback revision/formal success, experience reuse/transfer, video/training/other bodies/hardware remain open. Evidence: tmp/learning-evidence-v4-qualification-2026-10-28-r25/rejected-source-preview-acceptance.json and actual-preview-verification.json.


### 2026-10-28: bounded original Context caller-expiry recovery (r27)

The explicit Evidence mode now records a version1 caller-delivery refusal when a valid Worker Prepared Context arrives outside the original100ms Supervisor roundtrip. Worker health remains Prepared; the exact original wire is retained. The model receives unavailable historical metadata with original scope/hash/charges and caller-observed elapsed time, without packet/source bodies or usable source handles. No independent clock/producer authentication, fresh observation, prepared delivery or execution authority is asserted. The old Context is cleared, one new separately charged Context read may be offered, and a second refusal forces cancellation. No automatic retry, refund, source-time renewal or session extension is added. Legacy modes keep their prior expiry behavior.

Public pure formatting and closed-history verification distinguish delivered refusal metadata from delivered prepared data. Elapsed time is bounded by original task duration and original Decision-to-ToolResult journal time; exact projection/source/charges and next accepted input remain required. A refused Context cannot serve as evidence-read basis; a new paid successful Context can. Original window24/tools,24calls/250k,8k/2k,3 searches/48 queries,4KiB Reference,64KiB separate source,512 preview and all control/safety paths remain unchanged. No new dependency/crate/architecture edge.

Seven gates passed: **2,556 tests /61 groups**,39 independent checks and13 finite coordinator stages. Seven new tests include actual Worker queries with controlled caller clocks, exact next-input/replay, legacy/session preservation, one-retry capacity, and negative rejected-source reads. External public SDK and readonly CLI accept recovery and reject the invalid read. The preceding six-call/five-feedback live task remains Binding/false; its original Prepared wire/bootstrap are exact regression fixtures, not repaired old history.

One unchanged-goal real model experiment included at most one deliberate150ms pause of the selected non-actuator Supervisor during first Context persistence. No Worker was signalled; original budgets, times and deadline stayed fixed. Actual result (separate from qualification): {"accepted": 14, "caller_refusals": [{"execution_authority": false, "following_accepted_input": true, "new_charged_context_query": 2, "next_tool": "read_context", "observed_roundtrip_nanos": 178042792, "original_model_turn": 0, "prepared_context_delivered": false, "query_ordinal": 1, "source_time_refreshed": false}], "candidate_admitted": false, "controlled_fault_injections": 1, "fault_exercised_caller_expiry": true, "feedback": 14, "final_capacity_refused": true, "final_local_input_estimate": 7315, "final_provider_input_reported": 8215, "highest_reported_input_tokens": 8215, "model_attempts": 15, "previews_with_next_accepted_input": 1, "raw_candidate_cues": 3, "real_model_received_refusal_and_queried_again": true, "reference_read_bytes_with_next_accepted_response": 2048, "reference_record_read_bytes": 2241, "reference_retained": true, "rejected_source_archives": 1, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "reservation": 150000, "retained_small_reference_semantically_accepted": false, "seconds": 36.228768, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"error": "Binding", "verified": false}}. A recorded refusal/new query proves that limited recovery behavior only, not unconstrained model understanding, reference relevance, a learned skill, physical success or the full vision.

Remaining work includes real reference-source relevance/admission, bounded large-document task reading, reference-driven candidate/trial/feedback revision/formal acceptance, experience reuse/transfer, video/training/other bodies and hardware. Evidence: tmp/learning-evidence-v4-qualification-2026-10-28-r27/context-delivery-acceptance.json, context-delivery-verification.json, actual-context-delivery-verification.json and final-source-verification.json.

The preceding r26 full run remains failed (2,555 passed/one failed): a cold Memory cancellation test failed before its target query, while creating an unrelated moving seed whose161,492,708ns-old feedback was correctly rejected by the original100,000,000ns goal limit. Only that cancellation test now seeds a real registered Task declaration Memory without motion and queries its literal tag; real Worker/cold source read/query charging/stop/zero-motion/unchanged-store assertions remain. World/movement/goal acceptance code and their tests are unchanged. The original failed source, cold replay, saved programs and logs remain pinned; the new seed has an independent public archive check.

Actual task limitation: the last native response proposed three cues but reported8,215 input tokens against the unchanged8,000 limit; local estimate was7,315 for29,257 normalized bytes. The response was rejected before candidate admission (no feedback for that turn), leaving15 attempts/14 accepted/14 feedback and150k reservation. The1,976-byte retained README (2,241-byte Reference record) describes a children art game and mentions art forms; complete manual text review did not accept it as movement instruction. This is a manual review, not a completed semantic gate; the Worker had retained it by byte/provenance rules. All2,241 record bytes were read via evidence slices, but only2,048 had a following accepted response; the last193-byte slice therefore lacks confirmed subsequent normalized consumption and whole normalized delivery stays Binding/false. The specific Context recovery and512-byte rejected-source preview were confirmed in earlier accepted inputs. No candidate, trial, motion, formal execution or learning success is claimed. Next work must reduce exact input overhead/improve estimation without raising limits and establish suitable source relevance before candidate creation.


### 2026-10-28: Exact shared metadata in bounded Evidence input (window25, r28)

Window25 adds reversible per-request hex-octet, literal metadata-string and Task identity tables over the unchanged window24 decision frame. It preserves exact original text, query spelling, Memory, arguments, source time, current offer, schemas and options. Unknown/reserved shapes or no net byte saving fall back to the old opaque frame. The decoder bounds tables (512 atoms/32 tasks), nesting and reconstructed size; invalid indexes, cycles, duplicate entries, altered policy/hash and noncanonical encodings are rejected. The original complete journal remains authoritative, and closed replay independently rederives the complete request. Old versions1–24 stay unchanged. No crate/dependency edge or domain/control/device implementation changed. Original8k/2k,24calls/250k,3search/48query,4KiB Reference,64KiB separate source and512-byte preview limits and token estimator remain unchanged.

All seven engineering gates passed:2,560 tests/61groups, zero failed/ignored;41 independent checks passed, including public SDK/CLI delivery and the exact original r27 refused request. That controlled original request decreases from29,257 to28,227 bytes with an exact inverse; this is not paired provider-token measurement. Compiled inputs:934; whole inputs:1377. The old8,215-token rejection, missing feedback, source and immutable snapshot remain failed/unchanged.

One real DeepSeek original-goal task only: {"accepted": 12, "caller_expiry_and_new_paid_query_verified": true, "cancelled_without_completion": true, "feedback": 12, "highest_reported_input_tokens": 6381, "model_attempts": 12, "near_8000_capacity_resolution_proved": false, "paired_provider_token_savings_measured": false, "previews_with_next_accepted_input": 3, "rejected_source_archives": 3, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "requests_with_shared_metadata": 9, "reservation": 120000, "retained_reference": false, "seconds": 26.299823, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"available_slices": 0, "contexts": 6, "memory_reads": 1, "reads": 0, "verified": true}}. The same single controlled Supervisor pause exercised caller expiry followed by a new paid Context; Worker was not signalled. All12 native responses were accepted and full normalized delivery cold-verified; three oversized source previews were confirmed in following accepted input. No within-limit complete Reference was obtained; after the original three searches the model cancelled. There is no admitted candidate, trial, movement, formal execution or learning-success evidence, and the shorter path does not prove the old near8k capacity problem solved.

The original post-run diagnostics checker failed because it compared dictionary references directly to decoded data. Its pinned source, failed coordinator and logs are preserved. Four separately named restored-frame checkers use the independently checked inverse; the remaining eight read-only stages passed without product changes or another provider task. This is recovered verification, not an originally all-green coordinator.

Reference relevance/activation, bounded large-document task reading, reference-derived creation/trial/feedback revision/formal success, experience reuse/transfer, video/training/other bodies and real hardware remain open. Evidence:tmp/learning-evidence-v4-qualification-2026-10-28-r28/shared-metadata-acceptance.json, shared-metadata-verification.json, prior-v24-verification.json, actual-v22-verification.json, recovered-verification.json and final-source-verification.json.


### 2026-10-29：原始目标观察、会话唤醒及资料读取实测（r33）

动作结算与目标验收分开：新任务在开始前以 origin v2 声明独立设备所有者观察；设备所有者在原始成功动作结算后实际重新采样，保留时间、版本、来源、有效期、原任务与子动作身份。目标日志保存独立观察编号及完整比较字段，回放仍须加入单独原始观察文件，并逐项重建比较。原动作反馈不改时间、不替换；原100ms门槛和新采样50ms有效期均保留；没有额外模型、查询或动作额度。旧 origin/progress v1 字节与验收规则保持，不能自动升级；新版便携进度归档携带完整观察来源。缺失、重复、外来、重新校验后更改的来源以及自身过期的新观察均拒绝。

会话空闲等待改为由原始输入和有界记忆完成队列的通知唤醒，仍从原队列取回结果；10ms后备轮询保留，动作控制tick不改。通知不是结果、预算或权限，原100ms过期和未完成IO额度保留规则不变。旧 r32 Context 实际耗时101,981,500ns的拒绝与246份原件、源码和四个程序保留，冷读确认仍为Expired。本轮保存的同名完整容量流程成功，Context=3,026,417ns；原始窄查询全文digest、确切历史记录、World来源因果回放及零读取者动作经公开SDK/只读CLI验证。此为不同运行的记录，不是配对性能测量，也不证明旧超时的具体阶段原因或硬实时保证。

七工程gate、依赖架构与协议生成检查通过；2,582 tests/61 groups，0失败/0忽略；50独立冷检查通过。编译输入947、全输入1390。原 r29 CLI启动失败、r30旧反馈过期、r31不支持版本旧断言、r32 Context超时及其原日志/来源/源码快照/精确程序均保留。r31版本测试修正为明确不支持的版本3，没有撤销旧版本兼容/禁止静默升级检查。

v5资料读取现在经过完整工程验收：独立保存的超大文档仍为未激活、不可信来源；任务内工具以已发现的handle、原搜索attempt/candidate、pin digest及有界字节窗口发起读取，每次消耗原模型/查询额度。Worker先登记原始100ms读预约，Supervisor在非控制IO路径冷读原文件，反馈及SDK回放要求确切原来源/字节/计费/下一次准入输入。4KiB Reference、64KiB完整独立文档、512-byte预览、24 calls/250k、8k/2k及48查询/3搜索均未扩大；读取不等于相关性、Reference激活、理解或学习。

仅一次真实DeepSeek任务：14.831022s，8次请求/响应/准入/反馈、80k预约，最高实际input=7,197。单次非执行器Supervisor停顿使首Context实际往返203,101,333ns，原拒绝进入随后准入输入，模型以新的付费查询2恢复；Worker未被暂停。1次原搜索保留16,226与25,005字节两份超大源及原pin/预览。第8次响应请求读取后者offset=512、maximum=512；原查询7在26,804,208ns取得[512,1024)原文并记录反馈，未激活Reference。随后本地Capacity使生成下一轮输入失败，没有第9次request/response；没有确切失败输入字节/token记录，不由上一轮7,197推断其数值。该512字节没有随后准入模型输入，全文及整体research normalized delivery均未证明；Context/Memory前缀送达已验证。候选、试演、动作、正式执行和学习成功均0，完整愿景未完成。

原只读协调器把research-read文件误纳入research搜索glob而失败，原脚本/pin/日志保持；首次恢复误覆盖旧辅助协调器触发pin拒绝，亦保留，并恢复其原字节。另名的限定搜索文件检查器及独立窗口逆变换检查器完成剩余10项只读核验，没有产品改动或第二次模型任务。下一步须从这份原始v5历史精确重建容量拒绝请求，保留原额度减少冗余表示，再完成资料适用性/激活、参考驱动候选/隔离试演/反馈修订/正式验收和经验效果；视频、训练、更多身体及实机仍独立未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r33/acceptance.json、qualification.json、independent-checks.json、new-goal-observation-verification.json、memory-capacity-wake-verification.json、actual-research-read-verification.json、recovered-verification-v33.json。


### 2026-10-29：资料阅读窗口 v26 实施，整体验收未通过（r34）

从 r33 原始8轮规范化请求/响应/工具回执精确重建未准入的下一轮输入：32,662 bytes / 8,166 estimated tokens，超过原8,000限制；这不是原任务第9次调用，也未新增预约。v26仅供明确声明的 v5 资料读取任务使用，旧1–25视图与v4根记录保持原算法。原预约以可逆字段及完整digest保留；已先送达的搜索诊断在随后付费原文读取后，可改为保留原journal digest、完整source metadata及attempt/candidate/pin的历史目录。当前原文字节保持，新增读取范围明确不表示理解、Reference激活或权限。未增加依赖、crate或控制路径；本轮仅11份模型适配层文件变更。

5项针对检查与实际Worker/受控模型回调检查通过。旧历史的受控v26下一输入为28,412 bytes / 7,103 estimated tokens；另13个受控窗口覆盖原25,005 bytes，最高7,606 estimated tokens，仍在原调用/预约/查询限额内。这些是未准入的离线表示检查，不是实际模型全文送达或学习证据；原r33仍为8次调用、未送达完整资料。

冻结950编译输入/1393全输入；构建、examples、schema生成、fmt、check、严格clippy及架构检查通过。完整61组测试为2,586通过、1失败、0忽略，故整体验收失败，未启动后续独立验收批次或真实API任务。失败为旧视觉流程 native_visual_live_ingress_controls_stop_owner_and_replay_original_history 的 WorldCandidate(Deadline)。9份原现场文件、完整失败日志、固定源码和四份精确入口程序保留；公开VisualAttemptArchive冷读确认原Rejected(Deadline)、原输出digest和无local-execution。原请求26,907,375ns、截止2,026,907,375ns、capture36,006,833ns、native completion78,455,542ns；capture至completion的42,448,709ns含其他工作，不能当作纯推理耗时。配置20ms native latency，但内部各阶段时间未记录，具体失败阶段与原因尚未证明，不扩大限制、不通过重试改写失败。下一步补齐原始阶段诊断并修复后重新冻结验证。完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r34/failed-checkpoint.json、qualification.json、original-failed-native-verification.json、original-failed-native-visual-sha256.json及final-source-verification.json。


### 2026-10-29：v26 阅读视图与视觉超时阶段通过工程核验，真实任务仍未完成（r35）

保留 r34 的原失败现场、固定源码、四份精确程序及全部3,469份原文件；公开协议冷读仍为原Rejected(Deadline)，不补写其内部时间或推断旧根因。现有Worker模型线程以私有类型记录Admission、AfterRetention、ManagedCompletion、NativeLatency、AfterDecode及原检查/调用区间，写入现有512-byte不可信诊断字段；不新增协议、依赖、crate、权限或控制等待。原20ms native latency与原请求期限保持。实际ONNX配受控读取延迟验证：模型调用外层原区间39,893,958ns超过20ms时保留16,384-byte完整输出与digest、拒绝World发布；独立冷读核对原区间/配置/期限/全部概率字节。该区间含模型管理和受控读取，不等于纯ONNX算子耗时；不证明旧随机延迟消除或普通宿主机具有硬实时保证。

七工程gate、架构与schema检查通过；2,588 tests/61 groups，0失败/0忽略；53独立冷检查通过。950编译输入/1393全输入冻结。v26明确仅用于v5任务；原r33全部3,903份文件保持。独立逆变换确认r33未准入输入8,166 estimated tokens，新受控视图7,103，原限额8,000；受控13窗口覆盖25,005 bytes，最高7,606。原r33仍只有8次调用、全文未送达，未续跑或新增原预约；受控表示检查不是模型理解或学习。

仅一次真实DeepSeek任务：26.41484s，14 requests/responses/accepted/feedback、140k预约、最高实际input7,235，无超时，Supervisor exit2/Capacity；没有attempt-14-request，确切未准入下一输入尚待重建。单次非执行器Supervisor停顿沿用原过期拒绝/新增付费Context恢复，Worker未被暂停。三次模型自主搜索后保留一份2,727-byte原文（3,029-byte Reference记录，无截断）；资料语义适用性与理解仍未证明。两次ReadEvidence使用错误32-byte来源摘要，原收费查询均SourceUnavailable；两份拒绝进入随后准入输入。第三次提案提供33个字节而被schema拒绝，没有对应evidence-14来源文件。独立核对当前原输入包含正确hex摘要，但current offer没有其完整原生数组；核验器不修正模型参数、不重查、不替换摘要。有效Reference读取片段0、候选/试演/动作/正式执行/学习成功0；没有read_research_document实际调用，此路径的空delivery成功不能当作全文送达。下一步从原记录重建此次Capacity并提供确切可复制的原生读取参数，再验证资料消费、适用性及参考驱动创作/修订/正式执行。

原只读协调器的query-contract检查仍断言窗口25而失败；第一次只读恢复的inspection同样断言25而失败。原脚本/pin/协调器/进度/失败日志均保留；另名v26检查器完成剩余8项只读核验，无产品改动或第二次模型任务。新增参数取证脚本最初错误期待不存在的worker_command_sent字段，原脚本及KeyError日志保留；另名v2依实际proposal_rejected、executed及独立来源文件核对通过，不编造该字段。完整愿景、真实资料学习、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r35/acceptance.json、native-deadline-stage-verification.json、research-window-v26-verification.json、original-r33-sdk-verification.json、actual-v22-verification.json、actual-native-selector-verification.json、recovered-verification-v35.json及final-source-verification.json。


### 2026-10-29：原生参考读取参数 v27，完整搜索文本与付费读取回执分别取证（r36）

从原 r35 14轮请求逐字重建未准入的下一输入：43,310 bytes / 10,829 estimated tokens，原限额8,000，未续跑任务或新增预约。主要增量是schema拒绝后历史Context恢复为包含源文档的完整包。v27仅用于新v5任务，沿用现有严格formatter把历史Context保留为原时间/版本/来源/有效期的元数据，原完整包留journal，并重建所选Message及完整来源digest；不把旧观察刷新或给予权限。当前offer提供原生read_evidence参数：原Context ID、index、确切32个整数摘要、经既有范围证明得到的下一未覆盖字节及512-byte上限。模型仍须自主提案；错误摘要/数组/窗口照旧拒绝，未自动修正或调用。最新Context拒绝或格式损坏时不退回旧prepared Context，未提供该工具时不提供读取参数。重新封装的摘要/Context/offset/上限替换仍被原journal重建拒绝。旧窗口1–26与v4保持原算法；不新增crate、依赖或控制路径。

旧r35历史的新受控表示30,489 bytes / 7,623 estimated tokens，原拒绝反馈保持，仍未预约/调用。实际Worker配受控source/model callback完成5个原收费窗口，完整2,142-byte测试Reference记录进入随后准入输入；公开SDK独立冷读及缺失/更改来源拒绝通过，这不是HTTP/真实模型理解或学习。七工程gate、架构与schema检查通过；2,593 tests/61 groups，0失败/0忽略；56独立冷核验通过。原r35全部4,085份文件及旧r33/r34记录、源码和精确程序不变。

仅一次真实DeepSeek任务：15.533248s，10 requests/responses/accepted/feedback、100k预约，最高实际input7,420；无超时，Supervisor exit2/Capacity。保留2,040-byte完整ChoreoMaster README（2,330-byte Reference记录，无截断）。独立对比原Worker文件、原search回执、字典逆变换后的frame及accepted响应，确认完整参考正文已随search进入原第8、9轮归一化模型输入；这不证明原始provider HTTP字节已另行记录、模型理解、资料语义适用性或学习。search成功包还包含rejected_source_inspection第五字段，未匹配旧四字段参考去重形状；下一输入重复数据需从原件继续重建，尚不将此推断为唯一Capacity原因。

第10次模型响应原样复制了当前offer的完整原生参数，Worker原查询Prepared并返回确切原文记录[0,512)，未改摘要、期限、预算或源文件，反馈已记录并准入。随后没有attempt-10-request；确切失败输入字节/token仍待重建。此最后付费读取片段无随后准入模型输入，公开整批付费读取delivery仍为Binding/false；不能因搜索正文已经送达而改写该拒绝，也不能把最后片段回执未送达说成模型完全没收到参考。取证字段original_roundtrip_ns为Worker completed-requested间隔，非Supervisor往返耗时。候选/试演/运动/正式执行/学习成功均0，没有read_research_document实际调用。完整愿景及视频/训练/更多身体/实机仍未完成。

15项顺序后续阶段全部结束，无新检查器失败或恢复重试，无第二次模型任务。下一步保持本次原任务及失败，重建首个有效读取后的Capacity，审查完整search/Context/reading-progress重复表示，并在后续任务中准确区分参考正文送达与特定读取通道的回执送达，再推进参考驱动候选、隔离试演、反馈修订、正式验收与经验效果。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r36/acceptance.json、native-selections-v27-verification.json、native-selector-model-verification.json、original-r35-sdk-verification.json、actual-native-selections-v27-verification.json、actual-first-literal-read-verification.json、actual-reference-text-delivery-verification.json及final-source-verification.json。


### 2026-10-29：v28 已送达替代来源目录与完整正文单份保留（r37）

原r36十轮请求逐一重建一致；首个有效付费读取后的未准入输入为33,091 bytes / 8,285 estimated tokens，原限额8,000，未续跑或新增预约。新v28仅用于新v5任务；不改变v4及旧窗口1–27算法、输入/输出/调用/查询/搜索额度、4KiB完整Reference或64KiB独立文档上限、原100ms期限及执行权限。首次搜索后的模型输入保留完整原search/preview数据；有随后完成的准入响应且后续原Context关联相同Reference和任务后，才把旧替代预览变为历史来源目录，保留原inspection digest、handle、attempt/candidate/pin、来源URL/原获取时间/长度及未激活/无权限声明。未知字段、外来任务或错误元数据身份不精简。全部原件留journal及原pin文件，目录不认证生产者、不自动读取或激活Reference。

部分读取期间完整主参考正文不变；只有既有严格阅读范围证明覆盖完整记录、且完整正文/URL/截断状态/Reference ID逐项一致，才把search中的第二份正文改为指向当前reading_progress完整正文的显式位置，保留一份全文与原元数据。所选Message、entry完整性、共享字典及封闭重放均从原件重建。原r36历史的新受控下一输入31,465 bytes / 7,867 estimated tokens；原首512 bytes后其余4个受控窗口覆盖2,330-byte同源记录，最高7,892估算，无新预约/API。此为未准入表示检查，不是旧任务模型消费或学习。

实际Worker配受控source/model callback同时验证首次search原文/inspection完整送达，以及5次原收费读取后在当前输入保留一份完整2,142-byte参考文本，8轮封闭记录和公开SDK冷读证明来源及随后准入输入；缺失/改变来源仍拒绝。新版本没有增加crate、依赖或控制路径。七工程gate、架构、schema检查通过；2,598 tests/61 groups，0失败/0忽略；59独立冷核验、16顺序后续阶段全部通过，无新验收检查器失败。原r36全部4,153份文件及旧r33/r34/r35记录、源码、精确程序保持。针对测试早期把完整read回执误当所选read-view作精确比较而失败，已按既有接口同时保留完整journal并比较经审查所选视图；另一受控fixture最初缺少由Supervisor补入的完整reference对象，原失败记录保留，修正为读取实际Worker保存的原Reference文件，不伪造来源或放宽产品验证。

仅一次真实DeepSeek任务：19.974975s，12 requests/responses/accepted/feedback、120k预约，最高实际input7,335；无超时，Supervisor exit2且明确取消而非完成。原三搜索结果为NoRetainableReadme、NoRetainableReadme、NoEligibleRepository；有界拒绝文档/预览仍为未激活来源，没有界内完整主Reference。模型未调用read_evidence或read_research_document，最后cancel_task明确task_completed=false；候选/试演/动作/正式执行/学习成功均0。Context/Memory等原结果的整批normalized delivery通过，空research-read delivery不表示文档全文消费。没有新Capacity错误，但本次没有实际走成功Reference目录/全文复用路径，不能据此声称真实近8k问题已完全解决。没有第二次模型任务或直到成功的重试。

下一步继续已批准的学习闭环：审查已完整保留文档的任务作用域阅读/适用性审查与Reference接入，以及真正参考驱动候选、隔离试演、反馈修订、正式验收与经验效果；不能把取消、已保存来源、候选编译或工程全绿当作学习完成。视频/训练/更多身体/实机及完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r37/acceptance.json、retained-reference-v28-verification.json、retained-reference-model-verification.json、original-r36-sdk-verification.json、actual-retained-reference-v28-verification.json、actual-v22-verification.json及final-source-verification.json。

## 2026-10-29 r38：明确区分资料片段选择与Reference激活

在既有非控制研究适配职责内新增 ResearchReferenceSelection，记录完整ResearchDocumentMetadata、精确ResearchDocumentSlice、版本1及选择身份。选择身份是对版本、完整来源元数据与片段的规范JSON做SHA-256；它不是旧候选接口的reference_id。任意内部片段保留offset/next_offset，不能标为文档前缀或完整文档。原4096-byte FetchedLearningReference限制、完整检索策略、工具profile、查询/模型预算、任务期限、安全与控制路径不变。

创建/恢复选择不发生IO、不预留查询、不证明此前付费读取已送达模型、不判定动作相关性、不授予当前任务权限。source仍为CallerMustBind/None；后续调用方必须用原任务私有pin核对作用域、原账本预留工作并保存原文，再通过独立明确的Reference接入与候选验证。新接口尚未接入生产模型工具或自动激活路径，不能用这一基础契约宣称学习闭环完成。没有新crate、供应商或依赖边。

## 2026-10-29 r41：显式v6选择链路与后续适用性缺口

既有crate内接通select_research_reference（原LearningResearchRead六字段）。Supervisor重新打开完整私有原文并核对原任务/会话/主体pin、handle与完整摘要；原账本收费查询在文件IO之前完成，owner仅在匹配的最后查询及原期限内接纳SelectedLearningReference（局部协议v6）。保留完整来源、所选范围/字节、内容digest和独立selection_id。digest严格对应所选UTF-8原文字节；selection_id绑定完整来源元数据、所选请求与内容，二者不能混用。新类型不把内部片段称作完整文档或前缀。旧FetchedLearningReference及其4KiB限制、v1-v5模式、原预算与控制链保持。没有新crate、供应商或依赖边。

新模式需--learning-reference-selection和全部既有父选项，完整配置上限明确为15参数；旧模式保持各自上限。候选仍需独立验证、隔离试演、正式执行与反馈，源读取和选择不授予执行权限、不证明语义理解。公开SDK/只读CLI可独立核对原查询、任务pin、完整原文、owner原回执及随后准入模型输入；不认证来源或证明HTTP原字节、当前访问和物理事实。

受控模型/来源配真实Worker的拒绝后再收费选择、候选、隔离试演、正式执行与六Episode重开已验证；真实模型自主成功仍未验证。当前搜索遇到4KiB内完整参考时仍自动保留并进入Candidate阶段。本次真实文本是版权合约简介，不能提供动作教学；进入该阶段后当前offer没有重新选择和取消选项。下一步需明确资料适用性审查及不适用后的重选/取消生命周期，保持旧记录与原预算，不以已取回字节或强迫产出候选替代学习。


### 2026-10-29 r42：参考适用性审查与取消生命周期

新增明确v7审查模式：完整取回的资料保持未激活，模型可读原文、重选、搜索或取消；只有显式review_research_reference提交原选择、原文字面引文、动作想法和身体适配说明，独立核对完整来源/pin及原收费查询后才可保留Reference。字面引文校验不认证语义适用性或理解。旧v6选择/旧模式、原8k输入及其他预算、期限和安全链保持，无新crate或依赖边。

七工程检查、架构/schema及2,623项测试通过；受控模型配真实Worker的审查拒绝/再次收费审查/候选/隔离试演/正式执行和六份Episode冷核验通过。一次真实DeepSeek任务成功读取1,024字节原文后遇到下一输入Capacity，7次调用、70k记录预约，未提交审查、候选或动作。最后读取回执无随后准入模型输入，公开SDK及只读CLI严格拒绝整批研究读取delivery（Binding）。真实学习及完整愿景仍未完成。详见模型投影审计r42和tmp/learning-evidence-v4-qualification-2026-10-29-r42/acceptance.json。


### 2026-10-29 r43：已付费读取关联的来源目录 v29

从原r42七轮逐字重建失败输入：35,654 bytes / 8,914 estimated tokens，超过原8,000限额。新v29仅用于新v7审查任务；完整搜索已送达、后续原任务的实际付费读取匹配同源metadata/handle/attempt/candidate/pin后，才将历史预览和诊断转为带原摘要的未激活来源目录。完整原件保留，当前读取正文不变；旧窗口1–28保持原算法，原来源时间、预算、工具schema和安全链不变。该旧输入的新离线视图为31,612 bytes / 7,903 estimated tokens，不是恢复原失败任务或理解证明。

全部七工程检查、架构/schema及2,628项测试通过。一次真实DeepSeek任务61.331236s、24次调用/240k记录预约、最大输入估算7,746；没有Capacity或超时，但反复读取后耗尽原调用次数，审查/候选/试演/动作均0。15次有效读取中14份回执逐字进入随后准入模型输入，其中2,826-byte来源已覆盖全文；最后读取没有后续接收，整批delivery仍严格Binding。真实学习和完整愿景仍未完成。下一步完善有界文档阅读进度及适用性决策，保留失败，不扩大预算或追加调用覆盖结果。见模型投影审计r43和tmp/learning-evidence-v4-qualification-2026-10-29-r43/acceptance.json。


### 2026-10-29 r44：有界原文阅读进度 v30

新v7任务使用窗口30，合并来源字节范围，区分当前可用文字和此前已接纳响应所对应的送达范围，保留最近检查文档最多4096字节的确切UTF-8连续片段。完整覆盖需核对整份内容摘要，覆盖不表示理解或激活Reference。当前读取可从同一文字与来源目录无损恢复；原窗口1–29不变。旧r43的24份输入逐字重建，25份受控视图最高7,749估算tokens，保持原8,000上限；未恢复原任务。

七工程检查、架构/schema及2,635项测试通过；公开SDK独立核对实际Worker三份收费查询及其随后接纳输入，受控试演/正式执行六Episode继续冷核验通过。一次真实DeepSeek任务返回审查提案，但其报告输入8,287超过原8,000上限，响应拒绝；引文也不在提案所选窗口中。没有参考激活、候选或动作。下一步处理用量余量和精确审查选择参数，保留失败与原约束；真实学习及完整愿景仍未完成。见模型投影审计r44及tmp/learning-evidence-v4-qualification-2026-10-29-r44/acceptance.json。


### 2026-10-29 r45：精确保留片段审查参数 v31 与简明指导

新v7根使用window31。仅在当前提供review_research_reference、且原任务/来源/收费读取与保留文字有效时，在当前offer给出可复制到selection的完整retained_reference_selection；它覆盖确切保留片段，不代表调用、认证、适用性或权限。旧1–30窗口保持。原任务与用户文字不变，重复指导上下文从4,932缩至3,166 bytes；原r44失败的纯新表示为30,183 bytes/7,547估算tokens，原8k估算/报告上限保持，原8,287报告仍拒绝。

七工程检查、架构/schema及2,639项测试通过。一次真实任务24.479241s、12次接纳/120k记录预约，三次搜索未保留资料，随后取消；一次Context caller超时被拒绝并以新收费Context恢复。未读取资料、未提供新选择模板、无审查/候选/舞蹈执行。本次不证明近8k报告余量或真实模板路径已通过。下一步改进资料搜索决策并验证审查/创作闭环；完整愿景仍未完成。见模型投影审计r45及tmp/learning-evidence-v4-qualification-2026-10-29-r45/acceptance.json。


### 2026-10-29 r46：原始观察驱动的搜索决策 v32

新v7根使用window32，旧1–31窗口保持。仅当前提供search_references时，给出原Memory请求、原公共查询、精确子串关系及有限页面/候选结果的可重建决策数据；这些是提示，不自动改写、重试、挑选仓库或增加权限。未知/畸形最新结果不回退到更早失败，未知声明字节保持未知；已有候选资料时提示检查、阅读和审查，不把旧4KiB失败当成没有资料。原8k输入、搜索/调用/期限及控制安全路径不变，无新crate或依赖。旧r45十二轮逐字重建，受控新视图最高5,680估算tokens，未恢复原任务。

七工程检查、架构/schema及2,643项测试通过；公开SDK核对三次受控收费读取、受控审查及六Episode冷重开通过。一次真实DeepSeek任务17.962518s、11次接纳/110k记录预约、最高估算5,550/报告5,397；三次搜索均零条，随后取消，无资料/审查/候选/试演/动作。虽已送达新提示，查询仍混入缩短的历史词和身体约束，不能宣称搜索策略改善、真实模板路径、近8k报告余量或学习成功。下一步处理搜索词与实际检索字段选择，再验真参考驱动创作/试演/修订/正式执行及跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r46及tmp/learning-evidence-v4-qualification-2026-10-29-r46/acceptance.json。


### 2026-10-29 r47：原查询字段与关键词交集 v33

新v7根使用window33，旧1–32窗口保持原算法。仅当前提供search_references、最新诊断可识别且没有待检查候选资料时，给出最多三次原搜索的字段和简单关键词交集关系。仅识别ASCII字母数字及明确in:readme/in:name,description选择；引号、连字符、布尔操作、其他限定符和非ASCII文本保持opaque，既不拒绝也不改写原查询。只有原报告total_count=0、incomplete_results=false且HTTP200完整取回的页面支持零结果比较；字段相同并增加正向词的严格扩展标出原尝试号，不据此断言当前网络或全球无资料。无自动重试、新工具、预算、权限、crate或依赖边。

七工程检查、架构/schema及2,648项测试/61组通过。旧r46十一轮逐字重建，受控新视图最高5,801估算tokens。独立SDK核对受控收费读取/审查和六份试演/正式Episode冷重开通过。一次真实DeepSeek任务28.207959s，12请求/响应、11接纳决策/回执、120k记录预约。第三次查询dance choreography in:readme取回两份完整候选README（7,266与5,835 bytes），首份读取4,096 bytes；下一请求估算7,725但供应商报告8,166，超过原8,000，响应拒绝，所提第二次读取未执行。该原文进入下一请求但无随后接纳响应，整批delivery仍严格Binding；无审查、候选或动作。资料取回不证明适用性、理解或学习。下一步解决原文阅读后的报告输入余量，再验证精确审查、创作/试演/修订/正式执行与跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r47及tmp/learning-evidence-v4-qualification-2026-10-29-r47/acceptance.json。


### 2026-10-29 r48：完整原文独立消息 v34

新v7根使用window34，旧1–33窗口保持原算法。实际收费资料读取形成有效阅读进度后，把保留片段的全部确切UTF-8字节放入独立的有界User资料消息（最多4,096 bytes）；frame以明确索引指向它，仍标记历史/不可信/无执行权限。重复document handle复用原有十六进制字典，slot用原turn定位同一原call_id；恢复后必须通过旧frame摘要及规范重编码逐值核对。原文、记忆、身体能力、时间、来源和原工具schema均保留。消费核验先恢复并移除该资料消息，再执行原核验，避免把资料内的JSON当作另一份上下文。无新工具、权限、crate或依赖，原8k输入及其它限额不变。

七工程检查、架构/schema及2,651项测试/61组通过，受控SDK三次收费读取与六Episode冷重开继续通过。旧r47十二份输入逐字重建，原失败输入的新表示为30,731 bytes/7,683估算tokens（旧30,898/7,725）；8,166报告与原拒绝保持，离线变化不证明真实报告余量。一次真实DeepSeek任务29.236008s、12请求/响应、11接纳决策/回执、120k记录预约，取回四份完整候选；实际读取vision-demos的4,096 bytes进入独立消息。下一响应报告8,139>8,000，读取提案拒绝、无第二次读取执行；SDK/只读CLI整批delivery仍Binding。无审查/候选/试演/动作，资料适用性与学习未证实。下一步联动有界读取窗口、源文字保留和实际输入余量，保持每次当前读取完整送达及旧拒绝，不抬限或追加调用覆盖失败。创作/修订/正式执行、跨任务效果、视频、训练、多身体与实机仍在完整愿景内；目标未完成。见模型投影审计r48及tmp/learning-evidence-v4-qualification-2026-10-29-r48/acceptance.json。


### 2026-10-29 r49：当前读取与保留窗口联动 v35

新v7根使用window35，旧1–34窗口保持原算法。当前研究读取schema/实际接纳/闭合历史校验统一限制每次1,024 bytes；全局协议和旧任务仍可读4,096 bytes。新任务保留最多2,048 bytes连续原文，并要求当前完整读取全部包含在内，不能为省空间截断当前回执；较早文字在原日志和此前送达范围中区分保留。当前审查selection覆盖实际保留片段，审查工具原4KiB上限保持。超大读取提案在派发前变成非执行更正，模型/查询/时间/8k输入等原预算不增加；schema修改后重新封摘要仍不能放宽上限。

七工程检查、架构/schema及2,656项测试/61组通过。独立SDK确认两次受控模型决定中的超大读取没有付费研究查询，真实Worker无读取预约；受控三次合法读取的全部字节分别进入后续接纳输入，当前2,048-byte片段可审查，六Episode继续冷重开。一次真实DeepSeek任务19.547479s、9请求/响应、8接纳决策/回执、90k记录预约。模型按1,024-byte新上限请求，但两次填错source_attempt及pin_sha256，均SourceUnavailable；两次均未获得可用读取片段，保留窗口未实测。下一响应报告8,015>原8,000，第三次读取未派发。无审查/候选/试演/动作，完整愿景与学习未完成。下一步简化模型的来源接口，让可信程序按任务内资源标识解析和校验来源元数据，不再要求模型手动组装来源编号/校验值；保留全部失败和原限额，再验证真实参考驱动创作/修订/正式执行及跨任务效果、视频、训练、多身体和实机。见模型投影审计r49及tmp/learning-evidence-v4-qualification-2026-10-29-r49/acceptance.json。


### 2026-10-29 r50 — task-local source-handle resolution

New v7 tasks use window36. The model selects only `document_handle`, `offset`
and `maximum_bytes` for research reads and review selections. The non-control
model adapter resolves original search attempt, candidate and pin digest from
at most six original task-bound search previews. Unknown handles and extra
private provenance fields are rejected before an owner query. The original
pin/document reopening, typed domain contracts, paid query ledger and owner
checks still apply. This resolution authenticates neither web text nor its
meaning. Original native model responses retain their three fields; derived
historical arguments and source-pair hashes are explicitly marked as a
resolution projection. A missing/refused newest Context does not fall back to
an older source scope. Versions1–35 remain reconstructible.

The original r49 nine model inputs reconstruct exactly, including its invented
source/pin values and8015-token refusal. The new pre-read comparison binds the
selected handle to original search5 and the original pin, without resuming the
old task. Controlled tests bind three1024-byte paid reads to subsequent accepted
inputs, retain2048 exact bytes from a2680-byte source and reject oversized reads
before owner research IO. A separate controlled three-field review is resolved
to the original typed source, checks literal quote membership, and proceeds
through isolated trial and formal simulation; its six original Episodes are
independently reopened. These controlled runs are not real-model learning.

Qualification: 2659 tests in 61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture graph and protocol
schema checks pass. The992 compiled inputs and1435 frozen files, four live and
saved entry programs, previous r48/r49 records and this task's originals are
separately pinned in `tmp/learning-evidence-v4-qualification-2026-10-29-r50/`.

Exactly one new real DeepSeek task ran: 24 model requests,
24 accepted decisions,
240000 recorded reserved tokens,
17 paid research reads and17 available slices;
0 reference-retained outcomes and0 formal-verified outcomes.
The process returned2 after51.976199s
(timeout=False). General closed-history verification passes;
source-read association is recorded as
`{"delivered_available_slices":17,"reads":17,"verified":true}`
and public CLI replay returned0.
The complete real-model outcome, source hashes and all refusals remain in
`actual-source-handles-verification.json`; successful provenance is not a
claim of useful-source understanding, cross-task learning or full completion.

Original1024 read/2048 retained-byte limits,8000 input-token admission,
24 model-call limit and250000 token reservation ceiling remain. No new crate,
dependency edge, video/training backend, body, device authority or physical
hardware acceptance is introduced. The full vision goal remains active.

The r50 real-task diagnosis is narrower than overall task success:17 paid slices
are independently bound to17 subsequent accepted model inputs; the highest
reported input was7072/8000, with no input-capacity refusal. The task consumed
all24 calls/240000 recorded reservations after repeated reads. Its final review
omitted `movement_idea` and `body_adaptation` and added top-level `offset` and
`maximum_bytes`; it was recorded as an unexecuted schema rejection before any
reference-query reservation. Its purported quote was also absent from the
complete original source, while the actual2048-byte current source message
exactly matched the chosen native range. This latter comparison is an offline
diagnosis, not the cause asserted by the original schema gate. No actual
reference activation, candidate, trial or formal execution occurred. The next
work is bounded review-decision/proposal generation from the delivered source,
without repairing the old malformed response or continuing its exhausted task.
The first offline verifier wrongly treated a new Context protobuf as an
Episode; the original Encoding failure is retained. Its v2 selects the six
original trial/formal cue Episodes explicitly and passes; no task was rerun.


### 2026-10-29 r52 — explicit provider strict-tool encoding

New v7 tasks use window37. Inspection of the installed Runifold0.10.1 codec
showed that a strict declaration in the original domain schema did not set a
ToolSpec provider metadata flag; that path encoded function `strict:false`.
New requests explicitly set the selected provider's strict flag. DeepSeek uses
its documented `https://api.deepseek.com/beta/` endpoint; OpenAI retains its
Responses endpoint. The adapter uses the same original provider credential,
HTTPS-only/no-redirect/no-retry transport and task budgets. Missing strict
transport or provider rejection never falls back to non-strict requests.
The provider contract is reconstructed from original roots during closed
history verification; changed endpoint/strict flags or wire schemas are refused.

DeepSeek's strict subset does not support string minLength/maxLength or array
minItems/maxItems. These four keywords are omitted only from its wire-schema
view. The original global/local schemas, typed argument parser, source/pin and
quote checks, candidate bounds, owner safety and budgets remain enforced.
This does not claim the provider enforces omitted bounds, semantic relevance,
source truth or physical success. Provider/schema reference:
[DeepSeek tool calls](https://api-docs.deepseek.com/guides/tool_calls/), observed
2026-10-29. No new crate, vendor dependency, dependency edge or execution
permission was introduced. Versions1–36 retain their original representations.

Controlled native HTTP captures verify `/beta/chat/completions`, strict flags
on every offered function, a200 response and a400 error without lax fallback.
All24 original r50 inputs, seventeen original paid-read outcomes and the final
malformed review remain immutable. Offline reconstruction adds no API call or
reservation and does not repair that proposal. An initial r51 precheck caught
a missing default-selector update: private strict tests passed, but the default
v7 constructor still selected36. Its partial qualification was intentionally
stopped for that verified wiring defect; all four known owned processes were
confirmed terminal. Original partial logs and source are preserved. The r52
production default now selects37, and the tests assert that default directly.

Qualification: 2664 tests/61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture and schema gates pass.
The995 compiled inputs and1438 frozen files, four entry programs and original
r48–r51 checkpoints are pinned independently in
`tmp/learning-evidence-v4-qualification-2026-10-29-r52/`.

One real DeepSeek task was attempted after qualification: 16
recorded requests, 16 native responses,
16 accepted decisions and
160000 recorded reservations. It produced 8
paid research reads/8 available slices; highest reported input
was7385. Process exit=2,
elapsed=37.269473s, timeout=False.
All normalized requests declare strict Beta encoding. Observed native calls
contain their required top-level fields without extra fields:
`True`
(None means there was no native tool response, not a success).
General public SDK history verification passes; source-read association is
`{"delivered_available_slices":8,"reads":8,"verified":true}`,
reference association is
`{"paid_selections":1,"retained":1,"verified":true}`,
and public CLI replay returns2.
The actual outcome is separate from the controlled HTTP tests; provider
availability, task completion, useful-source understanding and learning are not
inferred from an encoded strict flag. Full-vision completion remains unproven.

The next work follows the actual provider/task outcome: resolve any strict API
compatibility failure or continue bounded useful-source review, creation,
trial/revision/formal simulation and cross-task effects. Video, training,
additional bodies and physical hardware remain separate required work.

The real strict-mode task confirms all16 native responses have the required
fields without extras. Eight paid source slices and one paid quote-bound
reference commitment independently verify. The task then fails before model
request17 is recorded: Candidate-phase `read_evidence` selector construction
tries to decode the relocated/packed literal-source frame without restoring it,
so shared-frame integrity refuses the request. This is a renderer/frontier
failure, not an input-token refusal or completed candidate. Full-context public
CLI replay refuses Binding because the final captured Context has no next
accepted model input; the separate read/reference associations still pass.

A scratch-only source probe exactly reconstructs all16 original requests and
reproduces InvalidResponse. Restoring the literal-source representation before
native selector frame decoding in that isolated copy constructs the next view
at7237 estimated tokens under the original8000 limit. No API, reservation,
Worker, task continuation, policy action or live source change occurred. Original
compiler failures in the diagnostic probe are retained with its later successful
versions. This counterfactual is not a qualified production fix or new execution.
The next implementation is that reversible restoration plus a behavioral
post-review Context-to-Candidate/read_evidence regression.

The committed quotation is an example that loads and plays an external VMD
animation. The actual VMD/video motion was not retrieved by this README-only
research path. Its literal integrity and generic planar adaptation do not prove
learning concrete dance movements. Useful motion evidence and grounded
creation/trial/revision/formal execution remain required, as do cross-task
learning and the rest of the full vision.


### 2026-10-29 r54 — evidence selectors after literal-source restoration

The native Context evidence selector now restores and verifies the reversible
literal-source representation before decoding the shared frame. This fixes the
real r52 transition from a reviewed research reference through a fresh Context
to a Candidate offer containing `read_evidence`. The unchanged source, scope,
SHA, quote, typed argument, actor and safety checks still apply. No profile,
crate, dependency, model budget or execution permission was added. Existing
accepted representations retain their original encodings.

The regression exactly reconstructs r52's16 original model inputs, then builds
the previously refused Candidate/read_evidence/cancel request at7237 estimated
tokens under the original8000 limit. Its native512-byte evidence selection
matches the captured Context's actual reference source index and digest.
Changed source bytes and rehashed forged selector offers are rejected. This is
an offline view test, not resuming r52. A fresh controlled Worker additionally
captures Context after reference commitment, offers all three Candidate choices,
then records isolated trial and formal execution. Eight controlled model
responses/80000 reservations and the six original cue Episodes are independently
reopened; controlled sources and model responses are not actual learning.

Qualification: 2667 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture graph and
protocol schema gates pass. All998 compiled inputs,1441 frozen files and four
live/saved entry programs are separately pinned. Previous r48–r53 archives,
including r51's intentionally stopped check, remain unchanged.

One new real DeepSeek task ran after qualification: 24 recorded
requests, 24 accepted decisions,
240000 recorded reservations,
18 paid research reads. Process exit=2,
elapsed=53.065439s, timeout=False.
The separate public SDK reports source-read association
`{"error":"Binding","verified":false}`
and reference association
`{"paid_selections":0,"retained":0,"verified":true}`;
full-context CLI replay exit=2.
The complete outcome, candidate/trial/formal checks and material limits are in
`tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-strict-tools-diagnosis.json`.

Next: Expose the remaining original budget and a bounded reference-review decision clearly, and investigate repeated requests for source spans already supplied in the current model input. Preserve valid rereads of omitted historical text, source rejection, search and cancellation; never auto-approve source relevance, fabricate movement claims, widen budgets or resume the exhausted task. Then qualify a new implementation before one fresh bounded task.
A literal quote, reference commitment, generated candidate, stopped device or
successful simulation does not by itself prove source understanding, learned
movement, cross-task transfer or the full vision. Video, training, more bodies,
real hardware and other unmet vision requirements remain active work.


Additional r54 limits: the prior r53 full qualification failed one positive
memory-evidence preparation test because its real 141.053418 ms read exceeded
the unchanged 100 ms deadline. That original expiry and failed qualification
are preserved. The test setup now permits at most one new, separately charged
identical query after Expired, with a distinct ID, next ordinal, original limits
and original duration. It neither changes Worker production code nor repairs
an expired result; a second expiry remains a failure.

The real r54 task used all 24 calls, including 18 available reads of candidate0
from search5. Its 512-byte preview and first five paid reads covered the entire
5132-byte document by attempt10. The remaining 13 reads revisited those bytes;
attempt16 exactly repeated attempt15. Maximum reported input was
7492/8000, with no input-capacity refusal.
There were zero reviews, candidates, trials or formal executions. The final
read has no subsequent model request: whole-history source-read association
and full-context CLI replay remain Binding, not successful acceptance.
This real task never reached the post-review branch; that repair is supported
by the preserved r52 regression and the separate controlled Worker flow only.
See `tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-read-loop-diagnosis.json`.


### 2026-10-29 r55 — bounded current research decisions

The new-task model view is version38. The current research offer now exposes
original document byte coverage, the exact source span retained in this input,
and the original model-call limit, used count and balance at the last owner
receipt. The receipt is historical, not a current allowance or refreshed lease;
unknown evidence stays unknown. A latest Context is checked before using its
original limits. A newer Context usage receipt takes precedence over an older
status receipt. Each current call still costs one original reservation.

The model is told to assess the text already present, review only a useful
literal movement passage with its own idea and body adaptation, or inspect a
different candidate, search movement topics or cancel. Rereading omitted older
bytes remains possible and charged. No model action, quotation, relevance,
new search, movement candidate or completion is automatically supplied. The
unchanged typed parser, pinned-source owner, quote, trial, authority and both
safety gates continue to decide acceptance. This is a non-control projection
within existing crates: no new dependency, actuator access or budget.

A frozen regression exactly reconstructs all24 original r54 provider inputs
under their original version37, then rederives all24 new version38 views under
the same8000 estimated-input limit. Seventeen paid-read decision points check
original coverage, exact retained span and original24-call balance. A forged,
rehashed balance is rejected. The last view still retains an exact substring
of the original5132-byte document. This offline test neither resumes the old
exhausted task nor reserves another call. Version1–37 remain read-only original
encodings. The new default additionally passes the real controlled Worker
reference/Context/Candidate/trial/formal recording and public SDK verification;
its six original simulation cue Episodes are independently reopened. Controlled
sources and model responses do not prove autonomous learning.

Qualification: 2668 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1001 compiled inputs and
1444 frozen inputs, four live/saved entry programs, all helper
sources and old r48–r54 evidence are independently pinned and checked.

Exactly one fresh real DeepSeek task ran: 11 recorded requests,
11 accepted decisions, 110000
reserved tokens and 4 paid source reads. Its process exit
was 2 after 25.466113s, with timeout
False. Recorded positive outcome counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
The independent source-read association reports
`{"delivered_available_slices":4,"reads":4,"verified":true}`; source-review
association reports `{"error":"Binding","verified":false}`.
The full-context public CLI replay exits 2.
These scopes remain separate; a recording or source match is not success.

Actual details and next action:
`tmp/learning-evidence-v4-qualification-2026-10-29-r55/actual-strict-tools-diagnosis.json`.
Next: Implement a versioned reversible representation for exact duplicate review arguments and retained source text, with original frame/source digest validation and tamper tests. Reconstruct all11 r55 inputs and its refused next Context at8117/8000; the scratch lossless representation restores identical original JSON and estimates7348, but is not an accepted production codec. Preserve this failed task and all original limits, then qualify before one fresh real task toward source-grounded candidate trial/revision/formal execution and cross-task effects.
The full vision remains active: useful source-grounded creation, feedback-driven
revision, measured cross-task effects, video, training, more bodies, actual
hardware and other unmet requirements require their own implementation and
acceptance. Finite simulation and tool success do not establish general learning.


The actual r55 run made four consecutive nonoverlapping source reads, then
committed one literal review. Its quoted text is a storyboard prompt example
about standing, spinning and dancing; no measured movement/video payload was
retrieved, and the body adaptation remains model interpretation. All four paid
read deliveries verify independently. The final review has no later accepted
model input: full review association and full-context CLI replay correctly
remain Binding. There is no candidate, trial, formal action or task success.

A pure offline source-copy probe reconstructs all11 original provider inputs
exactly. The next ReadContext representation builds, but the unchanged complete
normalized-request estimate is8117/8000, so no twelfth API request is recorded.
The packed review entry repeats model_review arguments and source text already
present in the same entry/input. A separate scratch JSON experiment references
only these equal copies, restores the identical full original JSON and estimates
7348. This is a lossless counterfactual, not an implemented/accepted codec,
resumed task, allowance extension or model execution. Original source/scope,
quote and frame digests must still be validated by any production implementation.
Both old version37 helper assertion failures and their version38 successors are
retained; the full production qualification passed on unchanged frozen sources.


### 2026-10-30 r58 — reversible exact review duplicates

New tasks use model-view version39. A successful review entry may reference its
own equal proposed arguments instead of repeating model_review. If its selected
reference content exactly equals the retained literal-source message, it may
reference that same message's bytes, length and SHA. The frame records a bounded
list of affected original turns and the original packed-frame digest. Expansion
checks marker fields, original turn uniqueness, entry type, successful reference
receipt, source bytes and digests before restoring the existing literal/shared
frame. Source and authority metadata remain unchanged. Missing equality leaves
the original values literal. This adds no call, permission, source lookup,
dependency, crate, lease, automatic proposal or control-path work.

A frozen regression reconstructs all11 actual r55 inputs exactly under their
original version38. Its previously refused next ReadContext remains8117/8000
under that old codec. Version39 constructs the same decision at7390/8000 and
expands to identical original messages. Independent code restores the complete
old packed frame and verifies its digest and original source bytes. Tampered
source bytes, marker flags, duplicate turns and changed movement descriptions
are refused even after resealing the outer projected-message hash. Version1–38
recordings retain their encodings and limits; the old exhausted/failed task is
not resumed. Earlier r55's7348 estimate was scratch JSON only;7390 is the
qualified production representation including codec metadata.

The new default also runs through a controlled real Worker reference review,
fresh Context, three-choice Candidate offer, isolated trial and formal execution.
The public SDK reopens its8 decisions/80000 original reservations and all6 cue
Episodes. These controlled model/source responses are not actual learning.

Qualification: 2670 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema checks pass. 1004 compiled inputs,
1447 frozen inputs, all4 live/saved entry programs, helper sources
and old r48–r57 archives are independently pinned and verified.

Exactly one new real DeepSeek task ran: 7 recorded requests,
7 accepted decisions, 70000
reserved tokens and 0 paid source reads. Process exit=
2, elapsed=14.014957s, timeout=False.
Recorded positive counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":0,"reads":0,"verified":true}`.
Independent review association:
`{"paid_selections":0,"retained":0,"verified":true}`.
Full-context public CLI replay exit=0.
These distinct scopes are not interchangeable with task success or learning.

Actual details and material limits:
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/actual-strict-tools-diagnosis.json`.
Next: Expose original bounded search and model-call balances in the current Search/Cancel offer after no retainable document, using a validated typed original Context archive rather than positional JSON counters. Distinguish reported oversized responses from global source absence, clarify existing finite query-recovery choices, preserve the model-selected exact query and cancellation option, and add frozen r58 regression/tamper coverage. Do not resume this cancelled task, widen old budgets, automatically rewrite queries, fabricate source relevance or retry the provider; qualify a meaningful implementation before one fresh task toward grounded candidate/trial/revision/formal execution and cross-task effects.
The full vision remains active. Source-grounded creation, isolated trial and
feedback revision, exact passing-revision formal execution, measured cross-task
effects, video, training, more bodies and actual hardware require their own
implementation and acceptance. A reference, source match, stopped device or
finite simulation does not prove general learning or the whole vision.


The failed r56 whole qualification (two tests) and failed r57 whole qualification
(one test), their exact original caller/Worker source copies and the unchanged
r56 exact-test rechecks remain preserved. Both failures involved positive test
preparation assuming a timely Context delivery. The owner Prepared replies in
r56 completed after47.132959 ms and34.107334 ms, within their original100 ms
query windows; caller delivery was refused. The exact caller elapsed values
were not recorded and are not invented here. These failed whole checks are not
reclassified as passes.

After repeated evidence-mode preparation failure, only the research allowance
test fixture changed. It follows the already-existing evidence retry contract:
keep the expired receipt, reserve one new original model call and query, use a
new Context identity/ordinal and the unchanged100 ms duration, and require a
fresh Ready result. Missing sources, other refusals and a second expiry still
fail. There is no retry loop or production deadline/budget change. All other
1003 compiled inputs match r57; production source is unchanged. The subsequent
r58 complete check and independent evidence checks stand on their own.

This qualified run retained 0 actual test-preparation recovery pairs.
An unobserved branch is not claimed as exercised. Separate controlled caller
clock tests use actual Worker queries to verify one new paid recovery and
cancellation after a second refusal; their controlled timing does not prove
ordinary-host latency. See
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/context-preparation-verification.json`
and `failed-r56-verification.json` in the same directory.


Actual r58 outcome: seven accepted model calls/70000 recorded reservations in
14.014957 seconds, one public search, then cancellation and reported stationary
Stop with task_completed=false. The exact original query was
`planar dance choreography body movement sequence in:readme`. The adapter
reported two HTTP200 candidate responses with declared lengths512000 and379829
bytes, both above its unchanged65536-byte response cap; neither was fully
drained or retained as a source. No document was read or reviewed, and no
candidate, trial or formal movement was produced. One failed finite search does
not establish global absence of useful material, and model internal reasons
for cancellation are not inferred.

A separate cold probe decodes the original versioned Context archive through
its typed protocol API, validates its digest and original declaration, and
finds3 original search admissions with1 used:2 remained at that last Context.
The same receipt reports24 model calls with6 used:18 remained before the final
cancel call. These are historical balances; the task is now cancelled and none
is a current allowance or permission to resume it. Its final offer contained
only search_references/cancel_task; the review-gated research_choice overlay
was absent. Raw sizes/outcomes and query guidance were present, but no explicit
remaining-search balance was visible there. The public SDK and full-context CLI
verify the complete cancelled history (CLI exit0), not task success.

The real run therefore did not exercise successful-review duplicate expansion;
that repair is supported by exact r55 reconstruction and the separately
controlled Worker history. Next work is a versioned current Search/Cancel
balance and finite-recovery view derived from a validated typed archive, with
original failure/scope tests. Keep the exact model-selected query, old budgets
and cancellation outcome; never auto-rewrite, auto-retry or fabricate relevance.
See `actual-research-cancellation-diagnosis.json` and
`actual-original-search-budget-verification.json` in the r58 evidence directory.


### 2026-10-30 r59 — typed original research balances and finite recovery

New tasks use model-view version40. When Search is offered without Review, the
current offer exposes original search/model-call limits, used counts and checked
remainders at the latest valid Reference Context. Context ID, source task/session,
assembly time, archive version and complete original archive SHA accompany them.
The balances remain historical, unauthenticated producer assertions, not current
allowances, observation renewal or permission to resume a cancelled task. Missing,
malformed or newer refused Context produces unknown budget rather than falling
back to an older valid Context or manufacturing healthy zero usage.

The existing protocol archive now supports reopening an exact canonical body
against the whole original archive SHA. It reconstructs the same version1 envelope
and delegates to existing bounded canonical/domain validation; existing encoding
bytes remain unchanged. Capacity, altered digest, noncanonical and invalid usage
are rejected. This adds an API within the existing codec, not a protocol version,
new crate/dependency, producer authentication, source access or execution permit.
The adapter obtains counters from this typed archive rather than interpreting
positional JSON arrays. Existing local safety, scope and owner checks remain.

The new recovery view distinguishes an unsuccessful finite retrieval from global
source absence. It offers model-selected topic/field changes and explains the
existing repository-size qualifier's units/limits while preserving the exact
model-selected query, original budgets and cancellation option. No query rewrite,
retrieval, extra admission or retry runs automatically. Data/model work remains
outside control; Agents/models still own no device or actuator handle.

A frozen regression reconstructs all7 actual r58 model inputs exactly as version39.
Before its final cancellation, the typed original archive reports search3/used1/
remaining2 and model24/used6/remaining18. Version40 exposes these in the previously
missing Search/Cancel view at6596/8000
estimated input tokens. The exact query and old search/cancel schemas remain.
Tampered/rehashed offer balances and queries, changed packet bytes/digest, and a
newer unavailable Context cannot substitute false or stale information. The old
cancelled task is not resumed. A separate cold SDK probe decodes the original
archive, binds its declaration and verifies exact new body restoration. Older
profiles1–39 retain their original representations.

The version40 default also passes the controlled real Worker reference review,
fresh Context, Candidate/read_evidence/cancel offer, isolated trial and formal
execution history. Its8 controlled decisions/80000 reservations and6 original cue
Episodes are independently reopened. Controlled models/sources are not evidence
of actual autonomous learning. Earlier r56/r57 failed qualifications and the r58
qualified test-preparation correction remain unchanged; current Context delivery
and that retry fixture retain their original production limits and implementation.

Qualification: 2675 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1007 compiled inputs,
1450 frozen inputs and4 live/saved entry programs are pinned, as are all
helper sources and original r48–r58 archives (including failed checks).

Exactly one new real DeepSeek task ran: 17 recorded requests,
17 accepted decisions, 170000
recorded reservations and 4 paid source reads. Process
exit=2, elapsed=43.090178s,
timeout=False. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":4,"reads":4,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes are reported separately from task success, source understanding
and learned movement. Details:
`tmp/learning-evidence-v4-qualification-2026-10-30-r59/actual-strict-tools-diagnosis.json`.
Next: Implement a bounded reversible representation of the post-read_evidence candidate frontier, preserving exact evidence bytes, source identity, original task allowances and safety gates. Regress all17 original inputs and the8514/8000 refused frontier offline before a separately qualified fresh task; never resume or retry this exhausted task. Then require grounded candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects.

The full vision remains active: genuinely grounded creation, feedback revision,
exact passing-revision formal execution, measured cross-task effects, video,
training, more bodies, actual hardware and other unmet requirements still need
their own implementation and acceptance. Finite task/tool success is not AGI.


r59 actual frontier supplement: all17 original normalized inputs are exactly
reconstructed by an offline append-only source-copy probe, with zero new model
calls/reservations or execution. The next Candidate/read_evidence/cancel request
constructs successfully but measures34055 normalized bytes and8514 estimated
tokens against the unchanged8000 limit, and is never admitted. The final evidence
read returns512/4213 bytes of Reference JSON beginning with embedded document
text; there is no next accepted input proving delivery. Full-context public CLI
replay remains Binding; independent source-read/review associations pass within
their separate scopes. The quote concerns Rythm.js CSS translateX shake settings;
the proposed mobile-base mapping is model interpretation, not measured movement,
video understanding, training or physical learning. No candidate, trial or formal
execution occurred. Preserve this failed boundary and all original artifacts.
See actual-frontier-capacity-diagnosis.json in the r59 qualification directory.


### 2026-10-30 r60 — lossless evidence pairs and typed reviewed-reference read progress

New tasks use model-view version41. Repeated historical field/value pairs are
represented by at most64 indexed pairs with an explicit format legend. A byte-exact
Reference JSON prefix may refer to the existing bounded literal source message;
UTF-8 boundaries and JSON escaping are preserved. Restoration rejects unknown or
duplicate references, collisions, invalid lengths, altered source text, excess
depth and changed original frame SHA. The resulting historical messages restore
exactly before existing literal/shared-metadata decoding and source checks. This
is reversible model representation, not dropped evidence, payload authorization,
source authentication, current observation, extra budget or physical authority.
Only a representation strictly smaller than its original is retained.

The frozen regression reconstructs all17 original r59 requests exactly as version40.
Its next Candidate/read_evidence/cancel request remains an original refused
8514/8000 input. Version41 admits the corresponding offline view at
7925/8000 estimated tokens with unchanged tools,
task allowances and source selections. An independent decoder restores the exact
original frame, literal JSON prefix and all historical messages against original
r59 files/digests. No old task is resumed and no model call/reservation occurs in
this regression. Capacity remains a real limit, not a guaranteed task headroom.

The earlier read-progress parser only accepted legacy FetchedLearningReference
JSON. A reviewed excerpt instead carries SelectedLearningReference and a typed
LearningReferenceReview inside its retained envelope. Version41 separately checks
those types, exact quote membership, source/document identity, original Context,
manifest, query charges, time bounds and returned UTF-8 range. It then derives the
next native selector from the contiguous returned prefix: the original r59 next
offer advertised offset0 after512 returned bytes; the new offer advertises512.
The original512-byte read and all old offers remain untouched. Complete returned
ranges are not model consumption, understanding, an untruncated external source
or permission. Versions1–40 retain their recorded representations and legacy
progress interpretation. No worker/device/control path, crate, dependency or
protocol version changes.

Qualification: 2680 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1010 compiled and1453 frozen
inputs, four live/saved entry programs, verification sources, original r48–r59
archives and earlier failed qualifications are pinned. Controlled Worker review,
fresh Context, candidate/trial/formal history and six separate original cue
Episodes are independently checked; controlled models are not real learning.

Exactly one new bounded real DeepSeek task: 20 recorded requests,
20 accepted decisions and
200000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
52.258220s. Recorded positive outcome counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent read association:
`{"delivered_available_slices":2,"reads":2,"verified":true}`.
Independent review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes remain separate from semantic source usefulness, autonomous learning,
model understanding, formal simulation and physical success. Original records,
including failures or missing next-input evidence, remain intact.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r60/actual-strict-tools-diagnosis.json.
Next: Repair the Candidate decision view so original validated reviewed-reference identity, completed returned ranges and distinct artifact/excerpt/source digest roles remain explicit after reading; supply no candidate/query or new allowance. Independently isolate and repair the full Context/evidence SDK and public CLI Binding failure without rewriting old results. Regress the20 original r60 inputs, cancellation and all source/identity substitutions, then separately qualify a fresh bounded task. Continue useful movement grounding, model-created candidate, isolated trial/revision, exact passing-revision formal execution and measured cross-task effects; never resume cancelled r60.

The full vision stays active. Grounded creative motion, real feedback revision,
exact passing-revision formal execution, measurable cross-task effects, video,
training, more bodies, real cameras and physical hardware require their own
implementation and acceptance. A finite task is not an AGI acceptance test.


r60 actual outcome supplement: the one real task ended after20 accepted decisions
and200000 reserved tokens,52.258220s, without timeout. It performed one search,
two pinned source reads, one quoted review, eight available Reference-record reads,
one refused read and explicit cancellation. The8 slices exactly cover3964 bytes,
with original offsets0,512,1024,1536,2048,2560,3072,3584; every next offered native
selector advances correctly and no further native read is listed after complete
coverage. Original bytes, record SHA and all next model inputs are preserved.
This actual branch no longer terminates at the first evidence-capacity boundary.

The source is Bailando README prose about temporal coherence; the triangle/zigzag
mobile-base adaptation is a model interpretation, not measured movement, a new
policy or proof of understanding. After full record coverage the model proposed
a foreign source digest (matching neither the retained record, selected excerpt
nor complete external document digest). The owner returned SourceUnavailable
with no evidence/motion; the model then cancelled. stopped=true, stationary=true,
task_completed=false. Its internal reason and the foreign digest's origin are
not established. No candidate, isolated trial or formal execution occurred.

The selected excerpt identity is literal in input09 and once in a later slice,
but is absent as a literal reference_id in current Candidate offers after full
coverage; source_stage also becomes unknown after the first read. This is an
observed presentation gap, not proof of why the model cancelled. Repair must
preserve independently validated identity and digest roles without manufacturing
candidate cues, query choices, source usefulness, authority or additional budget.

Closed model/source-read/source-review SDK checks pass within their separate
scopes. Full Context/evidence public CLI replay remains Binding. A separate cold
public SDK probe using all4 original Contexts,9 original evidence outcomes and1
Memory outcome also returns Binding. Exact returned-byte/next-selector checks do
not establish that complete delivery/association contract. The failure remains
unresolved and unmodified for the next implementation; this is not full end-to-end
acceptance. Earlier offline helper assumptions about the foreign digest and cancel
schema, and the first standalone probe build failure, remain retained with their
corrected helper versions; none caused a provider retry or changed original data.

See actual-reference-progress-verification.json, actual-reference-identity-diagnosis.json
and actual-context-delivery-verification.json in the r60 qualification directory.


### 2026-10-30 r61 — complete-reply delivery proof and retained Candidate identity

The r60 binding failure is isolated in an append-only frozen-source inspection:
all8 prepared evidence replies are present exactly in their next accepted input,
but the old checker selects an optional compact projection absent from that input.
Bounded source windows intentionally retain complete replies for unsupported
progress formats. The corrected read_evidence delivery check accepts either the
exact original full reply or its exact reversible compact view, with unchanged
source checks, call identity and next-response acceptance. It does not add this
fallback to Context/Memory, accept partial fields, rewrite records or resume tasks.
The diagnostic's raw Context rows are not interpreted as Context API failures:
that public path first derives the distinct Context decision projection.

All146 original r60 model files are byte-exact in the regression fixture. Original
root profile41,20 decisions and200000 historical reserved tokens remain unchanged.
The full public SDK now verifies4 Contexts,9 evidence outcomes,8 available slices
and1 Memory outcome. An independent cold public SDK probe and new qualified public
CLI reopen those same cancelled originals; CLI exit=0.
The old r60 SDK/CLI Binding outcomes remain preserved, and cancellation is still
not success, understanding, new model work or physical execution. Changed content
and foreign call identity continue to fail delivery proof.

New tasks use model-view version42. The current source stage is derived from the
newest checksum/domain-validated historical Context rather than a collapsed
history frame. Candidate offers expose the typed reviewed excerpt's reference_id,
a distinct Context-record SHA, original byte extent and checked returned ranges.
The selected source is parsed through shared closed typed selection/review
validation, including literal quote membership, trust flags and query/retention
bounds. Missing, changed or newer refused Context cannot substitute stale identity.
Returned record coverage is not model understanding, current source access,
complete external-document selection, a renewed allowance or execution authority.
No candidate cues or query are supplied; original tools and schemas are unchanged.
Research-document selector guidance is omitted only from Candidate offers where
those tools are absent; exact native Context selectors remain.

The regression reconstructs all20 original r60 profile41 requests exactly. Each
new profile42 historical message and tool set is unchanged; only current guidance
and its versioned checksums differ. All20 current inputs remain within the original
8000 limit, with maximum7987 estimated
tokens. The older r59 first-evidence frontier also retains identity within the
same bound at7940 estimated tokens. Resealed identity
or artifact-digest substitutions, changed materials and newest refused Context
are rejected or explicitly unknown. Earlier scoped capacity/static-check failures
remain retained. Older1–41 views retain their exact recorded representations.

Qualification: 2685 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1015 compiled and1458 frozen
inputs, four live/saved entry programs, helpers and original r48–r60 archives are
pinned. Controlled Worker review/candidate/trial/formal and6 separate original cue
Episodes are independently verified. No crate, dependency, protocol version,
worker/device owner, control, authority or safety-path change is introduced.

Exactly one fresh bounded real DeepSeek task: 12 recorded requests,
12 accepted decisions and
120000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
27.779979s. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":3,"reads":3,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":0,"verified":true}`.
Full Context public CLI exit=0.
Actual results and limitations remain separate from source usefulness, model
understanding, learning, trial, formal execution and physical acceptance.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r61/actual-strict-tools-diagnosis.json.
Next: Implement a bounded current-tool and nonexecuting correction view that fits the original8000 limit after a schema rejection, while preserving complete native arguments, source bytes, feedback and replay. Make exact literal quotation (including Markdown) and the existing512 UTF-8 byte review bounds explicit; do not shorten/normalize a model quote, change a source/query, supply candidate cues, renew budgets or weaken membership. Regress all12 original r61 inputs and the8143-token refused frontier, plus previous Candidate identity/full-delivery controls. Then separately qualify one fresh task toward useful movement-source review, model-created candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects. Never resume ended r61.

The full embodied-intelligence vision remains active. Source-grounded creative
motion, feedback revision, exact passing-revision formal execution, measured
cross-task effects, video/training, additional bodies, cameras and real hardware
still need their respective implementation and acceptance. A finite success
cannot establish AGI or the complete vision.


r61 actual outcome supplement: the one new real task ended after12 accepted
model decisions/120000 reserved tokens,27.779979s, process exit2 and no timeout.
Three pinned source reads and one paid rejected reference review are independently
associated with their original model inputs. The actual full Context public CLI
now exits0 and verifies4 Contexts,0 Context-evidence reads and1 direct Memory read,
as well as3 research reads and1 unretained review. No retained reference,
candidate, trial, formal execution or learning result occurred. The new Candidate
identity branch is exercised by frozen regressions and controlled Worker history,
but this real task never reached that branch.

The first review's287-byte quote omits Markdown emphasis present in the original
selected source and is not a literal member. A diagnostic Markdown-removal check
matches the phrase, but source/quote bytes were never normalized or replaced;
the owner correctly returns QuotedTextNotInSelectedSource. The cited passage
concerns Evolution Strategies, while the motion adaptation is unexecuted model
interpretation, not measured choreography or a learned policy.

After the required new Context, the model submits another review with647 quoted
UTF-8 bytes against the existing512-byte limit. The tool name IS currently offered;
its parameters are invalid. The local nonexecuting schema correction is retained,
and no corresponding owner review query is dispatched. The generic correction
reason does not establish an unavailable/unknown tool. Other review text remains
within512 bytes. This distinction corrects an earlier live commentary inference.

An append-only frozen-source probe reconstructs all12 original requests exactly,
with no provider calls, reservations or execution. The next request constructs,
but is32570 normalized bytes/8143 estimated tokens against the unchanged8000
limit and is not admitted or sent. Its original rejected arguments and full
expected-tool schema feedback remain intact. This later correction frontier was
not covered by the earlier first-read/Candidate regressions. Source membership,
quote limits, task allowance and refusal outcomes must not be weakened to fit.

Next: keep current-tool/review-correction guidance bounded and explicit about
literal Markdown-inclusive quotation and512 UTF-8 bytes; omit irrelevant tool
hints or use a declared verifiable representation without dropping original
records. Do not auto-shortcut quotes, choose sources/queries, supply candidate
cues or resume this ended task. Require a fresh qualified task for any subsequent
real model attempt, then genuine candidate/trial/revision/formal/transfer evidence.
See actual-review-rejection-verification.json and actual-frontier-diagnosis.json
in the r61 qualification directory.


### 2026-10-30 r62：逐字审阅纠错与新的证据读取容量失败

本轮默认视图为43。非执行的本地参数拒绝仍保存完整原生参数和原始反馈；模型视图中的重复工具约束用原工具名、schema SHA及整帧SHA作可逆引用。仅匹配原始完整约束时压缩，恢复后逐消息核对。当前审阅提示明确逐字保留Markdown与标点、引文/想法/身体改编各为1..512个UTF-8字节。最新本地拒绝也进入纠错提示；不会回退采用更早错误，不会截断或规范化模型引文，不会续期或增加预算。

原r61的88个模型文件及12次原始输入逐一匹配；原下一次输入8143/8000，新视图为7953/8000。完整历史及工具约束准确恢复。篡改工具名、重复回合、重封校验值或伪造字节数均被行为测试拒绝。全工作区61组2688项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；公开SDK、独立命令入口及六段受控仿真Episode离线回放通过。这些是工程及受控证据，不证明真实任务已完成。

固定代码后只运行一次新的真实DeepSeek任务，原24次调用和250000预留上限保持不变。实际21次请求、21次决策和21次反馈，210000预留，49.719428秒，进程退出2且未超时。三次搜索、七次原生资料读取后，序号17的审阅调用保留了2048字节的Bailando README段落，121字节引文逐字匹配；语义相关性仍未验证。资料包含特征提取、指标评估、训练及演示生成说明，不是已提取的动作轨迹、视频理解、训练结果或舞蹈执行证据。

随后序号18的Context包含3924字节的审阅参考记录，序号19、20的调用按0、512偏移各读取512字节证据。下一次输入可构造，但32308规范化字节估算为8077，超过原8000限制，模型调用前拒绝。冻结代码的独立附加诊断逐一重建21次原始输入，未产生新预留或供应商调用，未恢复已结束任务。公开SDK核验21次决策、原始资料读取和审阅关联通过；完整Context公开命令入口退出2并返回Binding拒绝。独立完整SDK及原始解码器诊断显示，序号20的最后证据回执没有后续已接受的请求/响应，不能证明该段已被模型消费；原require_next约束正确拒绝，不补造消费记录或放宽校验。封存助手v1错误预期CLI退出0而失败，原脚本和失败日志保留，v2按实际拒绝事实记录。实际走到了候选阶段的来源身份提示，但没有提交类型化候选、没有试演、正式执行、新动作或学习成果。

证据目录：`tmp/learning-evidence-v4-qualification-2026-10-30-r62/`，含`review-correction-verification.json`、`actual-strict-tools-verification.json`及`actual-evidence-frontier-verification.json`。下一步修复后续证据读取历史的容量，并核对完整任务剩余预算；保留原文、原生参数、来源和失败结果。目标继续为参考驱动的自主候选、隔离试演、反馈修正、准确版本正式执行及跨任务效果；视频、训练、更多身体、相机和实机仍需独立实施与验收。整体愿景保持未完成。


### 2026-10-30 r63：候选调用预算、逐字片段复用与新的容量边界

本轮默认视图为44，新增候选阶段的历史原始调用余额。最新类型化Context与原始调用序列必须一致；异常或失效Context不回退到旧余额，不补足次数。无失败情况下，候选→Context→试演→Context→正式执行至少需要五次调用；提示是历史信息，不授予权限，也不保证试演成功。原r62进入候选时剩五次，额外读取后只剩三次；新提示明确显示这一差额。

历史证据片段仅在与现有原文JSON转义表示的对应字节范围完全相同、原偏移一致时使用可逆引用。记录仍保留完整原生参数、反馈与资料；全帧校验、UTF-8边界、长度/偏移上限、重复字段及篡改检查不放宽。原r62的157个模型文件、21次原始输入和终止位置保持不变；新表示将旧8077/8000输入降至7987/8000。旧任务没有复活，最后一段没有后续已接受输入这一事实保持不变。

全工作区61组2691项测试零失败、零跳过，格式、编译、严格Clippy、协议及架构检查通过；1021个编译输入、1464个冻结输入和四个运行入口核对一致。公开SDK、独立命令入口、受控六段Episode及新预算/片段原始记录核验通过。独立验收曾因漏复制一个辅助脚本而停止；原失败日志保留，补齐已封存版本并核对引用依赖后，仅继续未完成检查。没有修改生产代码或重新运行真实任务。

固定代码后只运行一次新的真实DeepSeek任务：17次请求、17次决策和17次反馈，170000预留，45.339187秒，退出2且未超时。一次搜索、六次资料读取后，序号12的审阅调用保留2048字节README摘录；引文逐字匹配，但语义相关性未验证。摘录讨论遗传算法的基因、编码、适应度及选择，不能当作已提取的舞蹈轨迹、视频理解或训练结果。

序号13的Context包含4042字节参考记录；序号14、15、16的证据读取偏移分别为0、1024、2048，读取1024、1024、512字节。新调用预算分别显示剩余10、9、8次。下一次输入仍剩七次调用，但32176规范化字节估算为8045，超过原8000限制，在新供应商调用前被拒绝。冻结代码的只读诊断逐一重建17次原始输入，无新增模型调用、预留或执行。

真实资料读取和审阅的公开SDK核验通过；完整Context公开命令入口退出2并返回Binding。原始解码器诊断确认四次Context和前两段证据准确进入后续已接受输入，最后一段没有下一次请求/响应，不能宣称已消费。另核对到：模型提出的movement_idea和body_adaptation在序号13输入仍可见，进入候选阶段的14至16输入后不可见。模型继续读取的内部原因未知，不能据此推断其动机。

本轮没有类型化候选、试演、正式执行、新动作或学习证据。下一步保留有来源的原始审阅想法与身体改编作为候选工作材料，并在原预算内处理参考记录跨越原文字节范围后的容量；需明确区分模型解释、源资料及当前授权，不能通过截断、补写候选或续期制造成功。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r63/`中的`candidate-budget-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-budget-verification.json`及`review-working-material-visibility.json`。原始检查助手v1错误假定第三段也是1024字节，失败脚本和日志保留；v2绑定实际512字节及其原始范围。完整愿景、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r64：候选工作材料、可逆字节表与真实取消

本轮默认视图为45。仅在最新类型化Context与原始审阅调用、资料身份逐项一致且当前提供候选工具时，显示模型原来的movement_idea和body_adaptation；明确标为模型解释，不是源资料、候选或执行权限。历史字节表采用有界、可逆的四字节到五符号表示，原文及原生参数不变，恢复整帧校验不放宽。当前提示根部的execution_authority:false覆盖整份提示；仅省略其下完全相同的重复false，工具契约、访问和新鲜度字段保持不变。

原r63的127个模型文件、17次原始输入及8045/8000终止位置逐一重建；新输入为31933规范化字节、7984/8000，完整历史可精确恢复。工作材料与原始模型调用及Context一致；改动字节表、重封伪造工作材料或提供失效最新Context均被拒绝。旧任务没有重启，原最后一段未证明消费这一事实保持。全工作区61组2695项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；1025个编译输入、1468个冻结输入及四个运行入口参与封存核对。公开SDK、命令入口及六段受控仿真记录独立核验通过。这些受控结果不代表真实任务已创作或学会动作。

固定代码后只运行一次新的真实DeepSeek任务。实际10次请求、10次决策、10次反馈，100000预留，17.121559秒，进程退出2且未超时。序号4搜索后，序号6、7、8读取同一README的512、1536、2560偏移，各1024字节；序号9调用原生空参数cancel_task，回执stopped=true、stationary=true、task_completed=false。最大估算输入7489/8000，取消输入7481/8000；这次没有容量拒绝。没有审阅、类型化候选、试演、正式执行或新运动，因此真实任务未进入新增候选工作材料路径。

公开SDK核验10次决策/反馈、三段实际资料交付及零次审阅关联；完整Context命令入口退出0，核对三次Context与一次直接Memory查询。此处是本轮取消历史的完整记录核验，不是任务成功、物理真值或学习证明。74个原始模型文件、18个原始Worker文件及独立副本保持不变。当前后端仍仅覆盖GitHub仓库/README；这次读取包括配置和进化算法介绍，不能作为已提取的动作轨迹或训练结果。

取消时搜索、读取、审阅和取消工具仍全部提供，原三次搜索仅使用一次，仍有两次未用；原24次模型调用未耗尽。模型没有给出可观察的取消原因，不能据此推断其动机。检查到现有搜索余额提示仅在“提供搜索且不提供审阅”时显示；这次两者同时可用，当前提示没有明确列出原搜索余额。这是提示覆盖缺口，不能宣称已经解释或修复真实取消。下一步在既有边界内，为参考阶段的可选搜索补齐有来源的历史原额度和有限来源范围提示，不选择模型的查询、来源或动作，不强制继续，不放宽取消、原预算或最新Context校验。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r64/`中的`candidate-material-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-options-verification.json`。完整愿景、可用动作资料、参考驱动候选、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r65：参考阶段搜索余额与真实证据读取预算失败

本轮默认视图为46。在参考阶段同时提供搜索与审阅时，新增原始最新类型化Context的历史搜索余额、Context身份、归档SHA与组装时间，并声明当前仅覆盖GitHub仓库/README及原单页/两候选配置。提示不验证当前权限、可用性或语义，不更新额度，不替模型选择查询或限制取消。失效或错误的最新Context保持未知，不回退采用更早余额。旧45及更早记录仍按原版本重开，原生工具契约和历史消息保持。

原r64的74个模型文件、10次原始输入和原取消结果精确核对；新最高估算7680/8000，取消前输入7673/8000，原7481/8000取消输入未被改写。重封伪造余额、无效及被拒绝最新Context均被拒绝。全工作区61组2697项测试零失败、零跳过，模型适配模块393项通过；格式、编译、严格Clippy、协议、架构及独立验收通过。1028个编译输入、1471个冻结输入与四个运行入口参与封存核对。受控试演/正式执行记录不等于真实模型已学会动作。

固定代码后只运行一次新的真实DeepSeek任务：21次请求、21次决策、21次反馈，210000预留，62.183192秒，退出2且未超时。实际三次搜索、三次资料读取、一次审阅；新增搜索余额提示出现在两次输入中，原始审阅想法与身体改编出现在五次候选阶段输入中。模型选择这些工具的内部原因未知，不能由单次任务归因于提示变化。原三次搜索及24次模型调用限制未增加。

序号14审阅保留RoboMimic_Deploy README的2048字节片段（偏移1536，完整文档6898字节）。98字节引文逐字匹配“Charleston dance routine”表格行；原模型想法和身体改编有来源关联，但表格标题及部署介绍不是已提取的动作轨迹、视频理解、训练结果或语义理解证据。序号15的Context包含3801字节参考记录。序号16至20按0、512、1024、1536、2048偏移各读取512字节证据；五次候选输入中都保留原始工作材料，并显示原剩余调用8、7、6、5、4及无失败至少五次的完成路径。没有类型化候选、试演、正式执行、新运动或学习成果。

下一次输入可构造，32555规范化字节估算为8139，超过原8000，在新供应商调用前被拒绝；此时剩三次调用，已少于候选→Context→试演→Context→正式执行的名义五次。冻结副本逐一重建21次原始输入，没有新预留、供应商调用或执行。最后片段跨越可复用的原文JSON前缀进入记录元数据，原来源、偏移及完整反馈不改写。

公开SDK核验21次决策/反馈、三段实际资料读取和一次审阅关联。完整Context SDK与公开命令入口均保留Binding拒绝；原始解码器观察确认七次Context与前四段证据准确进入后续已接受输入，最后序号20没有下一次请求/响应，不能宣称已消费；也不据这次提前拒绝另行宣称完整Memory来源核验。159个原始模型文件、42个原始Worker文件及副本保持不变。

首轮离线核验因300秒观察上限停止，原脚本和失败日志保留；确认进程已终止后，仅用同一固定程序在900秒只读观察上限下重新核验，原真实任务期限、调用和预算完全不变，没有重跑供应商。完整交付诊断首轮缺少源码副本而编译停止，失败脚本/日志保留；从本轮冻结源码补齐副本，仅增加两处观察日志，原require_next与校验逻辑保持。

另核对到：证据工具上限4096字节，原示例及模型本次选择均为512。整份3801字节记录的无损尺寸原型保留原始LF，但当前原型仍大于8000；它使用构造回执，仅是非执行尺寸测算，不能作为有效请求、消费或执行证明。下一步先明确参考记录包装与当前创作材料的角色，并对照真实Worker契约证明完整包装读取不是候选提交前提；继续研究有界表示与完整路径调用成本，不能增加原预算、补写模型动作或复活旧任务。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r65/`中的`reference-alternatives-verification.json`、`actual-strict-tools-verification.json`、`actual-reference-alternatives-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-budget-path-verification.json`。完整愿景、可用动作资料、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r67 实施记录：引用角色与读取历史容量

视图47仅在最新类型化候选Context与原始模型审阅匹配时说明完整引用包装读取可选，不替代实际资料检查、来源身份、候选约束、试演或正式执行。受控Worker原生八步闭环仍可在没有read_evidence的情况下提交候选、试演并正式执行；六段原始仿真记录独立回放通过。这是受控契约证据，不是真实模型学习证据。

本轮完整工程验收为61组2699项零失败、零跳过。r66原生视觉20毫秒合同下的37.987541毫秒失败保留；r67只修正成功路径的非实时测试配置，20毫秒拒绝原文及生产限制不变。旧Memory核验脚本把测试文件计入逐字不变的生产输入而停止，原失败保留；版本化核验仅允许已记录的该测试差异，并继续逐字核对其他Worker输入。

唯一真实任务完成16次请求/决策/反馈、160000预留后容量拒绝。两次搜索、八次资料读取，来源为25005字节dancingstickfigures README；无审阅和候选，未触及本次候选提示。离线原样重建下一输入32792字节、8198估算；当前原8000限制、24次调用与期限不变。前七段读取有后续已接受输入的逐字交付证据，末段没有。完整资料交付及命令入口仍Binding，不能据此宣称完成Memory或所有来源消费验收。

下一步针对原始读取历史中的重复原文占用，测算有来源、可恢复的历史引用表示，同时保留当前决策必需的实际片段、原始调用与独立完整文档；不以更长预算、补写动作或重启旧任务规避问题。跨任务经验效果、视频、训练、更多身体、相机与实机仍未完成。


### 2026-10-30 r69：历史空搜索引用与真实任务取消

默认视图48以原日志SHA、原时间、状态和完整零结果页生成可恢复的历史摘要；当前资料与原生工具不变。受控原r67超限输入从8198降至7888/8000，原任务不恢复，缺少后续响应的交付仍拒绝。r68全量2702通过、1失败且未调用供应商；r69仅修复既有cfg(test)矩阵对macOS已断开连接关闭的误报，并加强五种非法请求的ProtocolState断言。生产逻辑、权限和期限不变。

全量61组2703项零失败、零跳过，所有工程与独立检查通过。一次真实DeepSeek任务23次调用、230000预留、52.817681秒后取消，输入最大7677/8000；十二次资料读取中五次重复既有范围，没有审阅、候选、试演、新动作或学习成果。公开SDK与完整命令入口核验五次Context、一次Memory及十二段资料关联；新空搜索引用在五个真实输入核验。完整文档消费、语义相关性及整体愿景仍未证明。165个原始模型文件、33个Worker文件与副本保持不变。

下一步核对参考阶段资料选择及完整路径调用成本，推进有用来源、模型候选、试演修正、正式执行和跨任务效果。详见docs/audit-0.9-learning-context-model-projection.md及tmp/learning-evidence-v4-qualification-2026-10-30-r69/；视频、训练、更多身体、相机和实机继续未完成。
