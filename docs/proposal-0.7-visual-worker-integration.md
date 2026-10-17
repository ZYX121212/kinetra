# V0.7 视觉链路接入实际执行进程

状态：已获架构认可，分阶段实施中；有限视觉仿真进程、实体会话调用、生产 WorkerSession 成功/终止监督、最终精确 ACK 和完整视觉监督入口已接通。三流归档使用既有 Agent SDK 独立离线回放，实际有限录制的离线原生重跑也已接通；公开 Agent 整合与通用 CLI 依赖方案保持各自状态。

认可依据：项目所有者在本轮明确表示“视觉模块完成了架构认可。”，承接
本方案待认可的视觉进程集成边界。独立 CLI/host-replay 依赖提案保持原状态。

本提案承接已认可的 `proposal-0.7-native-visual-landmark.md`，不重新请求认可
已实现的六个视觉模块。目标是把已验证的原生视觉链路接入可启动、可监督、
可停止的执行进程，而非继续仅在同进程验收夹具中组合这些组件。

## 已核对的实际缺口

- worker 的 model_bootstrap/model_task 当前绑定 MotionModelInput 和运动模型
  Session；运动输入为 `[1,6]`，没有图像输入、独立校准或视觉发布入口。
- worker transport 只接收 Move/Gripper 调用。Move 的目标由请求提供，不能
  将识别出的坐标伪装为该请求来绕过 World 实体选择和校准检查。
- supervisor 的 save_archive 只保存物理 EpisodeArchive。现有视觉完整回放
  还需要独立 World 来源历史、校准来源历史、可信配置和原始输入/输出文件。
- 当前 Agent 原生验收已验证这些领域组件，但尚未证明进程中的有界通道、
  启动失败、录制失败、服务退出和监督者退出能维持同一语义。

## 模块和依赖边界

不新增 crate、生产依赖、供应商 SDK、相机权限或网络传输。允许在现有 worker
目录新增下列职责模块，并在既有 app/transport/main 中完成组合：

| 模块 | 唯一职责 |
|---|---|
| vision_bootstrap.rs | 验证完整冻结配置、加载和卸载原生视觉模型、申请资源 |
| vision_task.rs | 独占视觉 Session 与固定图像/张量缓冲；非控制线程推理和后处理 |
| vision_motion.rs | 组合现有 WorldMotionExecutionOrchestrator、场景目录和校准接受历史；独占仿真设备 |
| vision_recording.rs | 在非控制线程保留有限输入/输出和三流记录，落盘并报告持久化状态 |
| vision_tests.rs | 本进程有界通道、失败、停止及记录边界的行为测试 |

supervisor 的启动参数、发现/调用选择和归档状态处理留在现有入口内。platform
在既有 process 模块中增加显式 World 调用和证据状态分支；protocol 在既有
control schema/转换中增加有版本的受限请求。按依赖元数据核验其仍只依赖
core/protocol，不把 runtime 回放器塞进 platform。必要的文件拆分须在本提案
认可范围内保持以上职责，不扩展为新的子系统。

实际联合回放由已有 Agent SDK 离线入口执行。此提案不新增 supervisor→runtime
或 CLI→Agent 依赖；这两个既有独立提案仍待认可。

## 第一阶段的可运行输入和调用

提供显式的视觉仿真运行模式，与现有运动模型模式互斥；MuJoCo shared 模式
尚不接受此配置。入口提供绝对模型库/模型路径、已审阅的视觉配置、有限 RGB
输入集和新建的记录位置。所有参数在启动阶段验证，配置不得从待验证 Episode
自动生成。启动前确认文件大小、模型哈希、资源预算、来源身份、投影参数、
角色、时钟和独占有效期；失败时不发布可用的视觉能力。

输入仅使用仓库已冻结的合成 RGB 样本。可信输入适配器在实际读取时记录
采集时间，预处理时另记准备时间；不能把历史文件的时间改成真实相机采集时间。
校准作为显式仿真配置发布并记录，不伪装成现场校准。第一阶段支持一次调用和
有限帧数，耗尽后停止发布，旧实体自然过期，不循环续期最后一帧。

新请求只选择可信配置中的地标 EntityId 和任务期限。请求不带检测坐标、原始
张量、校准参数或设备句柄。owner 从本地已接受场景绑定实体，经现有 Skill、
Authority、Intent Safety、Policy、Command Safety、Device 和 Verification 执行。
各次校准/场景变更保留原始来源版本和时间。普通 Move 调用不能进入该路径。

## 线程、容量和失败语义

