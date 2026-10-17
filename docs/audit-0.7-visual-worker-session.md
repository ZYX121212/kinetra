# 生产视觉 WorkerSession 接入验收（2026-10-03）

## 范围

生产 platform 现在通过 `Supervisor::spawn_visual` 启动有限视觉仿真 child，返回显式实体调用会话。`WorkerSession::start_world` / `invoke_world` 经实际独立来源准备、原始入场前文件绑定、严格 World receiver 与最终原子回执验证后发送 ACK。该成功路径不再依赖测试父端替代生产 monitor。

这仍是单帧、单实体、单次调用的已审阅仿真角色。公开 Agent/CLI 入口、完整视觉 supervisor 命令、非成功 terminal 证据交付、持续视觉和完整原始愿景尚未完成。父端的完整有限 profile 检查不是认证、实时硬件资格或完整模型/资源/部署联合重跑。

## 启动与调用边界

`VisualSimulationLaunch` 在普通启动路径验证五个绝对路径：独立 trust template、native library、模型、冻结 RGB 与新记录目录。输入必须为现有 regular file，输出父目录必须存在并规范化，已有输出（含符号链接）拒绝；总参数文字限制为 8 KiB。父端只读取有界 trust，不加载模型或获取设备。

启动保持清空继承环境、显式工作目录、无 shell、空 stdin、受限诊断、OS 新 generation/clock、私有 Unix socket 和既有严格 Hello/发现屏障。视觉角色使用自身七个位置参数，不改变普通 WorkerArguments 的 flag/value 边界。runtime 必须等于独立 template，generation 不可复用 template，manifest 固定 stream role、一次调用与4096事件；build 和 capability digest 仍按原配置精确检查。

发现成功之后、公开会话之前，父端重新读取独立 World 三项和 calibration 一项 durable prefix，以及实际 simulation trust。以构造时冻结的 template 与已检查的 control clock/generation 复核所有静态策略和原始有限校准变换。替换 peer trust 不能重新定义父端策略；失败回收 child，并保留所有原始/部分记录。所有既有 reader、diagnostic、thread handoff 和 endpoint 失败分支继续独占 child/reap。

视觉会话拒绝普通 Move 与 Gripper，普通会话也拒绝 World。`PendingWorld` 只提供 bounded World motion cancellation handle 与成功证据等待，不暴露 socket、child、模型或 actuator。一个 generation 共用既有原子单次调用槽和容量2的命令队列；结果与取消各容量1。请求仅携带 entity 与100ms到5s预算。

monitor 从固定已审阅角色、原请求与 checked session 建立独立 call expectation，不从 Accepted、preparation 或 physical events 复制身份/策略。Accepted 的 invocation/execution 须匹配既定身份；随后读取已在 admission 前持久化的 preparation，复核原 task/grant/lease/source 有效期并固定 receiver。独立 source Episode 不得别名物理 Episode。

## 监视、确认与失败

父端 monitor 是唯一 socket writer。每100ms主动发送 scoped heartbeat，不依赖尚未支持的 child 周期 heartbeat；renewal 仍由 worker 原始 ingress clock 与 trusted control lease 决定，父端等待不会改写时间。接受截止仍为1秒，事务等待上限为原请求预算加7秒（最多12秒），用于有限停止/归档/交付；它不延长 child 的 task、source、grant、lease 或一次5秒交付期限。

每批原始 World/物理事件经 `WorldSessionEvidenceReceiver` 原子保留后才 ACK。最后批次包含回执且完整独立 profile 通过才确认，所有原始 heartbeat、事件身份、时间和顺序不被删除、转换或重新编号。完整历史最多4096项，保留到既有 supervised receipt 和 loss receipt。完成后检查原 call scope 的自动 drain、成功退出、reap 与确切 socket/directory 清理。

取消/Shutdown 在停止后 evidence phase 之前发送；已经进入有限证据交付时不再发送不合法的控制请求，继续完成 ACK/drain。当前 child 的非成功路径只有已停止 durable archive，没有 terminal evidence stream，因此公开 wait 返回明确 error，而非虚构 Verified、Terminated 或 stationary 确认。失败时不能把成功 exit code 当作已验证 Clean 调用。文件冲突、无接受、协议/证据失败及事务超时按原生命周期 owner 回收，部分已确认前缀仍保留。

所有 source/preparation 文件 I/O、父端消息等待和 profile 校验均在普通父端线程；worker 控制不等待父端、文件、模型或网络。模型只由原 native task 持有、停止前无文件读写、设备仍由原 simulation owner 唯一写入。

## 行为证据

新增真实 executable 事务使用生产 Supervisor/WorkerSession，覆盖五例：

