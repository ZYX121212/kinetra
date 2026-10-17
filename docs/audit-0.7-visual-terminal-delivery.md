# 实际视觉 worker 原始终止证据交付验收（2026-10-04）

## 实现与物理结果

在已认可视觉进程边界内接通 stopped-only terminal sender。实际 owner 必须处于 Terminal、没有event loss、保留原始terminal receipt，并通过上轮完整有限World/call/grant/lease/heartbeat/全部运动/ControlledStop/实际静止反馈profile检查。worker以自身可信执行历史选本地停止cause，不能把此本地检查称为父端独立授权；测试父端的预期cause来自原父端生命周期动作，独立固定后才读取peer证据。

复用原始source/calibration/proposal期望构造和13项单飞发送器。成功与终止都使用全部原ExecutionEvent，最后仅携带对应成功或non-success receipt。等待精确Episode/contiguous sequence/outstanding=0 ACK；整个交付使用一个5秒截止时间，心跳或迟到确认不能续期。不支持gripper completion进入此World发送器。

非成功路径仅在已完整证明停止后保持受限ACK/heartbeat接收端。内部ControlSettled按既有有界状态/status通道顺序发布，停止后的heartbeat不会续控制lease或填充控制队列。控制收件箱保留至入口线程回收，控制从不等待证明构造、文件、通信或服务。

三流归档保存、sync/关闭、重开逐项相等及runtime causal replay通过后才发送证据。未知/partial/adopted Stop、非支持失败profile、loss、未证明静止或其他异常仍关闭入口、保留原始错误并尝试归档。通信失败不会恢复控制、改写物理历史或把静止终态变成成功。即使最后终止ACK成功，原执行错误仍保留，child exit仍为2、stdout没有成功声明。Draining BudgetExhausted表示有限调用预算结束，不表示执行成功。

生产WorkerSession尚用成功接收器，不能把本轮sender称为完整生产terminal monitor。它可以保留并确认先前原事件，但会拒绝最后non-success receipt，返回错误、保持event_stream_complete=false，不暴露终止结果。下一步须处理真实成功/取消竞态并接通独立受信cause的完整监测。

## 实际子进程行为

扩展原actual executable事务从12至18例：新增CallerRequested取消、GracefulShutdown与exclusive watchdog的完整terminal流式交付，以及缺失/外来Episode/迟到ACK三类失败。实际Hello/discovery、原生prepare/retirement、独立启动模板/handshake/source/calibration、原实体调用与pre-admission元数据绑定均保留。

父端独立冻结scope/correlation/cause，经WorldSessionTerminalEvidenceReceiver原子验证最后完整profile后才精确ACK。成功交付的所有原始事件与child重开的原三流归档逐项相等；失败交付保留的原prefix也逐项相等，不允许下一个batch。停止后持续heartbeat仍不能续期5秒交付；所有终止场景确认实际movement前缀/最后stationary observation/正确原因和watchdog次数、非成功退出，并由独立SDK executable重开确认Terminal/World3/校准1。真实Monotonic时钟，新增六例没有注入控制时间。

修正原fixture中比较原事件的分支位置：先前完整成功case8被case>=7分支跳过，该比较现在对case8和三类完整终止交付实际执行。未改变产品验证规则或以标记替代实际断言。

真实生产Supervisor五例继续回归。取消时可存在准确的已保留原prefix，早到或未完成交付时可为空，但最终Terminal不被成功接收器承认；明确核对实际prefix（含空前缀）与原archive相等、last event/ACK一致、prefix中无Terminal、stream incomplete、未伪造terminal outcome和child回收。启动前文件失败仍无事件。保留原成功/失败标记并新增terminal legacy monitor边界证据。

## 架构与开发记录

仅4个源输入变化：worker vision_endpoint、vision_execution、vision_transfer及vision_tests。无新crate/依赖/schema/version；platform依赖方向不变。vision_execution.rs 701行仍负责唯一World设备owner的有限执行/终态证明及离线归档，vision_endpoint.rs 530行仍负责单次进程组合/停止后生命周期，vision_transfer.rs 101行仍负责停止后的有限单飞交付。超过500行作职责复核，不机械拆分；已认可边界无目录迁移。Vec/proof/archive有限分配仅在普通owner停止后，不能称为实时控制分配或硬实时保证。

开发首次提取期望构造时let-else结束符编译错误已修复。fixture新增参数命名/长度lint已修正，未放宽生产lint。旧supervisor取消测试仍断言retained_events为空，真实发送后正确失败；改为核对真实不完整prefix，不放宽最终成功检查。失败日志保存`/tmp/kinetra-terminal-sender-dev-*`。该失败留下唯一空的`/tmp/kvsm-30589-1`，确认空目录后已精确移除。所有修复后的目标测试和严格clippy通过；最终完整资格另行执行，不把dev失败称为通过。

完整目标active，整体工程估计仍约63%。生产terminal monitor、partial/adopted Stop/期限与fallback失败、公开Agent/CLI及完整视觉监督入口仍待完成；独立依赖提案状态不变。

首次macOS资格的完整workspace测试通过，随后并发2的原生专项在legacy monitor的“prefix必须非空”假设正确失败（65通过/1失败）。修正为核对任何实际不完整prefix与原archive完全相等，不降低最终profile/ACK/stream incomplete要求；具体空前缀的时序根因未确定，不把猜测当作证明。失败harness及日志保留`/tmp/kinetra-terminal-sender-first-qualified-*`。该失败留下空的`/tmp/kvsm-31831-1`，确认后精确移除。最终资格重新运行。


## 最终双平台资格

修正后macOS ARM64完整fmt/check/clippy/test、protoc35.1生成一致性和12 crate依赖元数据通过；Linux ARM64 locked/offline build/check/test、原生Worker66/Agent26/ONNX16及普通运动supervisor通过。两端各 **1672项/37组、零失败/零ignored**；**61组原生标记**精确匹配；**537个源/schema/模型/资产/template指纹**两端与当前源码一致。相对上轮终止receiver仅4个源输入变化，资格期间实现未变。macOS测试并发2、Linux并发1，未宣称并发负载、所有架构或硬件资格。

独立最终核验exit0，核对全部指纹、标记、测试计数、原始RGB/12288张量/4096完整概率、Check/Run拒绝及不覆盖、真实local Run与独立SDK重开回放。macOS generation `e21dfa89a561fb0c7800fc9b12c636fb`（2039物理事件）、Linux `ed544d10a92412671de048e6569fd0fb`（2291物理事件），各World3/校准1、Completed/Verified、model_deployment仍not_evaluated。此localRun成功回归与新增六例真实terminal executable/SDK证据分开记录，不冒称生产terminal monitor已完成。

本轮唯一owned容器 `e8aace3194639de5dfc972a3745b4128b68c5be40acaeb91159776b4ab92d162` 已停止、移除并独立确认不存在。全部开发与资格harness均终态，未遗留worker/supervisor/test executable或kvsm fixture root。失败资格记录保留，不把最终通过解释为已确定空前缀时序根因。

最终证据：

- `/tmp/kinetra-terminal-sender-qualified-verification.json`
- `/tmp/kinetra-terminal-sender-qualified-verification.log`
- `/tmp/kinetra-terminal-sender-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-terminal-sender-qualified-final-*.log`
- `/tmp/kinetra-terminal-sender-qualified-linux-*.log`
- `/tmp/kinetra-terminal-sender-qualified-mac.py`
- `/tmp/kinetra-terminal-sender-qualified-linux.py`
- `/tmp/kinetra-verify-terminal-sender.py`