- 模型工作线程拥有原生 Session，控制线程不读取文件、不预处理、不推理、
  不同步等待结果。启动/退出协调发生在控制循环之外。
- 使用既有有界单飞请求/响应模式。图像和准备张量通过已有带 namespace、
  generation、版本、时间和 SHA 的句柄关联；控制消息不携带载荷字节。
- 控制 owner 使用预分配事件与目录存储，每次循环只处理固定预算。配置和
  启动时冻结所有容量，包括允许帧数、原始数据留存数、来源事件数、物理事件数
  以及停止保留容量；超过容量不可默默丢弃或扩大。
- 未录制的视觉结果不得成为可接受发布。数据和事件录制任务以非阻塞状态
  通知 owner；持久化失败、证据压力或通道断开使后续发布不可用并触发已有
  停止路径。控制线程不能等待持久化确认。
- 无候选/多候选/截断、过期输入、错误校准和模型失败有独立失败记录；它们
  不生成虚构实体、不续期旧实体。明确接受的实体消失和校准撤回立即参与
  后续命令检查，停止权限仍然保留。
- 只有实际反馈证明停止且所需证据完整时才报告相应结果。已发生的移动不能
  写成未执行；队列接受取消不等于已应用取消。
- 挂起的原生调用不会阻塞控制停止。退出等待有界，超时由监督者终止并回收
  整个 worker 进程，不能把超时或不完整记录标为 Clean/完整成功。

## 归档和信任

控制事件、World 来源事件和校准来源事件各自保留因果身份、完整顺序、
提交边界和容量计数。录制任务保存原始 RGB、准备张量、完整概率输出和已有
输出元数据，采用独占创建，明确同步/关闭与失败行为。记录目录由调用者给定，
不建立无界自动文件仓库，不覆盖旧记录。

worker 生成有界三流归档并保留独立配置。监督者只验证该会话的协议关联、
连续性、任务结果和停止反馈，不宣称已完成视觉因果联合回放。离线工具重新
打开所有文件，用独立信任配置执行 SDK 联合回放，然后以已冻结 artifact
重跑原生模型，比较完整概率及投影。缺输入、缺输出、缺来源、部分写入或
worker 异常退出必须明确标为不完整，校验和通过不能替代这些验证。

## 验收与分阶段实施

1. 先完成配置拒绝和非执行型模型任务；真实时钟、固定 native 库、输入/输出
   留存、掉帧/过期/容量/启动与退出失败均有行为证据。
2. 接入独占仿真 owner 和显式 World 调用；覆盖有效地标、地标消失、校准撤回/
   过期、推理延迟、录制失败、取消、父进程断开以及实际停止反馈。
3. 启动真实 supervisor/worker 子进程，记录并关闭文件；独立离线重开、联合
   回放、原生重跑，证明线程与进程边界之外仍能复现。
4. macOS/Linux 核验最终源清单；完成全 workspace/all-targets 的 fmt、check、
   Clippy、tests、固定编译器 DTO 检查与架构元数据检查。故障注入必须证明
   进程回收和事件完整性，不能仅验证错误字符串。

认可范围是以上模块树、既有进程/协议配套修改和仿真子进程验收。真实相机、
硬件动作、现场校准、新传输与生产部署均另有验收边界，整体原始目标保持进行中。


第一实施检查点：已建立 vision_bootstrap / vision_task / vision_tests 和既有入口的
非执行型 --vision-check 模式。两平台实际原生已知图像验证及卸载通过，各
1,580 项测试通过，514 个冻结输入一致；详见 audit-0.7-visual-worker-startup.md。
这只是第一阶段内的启动子步骤；视觉推理服务、持久化确认、独占 World 执行器、
协议接入与完整子进程视觉归档仍在实施。后续认可范围无需重新请求确认。


第二实施检查点：实际 VisionTask 已通过有界单飞队列提供原生推理/后处理，并
用 vision_recording 的有限内存 journal 保留未发布候选、失败、原始输入和完整
有效输出。明确记录入队/客户端失联，覆盖取消、迟到与容量退出。双平台各
1,591 项测试通过，515 个冻结输入一致；详见 audit-0.7-bounded-visual-task.md。
内存 journal 不具备持久化保证；后续资源 owner、文件录制确认、World owner、
显式调用协议和完整子进程视觉验收仍在认可范围内推进，不需重新请求认可。