1. 正常实体调用：完整 profile 后 ACK，父端原事件与重开三流归档完全相等，完整 receipt，随后 Clean/drain/reap，父端 loss 的最后 event/ACK 相等，确切 endpoint 清理。
2. 移动中取消：父端返回 error；重开归档证明 CallerRequested terminal 与实际 stationary observation，父端不伪造 complete stream。
3. 已有 preparation 文件：bytes 保持不变，child 无 physical archive/入场，父端 error，child 回收。
4. 不符合输入 shape 的真实模型：无公开 ready session，child 和 endpoint 回收。
5. 构造后替换 peer trust 静态策略：独立父端 template 校验拒绝，不暴露 session，child 和 endpoint 回收。

同一事务另检查 relative/existing output 配置、错误 role/runtime、视觉会话普通 Move/Gripper 拒绝、pending busy 和 consumed budget。既有普通会话行为测试增加 World 拒绝。旧12例实际视觉 executable、纯来源/binder/receiver 拒绝矩阵、普通运动/夹爪监督与各独立 SDK 回放继续回归。新增生产 fixture 自身只重开和比较三流归档；没有把其 sealed decode 称为完整 SDK 联合重跑。

## 最终资格

macOS 必需 fmt/check/clippy/test、protoc35.1生成一致性和12 crate metadata通过。Linux ARM64 Docker locked/offline全量build/check/test、Worker66、Agent26、ONNX16和普通运动supervisor通过。两端各 **1672项/37组、零失败/零ignored**；原生视觉各66项、57个标记精确匹配。**536个源码/schema/模型/资产/template指纹**两端与当前源码相等，资格期间实现不变。macOS同为ARM64；测试并发分别为2与1，不代表所有架构或并发负载资格。

相对入场前准备基线变化8个源输入：platform process导出、session、supervisor、共享invocation辅助、monitor fixture与两个新普通helper，以及worker真实监督行为fixture。protocol/schema/模型/依赖不变。完整独立核验脚本exit0，重新检查全部指纹、57组原生标记、原始RGB/12288张量/4096概率、Check/Run拒绝与不覆盖、两端实际Run/SDK以及确切容器不存在。

普通运动supervisor再次Verified/stationary/Clean/reaped。最终唯一owned容器 `c59da0a5ffc7d91f4d0de12d85f9f02dda4672edc42c58cd60779f78cac3c1f0` 已停止、移除并由独立核验确认不存在。之前记录的双平台并行旧fixture截止时间失败没有被本轮单线程Linux结果解释为已确定根因，也不据此宣称并发负载通过。

最终证据：

- `/tmp/kinetra-world-monitor-qualified-verification.json`
- `/tmp/kinetra-world-monitor-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-monitor-qualified-final-*.log`
- `/tmp/kinetra-world-monitor-qualified-linux-*.log`
- `/tmp/kinetra-world-monitor-qualified-mac.py`
- `/tmp/kinetra-world-monitor-qualified-linux.py`
- `/tmp/kinetra-verify-world-monitor.py`

## 规模与剩余工作

无新 crate、依赖、schema 或依赖图变化。platform 仍只依赖 core/protocol，不将 runtime/sim/ONNX 引入 parent。新增两个普通已认可职责实现文件：process/visual.rs（135行）负责显式启动/来源准备，process/supervisor/world.rs（222行）负责普通 World 监视事务。

session.rs 828行经过职责复核，仍为同一bounded会话API/typed errors与集中fixture。supervisor.rs 1222行经过职责复核：继续负责单一 child/socket/thread 生命周期与回收。三种调用共享一个终态处理 helper，避免复制第三份结果/退出处理；领域 World profile 和视觉路径 I/O 保持各自窄 helper，不作机械目录/依赖调整。session.rs 的公开 bounded API/typed errors 与集中行为 fixture、大型 native fixture 保持其明确职责。

下一步是非成功 terminal 流式证据、公开 Agent/CLI 组合与完整视觉监督入口；联合离线重跑和其他长期愿景继续实施。独立 CLI→Agent / supervisor→runtime 提案状态不变。完整目标保持 active，整体工程估计仍约63%，不按测试数量换算。

开发证据保留 `/tmp/kinetra-world-monitor-dev-*`。第二次新原生fixture运行中，template替换按预期被生产父端拒绝，但测试只将模型失败case视为预期拒绝，导致fixture错误尝试获取ready session并失败；修正测试case范围后完整五例通过。没有放宽实现检查、产品期限或把该失败宣称通过。该失败的child已经由startup路径回收，唯一遗留空test root `/tmp/kvsm-23331-4` 已只按exact path移除。此前编译/命名lint问题修复并保留日志。

既有独立本地Run与SDK回归（不是新生产fixture自身的SDK联合重跑）：macOS generation `03d0e6f2fd3164028abf207066a28083`、2057物理事件；Linux generation `0c9c6d97306d3d2792601aac750d41edb`、2381物理事件。各World3/校准1、Completed/Verified，SDK仍明确model_deployment=not_evaluated。
