# 公开视觉 Agent 实际 supervisor 检查点

日期：2026-10-04。状态：本检查点双平台整仓库及新公开实际入口资格通过。
沿用已明确认可的公开进程方案；完整愿景继续 active。

## 实际入口与责任

supervisor 新增显式 `--vision-agent-sim`，与旧 `--vision-sim` 互斥，沿用六个
绝对路径、原有限实体/时长选项、新目录以及独立启动模板。VisualSimulationLaunch
新增 new_agent 选择既有 worker 的公开模式；来源、模型、唯一仿真设备和原停止
执行器均留在 worker，不转移到父端或 Agent。

实际父端复用原私有握手、编译能力摘要及原 generation/clock/session，然后
完成一次公共 SessionAccepted、发现和 World 读取。公共能力逐字段等于独立
编译 manifest 加允许的 World profile；原语义 horizon 必须等于独立来源与
校准有效期的交集。准备时间不能早于原 World 发布，原 Monotonic clock 不变。

VisualAgentDiscovery 返回公共准备、已校验的能力以及原 World wire response。
platform 仍只依赖 core/protocol，不重复 Agent 的状态语义实现；raw response
不是 domain state。实际 supervisor 用 Agent SDK 解码原响应，选出原 record
和 scene revision，形成完整 AgentInvocationRequest。父端监控器再与独立
准备的 publication 逐字段比较，不能由同实体的新坐标/来源代替原 selection。

WorkerSession 新增 start_agent_world / invoke_agent_world，使用原单次调用槽，
有界物理回复和有界公共回复各一槽。PendingAgentWorld 的取消句柄仍不包含
设备权限；等待只在普通父端。公开模式拒绝旧 entity-only、坐标或 gripper
入口，重复调用拒绝。新结果保留原 request、实际 Accepted、实际公共 receipt
和完整独立物理 outcome 四者。

## 原事务与公共回执

实际监控器发送原公共请求，读取 SDK Accepted 并核对原 session/invocation/
execution/request time，再用 bind_agent_session 绑定原完整持久准备。随后
复用原 heartbeat/cancel/shutdown、独立完整 physical profile、逐批原记录和
精确最终 ACK，不增加另一套物理安全或动作执行实现。

物理最终 ACK 后，父端仍必须收到公共 receipt，且其身份、原物理 receipt
时间、实际成功/取消/watchdog/任务期限结果、完成步数全部一致，才返回联合
结果。公共 receipt 不负责重新证明物理结果；物理结果不代替缺失的公共 receipt。
错误类型保留原 protocol 原因链，提前回执、非预期帧、缺失或不一致均不能
走联合成功路径。原 codec 序号保持连续；监督统计把公共准备的原三入/两出
帧计入原 handshake/discovery 之后，没有重设 reader/writer。

实际 CLI 总是完成监督收尾并回收子进程，才显示最终公开成功结论。物理
Verified、匹配公共 Succeeded、完整原流/最终 ACK 和 Clean/reaped 全部成立
才以成功退出；DeadlineReached/Cancelled 等实际终止仍非成功退出。

## 当前行为证据

新增真实生产父端 API 测试：成功、调用者取消、关停及任务到期。均核对原
完整 request、SDK Accepted、公共 receipt 与物理 execution、原规范记录关闭
重开、完整最终 ACK、独立物理 outcome 和子进程回收；公开模式拒绝旧调用
旁路及重复调用槽。

新增真实 supervisor 可执行文件测试：成功、任务到期、未知实体和旧目录
防覆盖。到期时原物理 Terminal 与公共 DeadlineReached 同时保留，完整 ACK/
回收不等于任务成功；重复运行不会改写原 Episode。

另两项 metadata-only 行为测试覆盖公共 receipt 的七类替换：session、
invocation、execution、outcome、terminal time、completed count、clock，以及
替换 Accepted、未完整物理流和原 protocol 错误原因链。合成 fixture 明确仅
证明关联规则，不是实际物理停止证据；真实停稳由上面的独立原 profile 证明。

## 保持的范围

复用同十二 crate 和已认可的职责，platform 仍为 core/protocol-only，supervisor
没有直接 runtime 依赖。三份私有 parent commissioning/session/join 实现及一份
真实 supervisor 测试位于既有责任内；没有新增架构层或生产外部依赖。