第三、第四实施检查点：有限原始请求/输入/输出阶段已可显式落盘、同步、关闭
并重开，失败抑制候选，交付时复查原始 TTL。响应再保留原始请求/租约、捕获
及实际完成时刻，接收端可纯元数据重新绑定并经既有 API 记录来源帧、绑定独立
校准 owner。双平台最终各 1,599 项测试、516 个源指纹和 16 组实际原生标记一致；
详见 audit-0.7-visual-attempt-persistence.md 与 audit-0.7-visual-world-handoff.md。
持久化前置和 World 交接不是完整三流同步、物理动作或外部视觉调用；独占仿真
owner、资源/输入组合及完整子进程闭环仍按本认可方案继续实施。


第五实施检查点：既有 ONNX 输入职责内已实现固定 RGB8 读取/准备与独占双缓冲
API，实际 acquisition/model 线程组合完成文件→原生推理→记录重开的验收。
两端最终各 1,604 项测试、517 个源指纹和 17 组原生标记一致。见
 audit-0.7-visual-file-capture.md。显式运行入口、资源 owner、独占仿真动作、
三流同步与完整监督进程闭环继续按本认可方案实施；该 API 不代表摄像头资格。


第六视觉实施检查点（2026-10-03）：worker 已有显式 --vision-sim-file-check
单帧入口，native 验证后由模型线程读取/准备固定 RGB，保存原模板与显式
新仿真配置，真实推理后卸载并重开完整输入/输出。两端各 1,608 项测试、
518 个源指纹、26 项视觉过滤与 20 组原生/记录标记一致。详见
[有限文件入口验收](audit-0.7-visual-file-entry.md)。
这是 execution=unavailable 的输入检查：资源 owner、独占仿真动作、三流
持久化和完整监督闭环继续实施，原始愿景仍 active、整体估计约 62%。


资源生命周期检查点（2026-10-03）：已将原始租约授权期限与 native 工作
占用分离。固定三角色可在进入工作前原子保留，expiry 不回收仍占用的 slot；
模型部署协调资源默认要求显式 owner 释放。两端各 1,612 项测试、518 个源
指纹和原有 20 组视觉原生/记录标记一致。详见[资源保留验收](audit-0.7-retained-model-resources.md)。
这是有界 reservation metadata 的安全修复；独立视觉驻留预算、资源 owner、
独占仿真动作及三流进程闭环继续推进，整体仍估计约 62%，原始目标 active。


视觉驻留检查点（2026-10-03）：模型线程已接入独立固定预算和实际 CPU/
Memory 预留，60 秒授权到期后占用仍保留；卸载并销毁 backend/reader 后才
显式归还。两端各 1,616 项测试、519 个源指纹、30 项视觉过滤与 21 组原生/
记录标记一致。详见[视觉驻留验收](audit-0.7-visual-residency.md)。它是任务级声明准入与预留，
不是 RSS 限额或全进程多模型调度；独占仿真动作、资源历史、三流持久化及
完整监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉 World 启动准备检查点（2026-10-03）：已接入独占停止仿真 owner，
真实候选经完整来源帧和独立校准历史绑定，两份来源文件同步、关闭、回读
并复查原始有效期后才允许选择。双平台各 1,623 项测试、520 个源指纹、
34 项视觉过滤和 25 组原生/记录标记一致。详见[World 所有者验收](audit-0.7-visual-world-owner.md)。
它仍是 execution=unavailable 的启动准备，未发生运动；显式实体调用、
可信动作/停止与资源/三流监督闭环继续实施，原始目标 active、整体估计约 62%。


视觉来源重建检查点（2026-10-03）：准备成功前已从重开 World 记录独立
重建原始选择，并核对校准实际记录不晚于场景发布。八类外部信任替换及
较晚记录追溯接受均拒绝。两端各 1,625 项测试、520 个一致指纹、36 项
视觉过滤和 27 组原生标记。详见[来源重建验收](audit-0.7-visual-source-reconstruction.md)。仍无视觉动作/
外部实体调用，完整目标 active、整体估计约 62%，按认可方案继续推进。


实体调用协议检查点（2026-10-03）：固定消息头更新为精确 1.40，新增
独立 kind 33 的实体 ID/有限预算请求，原始 body 严格拒绝附加坐标、
重复及非 canonical 字段。普通 worker 实际 ingress 拒绝该消息，未
排入坐标 Move。双平台各 1,630 项测试、521 个一致指纹；现有视觉
36 项过滤和 27 组原生标记保持。详见[实体调用协议验收](audit-0.7-world-invocation-protocol.md)。
视觉运行模式与调用处理尚未接通，可信动作/停止和三流监督闭环继续实施；
原始目标 active、整体估计约 62%。


