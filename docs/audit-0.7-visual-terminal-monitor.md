# 生产视觉终止监督与完成竞态验收（2026-10-04）

## 实际结果、独立策略与原子确认

生产World monitor现在使用同一个有限结果接收器处理完整成功和可证明的非成功终态。`WorldSessionStopPolicy`有四种可信父端策略：仅独占watchdog、已发送caller取消、已发送shutdown、两者均已发送；每种仅允许完整原lease/renewal证明的watchdog，后面三种另允许对应的原CallerRequested/Shutdown。不能从peer receipt选择策略，不能把排队取消当成已经执行。

原source/calibration/proposal/grant/初始lease与call/correlation继续由独立launch与原pre-admission元数据固定。父端首次消费物理frame前，仅按已成功写出的可信生命周期请求冻结策略；该接收器之后不可变。所有策略都允许经原完整成功profile证明的实际完成，以处理“取消已发出，完成实际先发生”。CallerRequested或Shutdown只有对应已授权策略能通过，其他SessionEnded、Superseded、失败/adopted Stop及未完整见证的命令profile一律拒绝。

`WorldSessionOutcomeEvidenceReceiver`沿用原frame kind/runtime/generation/correlation、跨reader reset序号、poison/seal保护，原存储最多4096事件、13项每批。最终VerificationCompleted/Terminal分别且必须携带唯一对应receipt，mixed/缺失/提前/外来/malformed或不许可原因拒绝；完整最终history和profile原子验证后才提交并返回typed EventSequence/结果。任一失败不提交批内前缀，不返回ACK token，保留此前原history并锁定失败。最多评估三个有界terminal profile，均在普通父端，控制不等待。

生产monitor另外核对consuming Episode不能alias原World/calibration来源，再精确ACK。最后结果为原SupervisedInvocationOutcome Verified或Terminated，保留完整原events与receipt，stream_complete表示证据完整，不能把它等同于任务成功。`PendingWorld::wait_outcome`与`WorkerSession::invoke_world_outcome`返回此typed结果；旧`wait`/`invoke_world`成功API对真实终止返回携带完整receipt的InvocationError::Terminated。已验证终止仍自动按原call scope drain，真实child exit2被记录为ExitCode(2)，不能叫Clean或Verified。

## 停止后迟到控制

修复World stopped-only通信竞态：ControlSettled后迟到的合法caller cancellation仍精确检查原correlation/invocation，核对后忽略；同连接的合法GracefulShutdown为停止后的管理请求，继续既有原call自动drain。两者不填充或重建已退休critical/lease通道，不重新控制、续租、重写物理history或报告取消已经应用。心跳仍只是transport keepalive，ACK继续保留。外来call/invocation/session、duplicate/foreign settlement、新调用等仍拒绝。

改变只适用于World lane，坐标/gripper的原settled控制限制不变。所有原framing/version/sequence检查保持，未新增wire成功或取消标记；完整实际物理证据决定结果。内部状态保持有界并有原顺序，读端在回收前持有，控制不等待AI/文件/网络/遥测。

## 行为证据与明确范围

扩展真实原生来源+实际仿真owner六类终态，在明确注入控制时间的fixture中核对四种独立策略、原始caller/shutdown只对授权策略通过、watchdog对全部策略通过、未授权SessionEnded拒绝；缺失/mixed/外来最终receipt不提交prefix且poison。新增真实owner成功history测试在四种策略下均保持实际Verified，包含最终封存、无效配置、外来headers和reader reset拒绝。该组合测试不能称为真实网络取消应用。

实际executable从18扩为19例：新增实际Stop之后发送原scoped取消和不同management correlation的shutdown，再准确ACK完整成功history。实际Monotonic时钟、真实模型退休与worker进程，原事件与原archive逐项相等、完整成功receipt和独立SDK Completed/Verified通过；不生成假的CancellationRequested。既有六类terminal交付/坏ACK及SDK Terminal回放继续通过。

生产Supervisor fixture从5扩为6例：正常调用经wait_outcome返回Verified；caller取消由verified-only wait返回Typed Terminated error，完整Terminal receipt/events与原archive相等、最后ACK一致、stream complete、ExitCode(2)、原stationary反馈和回收均核对。新增实际session.shutdown并发等待：独立发送关闭请求，wait_outcome返回Shutdown终止，原events/receipt/最后ACK完整、自动按原call drain与exact cleanup通过。invoke_world_outcome的one-shot预算拒绝同步API有行为覆盖。现阶段没有故意停止生产monitor heartbeat来强制watchdog；watchdog策略的证明来自原始owner策略矩阵与真实executable watchdog/SDK场景，不能冒称该生产故障注入已做。

World ingress socket matrix从6扩为9例：退休control consumers后合法late取消/不同管理correlation shutdown/keepalive仍允许ACK，外来invocation/correlation继续拒绝，均无控制复活。

## 架构与开发记录

只在既有已认可的process/worker职责内修改，无新crate、依赖、文件模块树、schema或protocol version。platform仍仅依赖core/protocol，不新增runtime/设备/模型访问。原成功与严格独立单cause receiver API保留；新增race receiver同用私有header guard，不能在构造后切换可信策略。

