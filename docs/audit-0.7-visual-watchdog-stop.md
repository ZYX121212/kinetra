# 视觉普通停止期间 watchdog 终止验证（2026-10-04）

## 实际行为与完整证据

当原普通Stop已经派发、尚未Observed或已Observed但尚未最终验证时，原独占lease到期仍执行既有独立watchdog兜底Stop。此次不改运行时/设备行为：原普通Stop与新FallbackStarted/permit/WorldCommandPrepared/ACK/实际stationary反馈/FallbackVerified/原Terminal都保留，实际SessionEnded/watchdog原因不能改叫成功或取消接纳。

独立终止profile现在允许紧邻原WatchdogExpired的最后一个普通Stop：八项原dispatch witnesses可尚无反馈，或九项完整周期必须包含stationary反馈；最多一条原规则校验的边界heartbeat。原普通Stop仍需全部原World/Visual checks、policy/command safety、permit余额/state、非零唯一action、原intent/target/device/body、原ACK以及有效原lease。它不能出现在更早周期后再恢复运动。其他cause不能使用此例外；原caller cancellation adoption仍走自己的精确profile。

watchdog必须由原initial lease/合法原renewal证明exclusive expiry，保留原session、valid_until/detected_at/handled_at，并严格匹配原receipt。新reserved Stop必须有不同action、独立许可消费、实际静止反馈与最终验证；来源/grant/permit不续期，不删除原ordinary Stop、不补造缺失反馈。final ACK仍以完整profile原子校验为前提；现有四种可信stop policy都只在此完整原watchdog证明下允许终态。

## 行为证据

原native来源/真实仿真owner矩阵八扩十例。两个新例都先从独立template/source/calibration/call固定预期与原4秒lease，实际一槽Inbox持有critical/lease生产者。在原ordinary Stop ACK后、Observed后两个边界，将明确注入的控制clock推进到原exclusive lease deadline，不伪造取消或SessionEnded请求。实际watchdog产生自己的reserved Stop，command/permit总数是原成功参考数量加一，真实Stop数量为二，原Terminal原因SessionEnded。原来源模型、停止执行、关闭归档与三流因果回放保留。

两个新完整history经独立原scope的socket逐批精确ACK、原子最终receipt校验与四策略矩阵；全部不完整prefix、缺失/mixed/外来receipt、poison/seal、错误cause/lease/device/body/permit仍拒绝。原ordinary Stop目标替换和它的moving反馈也被拒绝，新reserved Stop的原目标/命令/反馈/验证identity四类替换继续拒绝。stopped-only sender原方法使用此profile，核对实际owner receipt可交付资格；不能冒称实际supervisor进程在这些精确时刻的故障注入已做。

## 架构与开发记录

只修改既有platform process/world_terminal与worker集中fixture两个文件；无新crate、模块树、依赖、schema/version或模型/模板修改。platform仍依赖core/protocol，校验无runtime/模型/设备访问。生产控制路径不分配/等待本次校验、网络、文件或模型。world_terminal仍不到500行、单一有限终态一致性职责；集中大型fixture保持测试例外，不机械拆分认可边界。

旧profile专项在新增第九例稳定失败Shape，原日志`/tmp/kinetra-watchdog-stop-dev-original.log`保留。扩展后十例专项通过，87.76秒；没有改变设备/控制实际行为或调整原caller取消/关闭测试时机。随后扩展原ordinary Stop负例时使用了不存在的yaw_radians getter，改为现有heading_radians；manual-range lint改为contains，未放宽生产lint。首次开发及修复日志均保留在/tmp/kinetra-watchdog-stop-dev-*。最终完整资格另行冻结源码执行。

该范围不证明AlreadyStopping/其他failure profile、真实camera/hardware、安装环境下实时资格、认证跨机入口或完整公开视觉入口完成。完整愿景goal保持active，总体工程估计仍约63%，测试数量不代表百分比。


## 最终冻结资格

macOS四项强制fmt/check/clippy/test门禁全部通过，protoc35.1生成一致性与12-crate架构metadata检查通过。macOS/Linux全工作区各 **1,673项/37组，零失败、零ignored**；native Worker各 **67项**，独立验证器核对 **67条行为标记且各出现一次**、无skip。Linux原生Agent26项、ONNX16项与普通原生supervisor Verified/stationary/Clean/reaped继续通过。macOS并发2、Linux并发1，顺序执行，不宣称并发负载或安装时序资格。

独立验证器exit0，比较两平台冻结前后与当前 **537个一致SHA-256**；相对上一停止接纳资格只变更world_terminal.rs与vision_tests.rs。最终报告`/tmp/kinetra-watchdog-stop-qualified-verification.json`，脚本、manifest、日志`/tmp/kinetra-watchdog-stop-qualified-{final,linux}-*.log`及原Shape失败保留。

分开的实际Run/独立SDK回归：macOS generation `9e85f0a579053bf0acabb30dc0688d4b`、物理2228项；Linux generation `50af6613cce86b83ddcad197b17ef02d`、物理2282项。两端World3/校准1，重开Completed/Verified，scope=world-calibration-physical、model_deployment=not_evaluated。这些成功Run回归不能冒称本轮watchdog边界fixture或完整ModelDeployment证明。

本轮专属Linux容器`aeaf5181271341881d8771f962bad3aaedb9b44c6b3a1a94917da322f83d3a8e`已stop/remove并独立inspect确认不存在；没有剩余kvsm fixture root或本轮运行进程。独立验证器核对原记录字节、成功/拒绝入口、原生矩阵及源码指纹。

本检查点完成普通Stop期间exclusive watchdog导致的完整原始终止证据交付资格。AlreadyStopping/其他failure、完整公开视觉入口、真实传感器/硬件及长期愿景继续实施，完整goal保持active，总体工程估计仍约63%。