本地实体提议检查点（2026-10-03）：entity-only 请求已由可信 owner 解析
原始目录选择，并经独立 World Skill/registry bridge 形成 typed intent，
保留调用身份与精确预算，拒绝 foreign entity 和超过原始来源有效期的请求。
有限文件入口已走该提议路径，仍 execution=unavailable。两平台各
1,632 项测试、521 个一致指纹、38 项视觉过滤和 29 组原生标记；详见
[实体提议验收](audit-0.7-world-entity-proposal.md)。监督者 World 事件/时钟验证与实际权限/动作/停止
仍继续实施，原始目标 active、整体估计约 62%。


本地视觉仿真执行检查点（2026-10-03）：--vision-sim-run 已实际走通
原生视觉、World 意图、独立本地权限/安全、私有仿真动作、到达/停止反馈及
三流保存重开/因果回放。每次运行使用独立代际和时钟身份；超时、冻结时钟
与外来身份不能成功，原 Check 模式保持兼容。双平台各 1,638 项测试、
522 个一致指纹、44 项视觉过滤和 33 组原生标记；详见
[本地视觉执行验收](audit-0.7-visual-local-execution.md)。它是有限本地仿真，
监督会话与外部实体调用继续实施；原始目标 active、整体工程估计约 63%。


World 监督证据基础检查点（2026-10-03）：平台独立验证器现保留全部原始
World/校准事件和 Monotonic 时间，逐周期核对选择、权限、安全、permit、
命令、实际 Stop 与最终 receipt。原子批次存储限定 4,096 条/每批 13 条，
损坏批次不提交部分前缀且锁存拒绝；本地 Run 已在成功归档前采用。
双平台各 1,640 项测试、524 个一致指纹、46 项视觉过滤和 35 组原生标记；
详见[World 证据验收](audit-0.7-world-parent-evidence.md)。实际跨进程 World 调用与监督会话仍继续实施，
原始目标 active、整体工程估计仍约 63%。


World 实体入口检查点（2026-10-03）：transport 已有独立类型化 World lane，
保留原始接收时钟和实体/有限预算，严格原始 body 解码并复用发现、单次调用、
取消、心跳和 ACK 范围检查。实际 socket 收到的实体请求已在原生视觉 owner
测试中走原始 World 意图、实际仿真 Stop 和三流回放。双平台各 1,644 项测试、
525 个一致指纹、47 项视觉过滤和 36 组原生标记；详见[实体入口验收](audit-0.7-world-ingress.md)。
生产视觉 endpoint/控制 owner 和完整 supervisor 子进程组合继续实施，本轮
不声称已完成跨进程视觉监督；原始目标 active、整体估计仍约 63%。


World 会话安全接口检查点（2026-10-03）：领域执行器已支持 heartbeat 和
watchdog（含独立来源时钟），心跳不续期实体/permit，保留 Stop 空间，精确
会话到期形成停止后的非成功终态及 World 回放。双平台最终各 1,648 项测试、
525 个一致指纹；macOS 默认并发通过，Linux 默认并发首轮有两项原生期限
拒绝，最终完整验收使用两个测试线程，生产期限不变。详见[World 会话验收](audit-0.7-world-session-watchdog.md)。
真实视觉 owner/endpoint 的会话权限与控制信号组合继续实施，完整目标 active、
整体工程估计仍约 63%。


视觉 owner 会话控制检查点（2026-10-03）：独立可信会话范围、有界心跳/取消/会话结束与 watchdog 已在实际原生视觉/私有仿真 owner 中驱动 Stop，保留运动前缀、原始错误和三流终态回放；新增15类场景。双平台使用两个测试线程，各1651项/零ignored，526个一致指纹。真实 endpoint 信号接线和父进程成功证据 profile 扩展继续实施，未声称完成跨进程视觉监督。详见[视觉会话控制验收](audit-0.7-visual-session-control.md)。完整目标active，整体工程估计仍约63%。


视觉入口信号消费检查点（2026-10-03）：新增有界 Inbox，临界命令优先，保留原始心跳时间，任一入口生产者退出即终止会话。真实 socket 七类场景已驱动原生视觉/私有仿真运动后的实际 Stop 和三流终态回放；到期事件明确核对。双平台最终各1654项/零ignored、526个一致指纹，测试并发为2。测试接受状态来自可信组合，生产视觉入口与完整握手/子进程监督继续实施，详见[视觉入口消费验收](audit-0.7-visual-live-ingress.md)。完整目标active，整体工程估计仍约63%。


