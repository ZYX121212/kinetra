# World 原始终止证据与原子最终批次验收（2026-10-03 至 04）

## 本轮范围

新增纯 platform 终止profile与最终批次原子保留接口，严格核对完整独立 World/call/session scope、原始运动、终止原因、reserved Stop及静止反馈。它们用于继续实现视觉非成功回执交付，尚未接入实际 terminal sender/生产 monitor。现有生产 WorkerSession 成功路径不变，非成功仍返回明确错误，不能把本轮纯验证接口称为已完成通信。

## 独立原因与原始历史

`WorldSessionStopCause` 来自可信父端生命周期事实，不从待验证回执复制。支持 CallerRequested、SessionEnded、Shutdown 的 ControlledStop，以及完整租约历史证明的 WatchdogExpired；Superseded、部分cycle、已发出Stop的adoption、其他failure/异常fallback未知profile一律拒绝。

`validate_terminal_world_session_evidence` 复用原完整 admission/source/call/authority/permit 检查，按原11项prefix、最多400个完整9项World cycle与原heartbeat位置检查全部历史。每个运动周期仍要求独立World/visual检查、原目标/命令、permit递减、device ACK、实际observation与活lease。所有事件保留原identity、sequence、Monotonic clock及recorded/evidence time；没有过滤World、删除heartbeat或重排。

取消原因与ControlledStop disposition必须精确匹配独立cause，cause发生时lease仍活。watchdog原session/lease截止须匹配完整有效renewal历史，detected不早于exclusive expiry，handled不早于detected且等于原recording time。终止receipt execution/intent/原因/occurred/recorded与原最后Terminal事件完全相等。

最后八项Stop证据严格为FallbackStarted、CommandAllowed、PermitUsed、WorldCommandPrepared、Dispatched、Acknowledged、Observed、FallbackVerified。Stop使用独立新action identity、原permit/subject/scope/resource/authority、单次剩余预算、原target、实际device/body/control frame；禁止非Stop、command finding、倒序应用或device反馈替换。实际velocity须stationary，Verified的fallback action/time须匹配该反馈与最后receipt。

reserved Stop允许在lease到期之后发生，但没有续期task/source/grant/permit；既有command field检查仍要求原permit有效。该profile不证明所有deadline/source撤回/fallback失败或在grant截止后停止情况，也不是认证、原生推理重跑、完整runtime causal replay或硬件安全资格。

## 原子保留

`WorldEvidenceAccumulator::retain_terminal_session_batch` 与成功接口保持独立：每批最多13项，总代际最多4096项，原序号从0连续、event id唯一、clock/execution/Episode与时间有界核对。完整最后Terminal必须携带且只携带对应non-success receipt；成功/gripper/mixed outcome拒绝。

最终批次先在普通父端建立有限trial历史并做完整独立终止profile，再整体提交、封存并返回最后sequence/terminal receipt。缺失、外来、提前、malformed、序号缺口、mixed outcome或最终profile失败，不提交批内前缀、不返回ACK结果且永久poison；之前保留前缀不变。完成后所有额外批次拒绝。

此接口没有socket/header/session认证。调用者必须先固定独立call/source/expected cause并验证frame/header，再发送ACK；实际scope-bound terminal receiver和传输尚待接线。

## 行为证据

扩展原真实native来源/实际simulation owner控制事务为五例：caller取消、session结束、独占watchdog到期、receipt-relative renewal后取消和主动Shutdown。模型prepare真实执行；随后owner决策时钟明确注入，不能称为真实墙钟terminal通信。原归档保存/重开及runtime三流回放继续通过；每例的期望source/calibration/proposal/grant/lease在控制之前独立固定。

每例完整terminal profile通过；所有不完整prefix拒绝。改写原lease、device、body frame、permit budget、终止cause，以及替换Stop为ApplyVelocity、外来目标、moving observation或错误fallback verified action均拒绝。所有原事件按13项保留到最后原子成功，额外批次拒绝；缺失receipt、外来execution receipt、mixed successful receipt、sequence gap四类最终失败保持原前缀、不返回ACK结果且retry poisoned。

标记明确 `adopted_stop=not_evaluated transport=not_evaluated`。原成功/receiver/真实production Supervisor和十二例executable/SDK测试继续回归，不能据此把新增纯terminal profile归入生产通信。

## 最终资格

macOS全部必需fmt/check/clippy/test、protoc35.1生成一致性与12 crate metadata通过；Linux ARM64 Docker locked/offline build/check/test、Worker66、Agent26、ONNX16和普通运动supervisor通过。两端各 **1672项/37组、零失败/零ignored**；原生视觉各66项、**58个标记**精确匹配；**537个源/schema/模型/资产/template指纹**两端与当前源码一致，资格期间实现未变。macOS同为ARM64，并发2；Linux并发1，不声明全架构或并发负载资格。

相对上一轮生产WorkerSession基线变化7个源输入：platform process/validation导出、world_validation/session/retention和新world_terminal，以及worker的原生终止行为矩阵。测试数量不变，原既有事务扩展到五例，并增加完整prefix与字段/最终批次拒绝检查。

独立最终核验脚本exit0：所有源指纹/58原生标记/两端测试计数、原始RGB、12288张量、4096概率、Check/Run拒绝与不覆盖、实际本地Run/独立SDK重开及确切容器不存在均核对。macOS localRun generation `d1327bab9ad453ed0d01641a6d275a12`（2039物理事件），Linux `d98a7469827b7b2f74888b1de24d33e4`（2327物理事件），各World3/校准1、Completed/Verified；model_deployment仍明确not_evaluated。这是既有独立Run/SDK回归，不把新增注入时钟terminal fixture称为实际通信。

唯一owned容器 `17f7dfb09a68ad384b8132d3bc6187aef3c4b2e59ecb2c50d0be156e7e1ad673` 已停止、移除并独立确认不存在。全部dev与资格harness已终态。上一轮记录的并行旧fixture超时没有被此结果解释为根因已确定。

最终证据：

- `/tmp/kinetra-terminal-profile-qualified-verification.json`
- `/tmp/kinetra-terminal-profile-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-terminal-profile-qualified-final-*.log`
- `/tmp/kinetra-terminal-profile-qualified-linux-*.log`
- `/tmp/kinetra-terminal-profile-qualified-mac.py`
- `/tmp/kinetra-terminal-profile-qualified-linux.py`
- `/tmp/kinetra-verify-terminal-profile.py`

## 边界与后续

platform仍仅依赖core/protocol，无新crate、依赖、live schema或protocol version。新增同一已认可process职责内world_terminal.rs（221行），负责有限原始终止profile；world_session.rs 308行、world_retention.rs 329行，仍各自负责同一有限session profile与原子保留；lease和cycle parser由原session父模块共享，无对外控制句柄。retention/source/public API保持窄接口。大型native fixture保留其集中行为证据例外。

开发日志保留 `/tmp/kinetra-terminal-profile-dev-*` 和 `/tmp/kinetra-terminal-inspection.log`。第一次五例检查中新增Shutdown的期望仍写为CallerRequested，验证器正确拒绝；修正独立fixture cause后五例通过，未放宽实际cause检查。私有lease直接访问编译错误与fixture命名/分号lint均修正。临时事件查看输出在最终源码中已移除。

下一步固定terminal frame receiver/cause、接入 stopped-only sender与生产 monitor，并继续处理task deadline、partial/adopted Stop及真实错误fallback证据。公开Agent/CLI与完整视觉supervisor入口、持续视觉和长期愿景仍未完成。完整目标active，整体工程估计仍约63%；独立依赖提案状态不变。
