# 公开视觉 Agent 实际 worker 检查点

日期：2026-10-04。状态：本检查点双平台资格通过；实际公共 supervisor 仍待接入。
沿用已明确认可的公开实际进程方案；完整愿景仍 active。

## 已实现的实际入口

worker 新增显式 `--vision-agent-sim`，沿用独立配置、固定原生库、冻结模型/RGB、
新记录目录和真实私有握手。模型验证、输入/完整输出留存、原生卸载及原 World
发布完成后，接受一次公共能力发现、一次 World 读取和一次公共调用。

LocalAgentService 返回可信本地 commissioning 时间、原有限来源 horizon 与
编译能力摘要。公共读取保留完整 record/source/version/time/validity 和 scene
revision；worker 同时核对自身实际当前时刻，不用请求中的历史时间证明新鲜度。
调用直接保留 SDK WorldMotionSkillRequest，全 selection、原请求时间/deadline
和 SDK 身份进入原可信 World owner。未新增坐标降级或 Agent 设备句柄。

SDK pending 由原唯一 owner 通过显式更短控制 lease 一次认领，继续原权限、
意图安全、命令安全、校准/来源及独立停止余量。控制仅使用原有界 ingress/egress
队列，不等待发现/读取/公共回复、原生模型、网络或文件。公开调用前的交换和
记录、完成后的公共回执留存均在实际控制段之外。

原三流与真实停止结果先落盘关闭重开；父端以独立启动模板、原公共请求与
SDK Accepted 绑定原完整准备及物理 profile，收到完整原始流后逐批精确 ACK。
仅在原停止证明、归档、控制 settlement 和精确最终 ACK 全部成功后，SDK 才
settle 原 invocation，输出公共回执，最后输出 Draining。没有最终 ACK 就没有
公共回执文件/帧；物理执行记录仍保留。Terminal 公共 Failed/Cancelled 不能
使原执行错误变成进程成功。

`public-agent-call.frames` 和 `public-agent-receipt.frame` 是分别关闭重开的
规范语义记录，保持原身份/选择/时间；它们不是原 socket 字节流或其 frame
sequence 的录制。公共/私有真实帧切换仍转移原 codec 所有权，保持原序号。

## 真实进程行为

新增原生实际 worker 测试以测试父端连接新 worker 可执行文件，共十一类场景：
成功、调用者取消、控制 watchdog、原任务 deadline、关停、错误 session、错误
Skill revision、同实体/坐标的外来 source、坐标参数降级、未来调用时间、缺少
精确最终 ACK。五类非法调用没有 owner Accepted、公共回执或物理 Episode；
这不把文件缺失当作实物停止证明。合法动作及终止均由原独立物理 profile 证明，
公共回执匹配原 invocation/execution 和实际物理 receipt 时间。

原记录由独立 SDK 可执行文件重新检查：成功及缺少 ACK 的已完成动作回放为
Completed；取消/关停/期限终止回放为 Terminal。原任务 deadline 不续命。
缺少 ACK 即使物理动作完成，公共成功仍被拒绝，worker 非成功退出且被回收。

## 编号隔离与 SDK 错误类型

独立父端验收发现默认 SDK execution=1 与原视觉推理 execution=1 冲突；原
来源隔离检查正确拒绝。新增 AgentEdge::new_with_identity_start，由可信启动
配置保留独立 execution/intent 起点 fd61/fd62，公共调用不能指定这些起点。
默认 new 仍从 1 开始。零起点具名拒绝；任一计数耗尽不推进另一个计数，也
不认领 invocation 槽。两个新增行为测试覆盖原完整 World 调用和耗尽拒绝。
没有修改来源/校准原身份或放宽父端完整 profile 验收。

LocalAgentService::try_new 的错误参数改为 EvidenceSource::Error，保留原具名
错误及原因链；不再把证据 provider 本身误当作错误类型。没有新增依赖、crate
或架构层；私有实现文件留在已认可的既有 owner/endpoint/test 职责之内。