可启动视觉会话入口检查点（2026-10-03）：--vision-sim-session 已真实启动 worker 子进程，完成Hello、原生退休/持久来源后的发现、权限入场后的实体接受和会话停止归档。七类子进程场景与接受消息投递失败通过，终态由独立SDK executable重开回放并确认进程回收。双平台各1657项/零ignored、527个一致指纹，测试并发为2。短初始lease/heartbeat的成功证据profile、流式ACK与完整视觉supervisor仍未完成；未绕过现有成功验证器。详见[视觉会话入口验收](audit-0.7-visual-session-endpoint.md)。完整目标active，整体工程估计仍约63%。


World 会话成功检查点（2026-10-03）：独立启动授权/短初始租约/原始心跳证据 profile 已实现，真实视觉子进程持续心跳后实际到达、停止、成功归档退出，独立 SDK 重开确认 Completed / Verified。停止后入口线程在有界消费者释放前回收，控制不等待归档或通信。双平台各1659项/零ignored、528个一致指纹、45组原生标记，测试并发为2；流式父端 ACK 与完整视觉supervisor继续实施。详见[World 会话成功验收](audit-0.7-world-session-evidence.md)。完整目标active，整体工程估计仍约63%。


World 会话原子回执检查点（2026-10-03）：接收端新增最后一批与完整成功回执的原子验证/提交，失败不提交批内前缀、不返回 ACK 序号并永久拒绝重试；真实 socket 上完整原始历史逐批传输，最后回执通过后才发送精确 ACK。双平台各1661项/零ignored、528个一致指纹、47组原生标记，测试并发为2。控制时间为明确注入的原生fixture；production视觉批次发送、WorkerSession与完整视觉supervisor仍待接线。详见[World 原子回执验收](audit-0.7-world-session-receipt.md)。完整目标active，整体估计仍约63%。


视觉停止后入口检查点（2026-10-03）：正常成功路径在实际Stop之后发布受限内部停止状态，归档期间保留入口读端；状态应用后合法心跳不再续租或写控制队列，ACK路由保持可用，控制接收端直到入口线程回收后才释放。两项socket事务与真实视觉子进程回归通过；双平台各1663项/零ignored、528个一致指纹、47组原生标记，测试并发为2。内部确认不代表父端ACK；实际批次发送与完整视觉supervisor仍需接线。详见[视觉停止后入口验收](audit-0.7-visual-control-settlement.md)。完整目标active，整体估计仍约63%。


实际视觉流式交付检查点（2026-10-03）：显式 --vision-sim-session-stream 在实际Stop和归档校验之后发送全部原始World/物理事件，一次最多13项未确认，最后回执也须精确ACK；整个交付过程使用一个5秒截止时间，心跳和迟到ACK不能续期。真实子进程十二例含成功、缺失/错误/迟到确认，通信失败仍保留已停止完整归档，独立SDK回放通过。双平台各1663项/零ignored、529个一致指纹、48组原生标记，测试并发为2。父端当前仅验证批次保留，WorkerSession独立证据校验与完整视觉监督继续实施。详见[实际视觉流式交付验收](audit-0.7-visual-stream-delivery.md)。完整目标active，整体估计仍约63%。


World 父端绑定接收层检查点（2026-10-03）：固定独立启动预期，逐批复核runtime/generation/correlation及证据帧顺序，最后回执经完整profile原子校验后才返回ACK序号；任何拒绝保留原前缀并锁定失败。真实socket完整成功与外来身份/重放/损坏最终回执等拒绝场景通过。双平台各1665项/零ignored、530个一致指纹、51组原生标记，测试并发为2。production WorkerSession独立启动来源与实际World monitor继续实施，实际stream父端仍为retained_only。详见[World 父端绑定接收层验收](audit-0.7-world-bound-receiver.md)。完整目标active，整体估计仍约63%。


World 独立父端来源准备检查点（2026-10-03）：新增完整initial visual frame/calibration准备校验及按原始启动模板核对新generation、handshake clock、精确calibration变换的接口；真实视觉子进程测试父端在实体调用前已接入，既有独立成功/原子回执fixture改用来源构造。合法checksum/standalone结构下的来源替换、迟到记录、调用身份混用及模板策略替换均拒绝。双平台各1667项/零ignored、531个一致指纹、54组原生标记，测试并发为2。production WorkerSession调用/授权/初始lease时刻与完整视觉监督继续实施，实际stream物理父端仍retained_only。详见[World 独立父端来源准备验收](audit-0.7-world-source-preparation.md)。完整目标active，整体估计仍约63%。