本检查点实现真实公开 supervisor/worker 路径，不将冻结 RGB/独占仿真替换为
实时相机/真实机械设备，也未完成 UI、持续自主感知/任务重规划或完整愿景。
仍需新公开模式的更多历史 generation/协议故障/进程失联及实际公共回执
丢失/篡改故障矩阵；原内部模式的这些检查不能冒称公开新模式同范围完成。

## 最终资格

macOS 两线程、Linux 单线程各1707项/37组，零失败、零 ignored。Mac 完成
fmt/check/clippy(-D warnings)/test workspace all-targets；固定 Linux 镜像完成
同范围 check/test。该镜像没有 rustfmt/Clippy，未宣称在 Linux 运行这两项。
原 Agent 单元56项、原生视觉27项和 ONNX 原生16项全部保留；Worker148项，
其中视觉81项、88个原生行为标记。新增实际公共 supervisor API/可执行文件
标记两端各恰好一次；新增两个公共 receipt 关联用例在原日志中明确 passed。

两端546份源码/合同/冻结输入指纹相同，检查前后不变。相对已合格公开 worker
检查点，共13个 Rust 输入变化：platform process/session/supervisor/validation/
visual 及其既有 invocation/world 事务、supervisor main、worker 原公开进程
测试，加三份既有 parent 责任内私有实现与一份真实 supervisor 测试文件。
protoc35.1 DTO 生成逐字节未变，十二 crate 机器依赖声明通过，无新外部依赖。

新公开实际入口两端均 Verified/Stationary/Clean/reaped，公共 Succeeded 与
独立物理证据匹配，完整原始流及精确最终 ACK 成功：

| 平台 | 原 generation | 原物理事件 | 原请求/期限 ns | 原物理及公共终止时间 ns |
|---|---|---:|---|---:|
| Mac | 5b974245da298520fcb7be673c3a6a12 | 2368 | 93037125 / 4093037125 | 3314377333 |
| Linux | 0b45565a962bb7014e1aca99367a5b22 | 2458 | 38033208 / 4038033208 | 3249867252 |

新公开记录的独立 SDK 默认/原部署联合回放、全部原事件查看、原生4096概率位
和完整投影重现均通过。两端另分别核验公共规范调用/Accepted/receipt 文件的
固定 header、原 runtime/generation/correlation、规范记录 sequence、相同
session/invocation/execution、原请求时间、原期限、公共 terminal time 与
实际 VerificationCompleted 事件。Mac 全部2372条、Linux 全部2462条原事件
保持各自原流顺序；不推断跨时钟或跨流排序。

新入口资格与旧内部实体入口兼容检查分别执行、分别留日志。原文件 Check、
本地 Run、旧 supervisor、默认/部署 SDK、原生重现和原事件查看均继续通过。
离线原生重现保持原历史时间，既不触发新的执行，也不形成新的任务成功。

最终日志/manifest：`/tmp/kinetra-public-agent-supervisor-qualified-*`。
独立验证器 `/tmp/kinetra-verify-public-agent-supervisor.py` 退出零，结果为
`/tmp/kinetra-public-agent-supervisor-qualified-verification.json` 与同名 `.log`。
专属 Linux 容器
fc5dbacee60994fc338558ae86b811712c121abdb7e8fabac7b18afbad39de1c
已停止、移除，独立核验确认不存在。Mac/Linux 两个资格驱动均退出零。

开发期错误日志保留 `/tmp/kinetra-public-agent-supervisor-development-*`：
私有实现可见性、类型/具名错误链、严格 lint、编译尚未成功时调用旧 binary、
以及公共准备应沿用原发现 correlation=u128::MAX，而不是私自采用握手编号1。
最终修复保留原关联编号与 codec 状态，没有放宽匹配或重设 reader/writer。
最后定向真实 API/CLI 测试和整仓库双平台检查均通过，原失败日志未改写。

下一步继续新公开进程的故障/回执缺失与篡改矩阵；完整愿景保持 active。


2026-10-04 后续检查点：公开实际进程最终回执故障通过一个透明控制及十三
个真实传输故障场景；原停稳/最终ACK和原Completed记录保留，破坏的公共
回执不能返回联合成功。借用Event ID消除重复扫描中的整份事件复制，规则
和生产期限不变。双平台串行各1709项/37组、547一致且不变输入；独立新
公开入口、SDK/原生4096位/全部原事件通过。并发失败因果定位仍未完整完成。
见[真实传输故障验收](audit-0.7-public-visual-wire-faults.md)。完整愿景仍 active。