## 尚未证明的范围

本检查点真实进程父端是测试组合，实际 supervisor 的公共新模式尚未接入。
旧 supervisor 内部实体模式的兼容资格不等同于新公共 supervisor 完成。
公共新模式仍需实际监督入口、更多历史 generation/协议故障/失联组合与原公共
回执缺失/篡改关联验证。当前无效公共调用关闭失败，不能宣称结构化错误帧已实现。
不涉及相机权限、实时采集、物理硬件、认证/生产网络或完整产品 UI。

## 最终资格与可核验记录

macOS 两线程、Linux 单线程各 1703 项/37 组，零失败、零 ignored。Mac 完成
fmt/check/clippy(-D warnings)/test workspace all-targets；固定 Linux 镜像完成
同范围 check/test。该 Linux 镜像没有 rustfmt/Clippy，不宣称在 Linux 运行了它们。
原 Agent 单元 56 项/原生视觉 27 项、ONNX 原生 16 项全部保留；Worker 146 项，
其中视觉 79 项、86 个原生行为标记。新增实际公开 worker 标记两端各恰好一次。
新增可信编号起点/耗尽用例在两端原始日志中确实 passed。

两端 542 份源码/合同/冻结输入指纹相同，检查前后不变。相对已合格双期限
检查点，15 个 Rust 输入变化：Agent service、runtime semantic agent 及其测试、
worker app/main/transport/transport_world/vision_bootstrap/vision_endpoint/
vision_execution/vision_motion/vision_tests 和三份既有职责内私有实现/测试文件。
protoc35.1 DTO 生成逐字节未变，十二 crate 机器依赖声明通过，无新外部依赖。

旧内部实体实际 supervisor 入口兼容检查两端 Verified/Stationary/Clean/reaped，
完整原始流和最终 ACK 均成功。Mac generation 为
0b2b968687b61aa719283d2bed0e9e05，物理 2404 条；Linux generation 为
83ab096299ecb0c3b22f66fb66df1f19，物理 2485 条。独立 SDK 默认/原部署联合回放、
原事件查看和原生全 4096 概率位/完整投影重现通过。它们是旧模式兼容检查，
与新增真实公开 worker/测试父端组合明确区分。

最终日志及 manifest：`/tmp/kinetra-public-agent-worker-qualified-*`。
独立验证器 `/tmp/kinetra-verify-public-agent-worker.py` 退出零，结果为
`/tmp/kinetra-public-agent-worker-qualified-verification.json` 和同名 `.log`。
专属 Linux 容器
3b7374427904cd9506dffcbfd8fe77418fb5d558b71012f0f1ba556899fef8fd
已停止、移除，独立核验确认不存在。Mac/Linux 驱动也均退出零。

开发期失败日志保留 `/tmp/kinetra-public-agent-worker-development-*`：证据
provider 错误类型、严格 lint、Darwin 接受 socket 继承 nonblocking、源/动作
execution 冲突，以及未来调用反例在公共 DTO 构造时已越过选择有效期。
最后一个反例已改为仍在原来源范围内、但晚于 worker 当前时刻的声明时间，
由实际 worker 拒绝；没有绕过公共 DTO 约束。失败原日志未删除或改写。

下一步继续已认可方案中的实际公共 supervisor 接入和相关故障/回执关联测试。
本检查点不把完整愿景或完整公开实际进程方案标为完成。

2026-10-04 后续检查点：新公开实际 supervisor/worker 入口已通过，含原
完整选择、独立物理验收/精确最终 ACK、公共回执匹配与回收。取消/关停/
任务到期保留非成功，独立新公开记录 SDK/原生4096位/全原事件检查通过。
双平台各1707项/37组、546一致输入。见
[实际 supervisor 验收](audit-0.7-public-visual-supervisor-process.md)。
继续公开新模式故障/公共回执丢失及篡改矩阵，原完整愿景仍 active。