World 入场前准备与实际父端完整回执检查点（2026-10-03）：生产stream child在入场前持久原始proposal/grant/lease并重开核对，I/O后按实际clock入场且原期限不顺延；真实子进程测试父端按独立template/source/call绑定，最终完整profile通过后才ACK，parent_profile已为independent_prepared。双平台各1671项/零ignored、534个一致指纹、56组原生标记；macOS并发2、最终Linux并发1。首次Linux并行旧场景超时及single-thread日志harness误判已保留，修正后完整复验通过，不宣称并发负载资格。production WorkerSession World monitor及完整视觉监督继续实施。详见[World 入场前准备验收](audit-0.7-world-pre-admission.md)。完整目标active，整体估计仍约63%。


生产视觉WorkerSession检查点（2026-10-03）：显式Supervisor启动经独立template/World/calibration准备屏障，普通会话与视觉实体调用互斥；生产monitor绑定原始入场前proposal/grant/lease，主动scoped heartbeat，原始最终profile原子验证后才ACK，成功完整drain/reap。真实五例覆盖成功、取消error与stationary terminal归档、已有文件、模型失败、peer template替换拒绝。双平台各1672项/零ignored、536个一致指纹、57组原生标记；macOS并发2、Linux并发1。非成功terminal流式证据、公开Agent/CLI与完整视觉supervisor入口继续实施。详见[生产视觉WorkerSession验收](audit-0.7-visual-worker-session.md)。完整目标active，整体估计仍约63%。


World终止profile检查点（2026-10-04）：独立cause、完整原World/admission/heartbeat/运动历史、reserved Stop命令/ACK/静止反馈与原Terminal回执严格校验；最终13项批次原子提交，缺失/外来/mixed/gap或失败不提交前缀、不返回ACK结果且poisoned retry。真实native来源+实际simulation owner五例扩展覆盖caller/session/shutdown/watchdog/renewal；决策clock明确注入，terminal transport尚未接线。双平台各1672项/零ignored、537个一致指纹、58原生标记；macOS并发2、Linux并发1。完整非成功流式交付、adopted/partial Stop、deadline/fallback失败及公开入口继续实施。详见[World终止证据验收](audit-0.7-world-terminal-profile.md)。完整目标active，整体估计仍约63%。


World终止接收层检查点（2026-10-04）：冻结独立scope/correlation/cause，复用身份、帧顺序与失败锁定保护；真实socket传输原生来源+实际仿真owner的五类完整停止记录，最终完整profile原子验证后才精确ACK。六类最终损坏、外来header与reader重建/重放均拒绝，保留原前缀且不发最终ACK。控制clock明确注入，生产终止sender/monitor仍未接线。双平台各1672项/37组、零ignored、537个一致指纹、59原生标记；macOS并发2、Linux并发1。完整目标active，整体工程估计仍约63%。详见[World终止接收验收](audit-0.7-world-terminal-receiver.md)。


实际视觉终止交付检查点（2026-10-04）：worker在完整证明Stop并保存/重开三流后发送原始终止事件，最多13项单飞，独立scope/cause父端最终严格验证后才精确ACK。实际子进程新增取消/关闭/watchdog完整交付及缺失/外来/迟到ACK拒绝，均保持stationary归档、独立SDK Terminal回放与非成功退出；5秒交付不被心跳续期。旧生产monitor仍拒绝最终终止结果，但准确保留任何实际prefix（可为空），不伪造完成。双平台各1672项/37组、零ignored、537一致指纹、61原生标记；macOS并发2、Linux并发1。首次专项非空prefix假设失败已保存，修正真实时序断言后完整复验通过；根因未宣称确定。生产terminal monitor及完整公开入口继续实施。完整目标active，整体工程估计仍约63%。详见[实际视觉终止交付验收](audit-0.7-visual-terminal-delivery.md)。


生产视觉终止监督检查点（2026-10-04）：生产World会话接收完整成功/终止结果，按实际已发出的可信取消/关闭请求冻结独立策略；原完整profile最终原子通过后才ACK。旧成功API对终止返回带完整原receipt/events的Typed Terminated error，实际退出仍为非成功。停止后迟到合法控制不会复活控制或重写实际成功；新增原dispatch/ACK之后、Observed之前取消的真实owner profile，必须有完整reserved Stop与静止反馈。首次回归与重复shutdown失败日志保留；确定性旧profile缺口已复现修复，不冒称已解释所有历史偶发失败。最终双平台各1673项/37组、零ignored，537一致指纹、67原生Worker测试/65行为标记；macOS并发2、Linux并发1，完整复验和独立验证器通过、专属容器已移除。adopted Stop/其他fallback、公开入口与长期愿景继续实施，整体工程估计仍约63%。详见[生产视觉终止监督验收](audit-0.7-visual-terminal-monitor.md)。