world_retention约486行、world_receiver313行、World monitor252行各维持有限保留/身份绑定/进程编排；session公开契约约859行、World独立校验605行/终止265行，transport原共享适配器约1527行保持其旧集中协议/state职责。超过500/1000行已复核：此次变化局限于同一公开等待契约和唯一有界wire adapter，不把domain rule塞进transport，不机械拆分已认可模块；大型fixture保留集中行为证据例外。

开发首次测试使用不存在的ExitClass::NonZero，修正为现有ExitCode。文档backtick、fixture分号/匹配与长度lint均修正，生产严格clippy未放宽。检查已终态的旧handle一次返回Unknown process id，未重启该检查、未把它认作实现失败。开发日志保留`/tmp/kinetra-world-monitor-dev-*`。修复后的全部五类目标测试、额外真实shutdown和严格clippy通过；完整资格另行执行。

完整目标active，整体工程估计仍约63%。adopted Stop、task deadline/其他fallback失败、公开Agent/CLI和完整视觉监督入口、长期愿景仍未完成。原独立依赖提案状态不变。


## 完整回归中发现的停止边界

首次macOS全工作区检查在真实caller取消场景失败：134个worker测试中133通过，测试没有得到预期Typed Terminated。原归档与停止已有，但最初没有打印原错误及尾部，不能把该次根因声称已经直接确证。失败日志保存在`/tmp/kinetra-world-monitor-first-qualified-*`，Linux尚未启动。随后完整native两线程专项通过；重复生产fixture四轮通过后shutdown报EvidenceInterrupted，保存在`/tmp/kinetra-world-monitor-dev-repeat-4.log`；它也未捕获原尾部，新增两种失败诊断以防再次丢失。没有延长生产期限或调整取消/关闭时机。

新增第六个实际owner场景在明确注入时间下，让取消精确落在完整八项命令/ACK之后、Observed之前。旧终止profile稳定报Shape，证明此前要求所有命令必须已有反馈存在真实契约缺口；见`/tmp/kinetra-world-monitor-dev-partial-original.log`。修复只允许紧邻原cause的最后一个完整八项ApplyVelocity命令，可有一个经原lease规则校验的边界heartbeat；此前所有周期仍完整。共享私有world_command核对原World/Visual检查、policy、安全判定、permit计数/状态、原intent/target/device/时间和ACK、非零唯一action与有限速度，然后再检查原cause与全套reserved Stop/真实静止反馈/原Terminal。不能补造缺失运动反馈、删除事件、接纳无ACK命令或adopted Stop。成功profile继续要求真实Observed。

第六场景原三流SDK回放、同原scope/cause的socket/ACK、四策略矩阵、原子最终批次、所有不完整prefix、原目标替换/Stop替换/ACK类型替换拒绝均覆盖。专项修复后通过与严格clippy通过，源码冻结后重新执行完整双平台资格。修复的确定性缺口与此前两次未捕获尾部的进程失败分开记录，不声称它解释所有历史偶发问题。


## 冻结源码的最终资格

最终macOS四项必需门禁全部通过：fmt/check/clippy/test；protoc35.1生成一致性与12-crate架构metadata检查通过。macOS与Linux locked/offline全工作区各 **1,673项/37组，零失败、零ignored**，native Worker各 **67项**，逐项核对 **65条且各出现一次** 的原生行为标记，未出现skip。Linux另外原生Agent26项、ONNX16项通过；普通原生model supervisor仍为Verified/stationary/Clean/reaped。Mac并发2、Linux并发1，两个平台顺序执行，不宣称并发负载资格。

独立验证器比较两次冻结前后与当前 **537个一致SHA-256**；相对上一终止sender资格只变化11个源文件，均在既有platform process/worker职责内，schema/模型/模板及依赖不变。独立验证器exit0，报告为`/tmp/kinetra-world-monitor-qualified-verification.json`；完整日志`/tmp/kinetra-world-monitor-qualified-{final,linux}-*.log`、manifest与脚本均保留。

分开的实际Run与SDK回放：macOS generation `cedde86a71e0447f85f531f5a60a7743`、物理2210项；Linux generation `1cb3efe120d225a4e539eb539feb25d7`、物理2318项。各World3/校准1，重开后Completed/Verified，scope明确world-calibration-physical、model_deployment=not_evaluated。这些是成功Run回归，不冒称它们是上面的取消终止fixture或完整ModelDeployment回放。

本轮专属Linux容器`3e0a7906a4fd47391423cab9682375833a4789010e845e89d5ba0089b176203f`已经stop/remove并独立inspect确认不存在。验证器再次检查源指纹和容器状态，以及成功/拒绝入口、实际记录字节及有界回放。此前失败留下的原始日志保留；owned空root按准确路径清理，未批量删除用户文件。

本检查点完成生产World终止监测与一个原始dispatch-before-observation停止profile。它不等于所有fallback/adopted Stop、公开Agent/CLI、完整视觉supervisor入口、真实camera/hardware或认证跨机入口已完成。完整愿景goal保持active，总体工程估计仍约63%，测试数量不是完成百分比。
