# 视觉任务期限失败的完整监督证据

原视觉任务超过自身期限时，已有运行时执行真实受许可 Stop、保存/重开三流并
回放 Failed/DeadlineExceeded；但 stopped-only sender 只接受取消和 watchdog，
监督入口因此不能获得完整原失败回执。本轮接通原任务期限的失败交付和生产
监督，不改控制执行、设备、任务/传输期限或模型/输入。

## 原始证明与失败语义

独立 WorldSessionStopCause 增加 TaskDeadlineExceeded，固定父端 stop policy 的
四个分支都允许这一完整证明。任务 deadline 必须精确等于原独立 proposal，
检测必须在该边界或之后，记录时刻和原 Failed receipt 必须一致；原 lease 及
所有合法 renewal 必须证明检测时仍存活。不能把其他 policy 期限、permit
失效、watchdog、取消或其他 failure 改名为任务超时。

策略阶段保留原 Policy/DeadlineExceeded。普通 Stop 已派发、在其反馈前/后
越过任务期限，最终验证保留原 Supervisor/DeadlineExceeded：正常 Stop 必须
是最后一个完整的原命令周期，具有原 World/Visual checks、permit、ACK 和真实
stationary 反馈；允许最多一个原规则检查的边界 heartbeat。原最终 World/Visual
verification 检查在原 detected_at 上同独立 source/calibration 完整重算，两个原
intent 和 source 版本/投影/时间都不能替换。把普通 Stop 换成零速度运动命令也
不能进入该验证阶段。成功路径的原 deadline 检查保持不变，只提取既有私有
source-check 比较，绝不放宽正常命令期限。

随后新 reserved Stop 必须保留独立 action、command safety、许可消费、原目标/
设备/body、dispatch/ACK、真实静止反馈及 FallbackVerified，最后保留原 Failed
receipt。原普通 Stop 不删除、不改作成功或取消接纳，不补造反馈、不复用许可。
其他未知失败继续拒绝完整交付。父端最终完整验证保持原子，缺少/mixed/foreign
receipt、不完整前缀、错误 scope 或 Stop 不能产生最终 ACK，失败后保留原 prefix。

## 行为覆盖

新增真实原生来源/仿真 owner 的五例：精确任务期限、期限后一纳秒、普通 Stop
ACK 后而 feedback 前、feedback 后、最后验证前的合法独占 lease 续期。每例均
经实际一槽 Inbox、独立原 scope、原始三流 save/reopen/replay、真实 socket 精确
ACK 和四个独立 outcome policy 的最终原子/poison/seal 矩阵。测试控制时间明确
注入，不冒称所有精确边界都是经过同等真实墙钟时长的生产故障注入。

反例保留原 header/history，只替换 deadline、检测时间、stage、receipt category/
reason、lease、fallback trigger、目标或 moving feedback；最终 source 两个 intent
分别替换、普通 Stop 转零速度运动命令也被拒绝。完整原始前缀不可能提前成功。

生产 WorkerSession 矩阵六扩七例：原真实监督进程调用一百毫秒任务，实际单调
时钟期限到达，原 session 保持存活，没有人为取消或 watchdog。原 typed Failed
receipt/events 同归档全量一致；最后实际 ACK 与事件序号一致，实际 stationary、
子进程非成功 exit2/reaped，独立 SDK 关闭/重开后回放 Terminal/DeadlineExceeded。
这是真实生产 monitor 的期限交付资格；普通 Stop 精确边界仍以上述注入矩阵为限。

## 架构和开发记录

仅既有 platform world_terminal/world_retention/world_validation、worker
vision_execution/vision_tests 五个源文件变化。无新 crate、模块树、生产依赖、
schema、模型、输入或模板变更。platform 仍仅依赖 core/protocol；所有证据检查
和 ACK 等待都在实际控制结束后，不给模型或 Agent 设备句柄。

原 native 日志 /tmp/kinetra-task-deadline-dev-original-profile.log 证明原完整
30项历史具有真实 Stop 和原 Policy 失败，但 sender 返回 Contract(Incomplete)。
基础修复后专项通过；扩展五例原边界/普通 Stop/续期矩阵通过，71.82秒。
开发曾使用私有 scope 字段、错误 LeaseCommand 类型/不存在的 valid_until 字段，
改为原独立值及真实两字段 LeaseHeartbeat；未更改接口或队列容量。严格 lint 的
case 整数转换改为 checked conversion，未放宽检查。新增最终 source/normal Stop
反例及真实监督例后，冻结整个最终源树执行完整验收。

world_terminal 为498行，单一有限原始终态证明职责；私有 source_checks 在原
world_validation 内复用，不改变模块树或正常 deadline 语义。集中大型 fixture
保留测试例外，新增公开 cause 的行为由正/反原生矩阵覆盖。

完整愿景 goal 仍 active，总体工程估计约63%。真实 camera/hardware、其他失败
profile、跨服务认证及独立 CLI/host-replay 依赖提案仍未因此完成。

## 最终冻结验收（2026-10-04）

macOS 强制 fmt/check/clippy/test 全部通过；protoc35.1 生成一致性及12-crate
架构元数据检查通过。macOS/Linux 全工作区各 **1,676项/37组，零失败、零ignored**。
原生 Worker 各 **69项**，独立验证器核对 **70条行为标记各出现一次**、无跳过。
Linux 原生 Agent26项、ONNX16项及普通原生模型监督入口回归保持通过。
macOS 并发2、Linux并发1，不宣称并发负载或硬实时资格。

两端与当前 **537个源码 SHA-256 一致**。相对上一完整视觉入口验收仅上述
五个既有源文件变更；配置、模型、RGB、proto、Cargo图保持冻结。
独立验证器退出零，报告 `/tmp/kinetra-task-deadline-qualified-verification.json`，
脚本、source manifest、日志 `/tmp/kinetra-task-deadline-qualified-{final,linux}-*.log`
及原失败/开发记录保留。最终五例及新增最终 source/普通 Stop 反例在两平台完整
冻结树均通过；原生 Worker 矩阵 macOS227.86秒、Linux337.38秒。

分开的正常视觉监督入口回归：macOS generation
`e728ab85dba3765610f2f23ddd52a86f`、物理2278项；Linux generation
`54de9b228ac8c0e758aa6e36f076831f`、物理2404项。两端 World3/校准1、
Completed/Verified、stationary、完整最终ACK、Clean/reaped。它们是正常入口
回归，不能冒称本轮任务超时 fixture。回放范围仍为 world-calibration-physical，
model_deployment=not_evaluated。

专用 Linux 容器
`7b407e52390fdc4031f6331c186103d44a5df3cbf1c734ea76fb21e67fdccd5a`
已停止、移除并独立确认不存在；无剩余 kvsm fixture root 或本轮执行/验收进程。
完整愿景 goal 保持 active，本检查点不声称真实硬件或所有失败组合已完成。