视觉普通停止接纳检查点（2026-10-04）：完整独立终止profile支持取消在原Stop ACK之后、真实反馈之前/之后到达；保留原World checks、原action、许可与反馈，不重复下发或消耗许可，结果仍为非成功。新增两例真实有界Inbox/原生来源/仿真owner与原socket原子ACK验证。收尾发现取消后记录的反馈仍须证明实际采样晚于取消；旧检查误收的确定性失败已保存，补齐时间关系后重新做完整双平台资格。最终两端各1673项/37组、零ignored，537一致指纹、67原生Worker测试/66行为标记；macOS并发2、Linux并发1。独立验证器通过、容器移除、源码仅变更两个既有文件。AlreadyStopping/其他failure、公开入口与完整愿景继续实施，工程总体估计仍约63%。详见[视觉停止接纳验收](audit-0.7-visual-adopted-stop.md)。


视觉普通停止期间watchdog检查点（2026-10-04）：独立终止profile支持原普通Stop ACK后、实际反馈后两个边界发生的原exclusive lease到期。严格保留原ordinary Stop与运行时独立reserved Stop、各自许可消耗/原目标/真实反馈和原SessionEnded终止；不删除或改写实际历史。真实有界Inbox/原生来源/仿真owner两例、socket原子ACK与四策略矩阵通过，原Stop目标/反馈替换与reserved Stop四类替换拒绝。旧Shape误拒绝稳定复现，修复后完整双平台资格与独立验证器通过：各1673项/37组、零ignored，537一致指纹、67原生Worker测试/67行为标记。macOS并发2、Linux并发1，专属容器及测试进程已回收，只变更两个既有源文件。AlreadyStopping/其他failure、完整公开入口与长期愿景继续推进，总体工程估计仍约63%。详见[视觉停止期间watchdog验收](audit-0.7-visual-watchdog-stop.md)。


2026-10-04 完整监督入口检查点：既有入口新增 `--vision-sim`，复用独立冻结
VisualSimulationLaunch 和原生产 World monitor，实体/期限调用与原三流录制
可直接运行。真实入口成功、目录不覆盖、错误模型无成功和独立 SDK Completed
回放已验证；双平台各1675项/37组、零ignored，68原生测试/行为标记和537一致
源码指纹通过独立验收。见[验收记录](audit-0.7-visual-supervisor-entry.md)及
[运行说明](visual-simulation-entry.md)。无 CLI→Agent/supervisor→runtime 依赖
变更，独立提案保持原状态；长期目标保持 active。


2026-10-04 任务期限失败检查点：原Policy任务期限与普通Stop最终验证期限的
Failed/DeadlineExceeded 完整交付已接入实际sender/生产monitor。独立profile
精确绑定原proposal deadline、原live lease、原source/calibration和受许可真实
Stop；原正常Stop不删除或冒称成功。真实生产100ms调用保留完整原始记录和
最终ACK，实际非成功回收并独立SDK Terminal回放。双平台1676项/37组、
69原生测试/70标记、537一致指纹，五个既有源文件变化；验收见
[任务期限记录](audit-0.7-visual-task-deadline.md)。其他未证明的失败组合继续
拒绝完整结果，独立依赖提案与长期目标状态保持原义。


视觉超时停止后续请求检查点（2026-10-04）：原任务期限触发的安全Stop期间，
合法心跳与AlreadyStopping取消/关闭/会话失联已支持完整原失败交付。最多两个
真实反馈边界轮询槽；取消后停止轮询，心跳按原lease规则核对，不救活原期限、
不扩展grant/source/permit、不重复Stop。原生矩阵五扩十三例，实际100ms监督
中的反馈前心跳误拒绝已复现修复；此前独立并发拒绝不冒称已解释。
最终串行双平台各1676项/37组、零ignored，69原生Worker项/72标记、537一致
指纹，两个既有源文件变化，独立验收通过且容器移除。详见
[后续请求验收](audit-0.7-visual-secondary-stop.md)。完整愿景继续active，
工程总体估计仍约63%，真实传感器/硬件与其他未证明失败组合继续推进。


World最终回执诊断检查点（2026-10-04）：拒绝原因现在区分原typed解码错误、
错误类型/互斥结果、缺失或过早回执、原action/目标/反馈/时间/结论/独立限值
不一致及封口。14类原生反例验证原前缀不变、无最终ACK和poisoned重试；原安全
条件未放宽。此前并发拒绝本轮未复现，不宣称根因已确定或修复。双平台各1677项/
37组、零ignored，70原生Worker测试、73标记、537一致输入指纹；五个既有源文件
变化，独立核验通过且容器回收。详见[回执诊断验收](audit-0.7-world-receipt-diagnostics.md)。完整愿景保持active，
工程总体估计约63%，真实相机/硬件与其他未证明失败组合继续推进。


视觉终止发送端错误保留检查点（2026-10-04）：原执行失败且终止proof拒绝时，
两个原typed cause现在同时保留，后续cleanup失败不会覆盖它们。原关闭、归档、
拒绝交付与非成功结果保持严格；有完整proof的原失败仍可交付，但不能称为成功。
成功和Local模式不读取终止交付proof。见[行为与最终验收](audit-0.7-visual-terminal-proof-errors.md)。
完整愿景保持active，真实相机/硬件与未证明失败组合继续推进。


视觉来源/授权期限边界检查点（2026-10-04）：新增九例真实原生来源、仿真owner
和独立scope验证，覆盖期限前/精确期限/后1ns以及三个原命令反馈阶段。期限前
保留真实受许可Stop与原任务失败；许可已过期时保留原FallbackUnavailable和
物理未确认，不能制造静止反馈或最终ACK。原权限、安全与接收规则未修改。
验收范围、首次失败和最终证据见[期限边界记录](audit-0.7-visual-source-grant-boundary.md)；完整愿景继续active。


公开视觉调用参数检查点（2026-10-04）：既有监督入口已接通可选EntityId和
100–5000毫秒协议期限，保留默认模板实体/四秒。实际owner仍独立检查原场景、
来源有效期及停止余量；双平台各1682项及六类实际入口检查通过。详见
[请求参数验收](audit-0.7-visual-request-options.md)。本变化在已认可入口职责内，
没有新增依赖或跨越独立CLI/host-replay提案。


视觉模型生命周期检查点（2026-10-04）：bootstrap职责内的vision_model.rs复用
既有ModelDeploymentManager，保留线程内输入读取器和一格完整原生输出证据，
加载记录同步后报告就绪，实际卸载/关闭后释放原reservation。无新crate、依赖、
公开模型控制或设备API。双平台各1684项及实际监督/独立三流回放通过，见
[生命周期验收](audit-0.7-managed-visual-model.md)。部署流与物理回放尚未联合，
现有SDK的model_deployment=not_evaluated保持原义。


视觉部署联合回放检查点（2026-10-04）：既有Agent归档读取职责新增独立有限
部署预期与联合回放，原候选/原推理区间、完整模型加载卸载和物理Skill调用
时间共同核对。没有新crate/模块/依赖，未跨越独立CLI/host-replay提案。
双平台最终串行各1685项和实际监督后的联合回放通过；首次macOS并发连接
中断根因仍开放。见[联合回放验收](audit-0.7-visual-deployment-replay.md)。


视觉入口采样检查点（2026-10-04）：在既有执行职责中真实入口先出队后读决策
时钟，保留原接收时间，拒绝真正未来的心跳。测试专用显式阶段时钟接口保留
原断言，新增回归直接使用生产入口。双平台各1686项及实际监督/部署联合SDK
通过，没有新模块或依赖。原EOF根因不作修复声明。见
[入口采样验收](audit-0.7-visual-ingress-clock.md)。


实际视觉文件原生重跑检查点（2026-10-04）：bootstrap职责内的私有
vision_replay.rs接通原请求/输入/结果、三流与唯一发布，再从原RGB/张量/完整
输出重跑冻结模型。原4096概率各自逐位和完整投影必须一致；已重算摘要的
错误输出也拒绝，原任务期限失败保持Terminal，全部记录只读且不产生新权限。
无新crate/依赖/领域接口，第三阶段的有限实际录制重现已验证。双平台各1688项/
37组、539一致指纹、83原生Worker行为标记及实际入口重放通过；Mac完成四项
Rust检查，固定Linux完成check/test，缺少格式/lint工具的事实保留。
见[验收记录](audit-0.7-visual-offline-replay.md)。公开Agent整合、真实传感器/
硬件与其他未证明失败组合继续实施，独立依赖提案和完整愿景状态不变。


视觉原事件查看检查点（2026-10-04）：既有SDK离线归档示例显式 `--events`，
三流及可选部署验证全部通过后逐条显示原事件、两种原时间/clock和完整因果
标识/payload。原流顺序、输出中断及命名路径兼容性均有行为验证；实际监督
记录由独立SDK逐条比较。双平台最终各1692项/37组、539一致指纹及84原生
标记通过，无新crate/依赖/合同接口。见[验收记录](audit-0.7-visual-original-events.md)。
公开Agent新依赖方案仍待独立认可，真实硬件及整体愿景继续实施。
