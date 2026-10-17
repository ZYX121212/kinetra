# 公开视觉 Agent 交接接口

日期：2026-10-04。公开视觉 Agent 进程方案已获所有者认可，持续实施。
本检查点沿用原十二 crate、原依赖边界和原协议，不添加依赖或新进程入口。

## 连续连接的所有权交接

AgentFrameReader/Writer 增加与既有 FrameReader/Writer 的所有权转换。
转换保留独立指定的 runtime/generation、下一精确序号及原有有界缓冲区，
供同一方向从私有握手/发现进入公共消息，再返回原私有证据/ACK。没有
复制 reader、重建序号或从消息头采纳新身份。此接口不提供认证，也不恢复
失败连接；原协议要求任何畸形帧终止连接。

真实编解码测试依次发送并读取 private/public/private/public 四帧，检查
1、2、3、4 序号、原 runtime/generation/correlation 和完整公共消息。
另一测试在私有首帧后尝试重放序号1、替换 runtime、替换 generation，
均以原 HeaderError 拒绝。

## 原 pending 调用与一次认领

AgentSession、LocalAgentAdapter、LocalAgentService 增加 pending_world_request。
只能读取 SDK 留存的待执行 WorldMotionSkillRequest，保留 SDK 分配的身份、
完整 selection、原调用时间和 deadline。读取不生成许可、不认领执行，
更不提供 device/actuator。实际组合仍必须进入 begin_world_owner/begin_agent，
由真实 owner 重检当前来源/校准，并在原记录产生后认领一次。

现有私有 World owner 查询补上 admission_at 不早于原 invoked_at 的检查，
因此 pending 读取与 begin_agent 都在 owner 记录前拒绝倒置时间。
回归测试证明重复读取完全相同且无 owner 记录；之后实际 begin_world_owner
正常认领，再读取返回 RequestNotPending。倒置 permit 的实际 owner 调用
返回 InvalidInvocationTime、零记录且 pending 不被消耗；正确时间重试成功。
原断开测试同时验证读取也返回 SessionRevoked，owner 始终零记录。

## 实施范围

这是可信接口及其真实行为资格。实际 --vision-agent-sim 的公共发现、World
读取、调用、原准备持久化、SDK owner 认领、公共最终 receipt 和精确原流 ACK
尚未接通；现有内部实体入口和本次单元测试不能冒称公开进程完成。
语义 lease 与实际控制 liveness 的组合须保持 SDK 原 deadline/lease 检查、
原来源/grant 时限及实际取消/断开 Stop，不通过内部 entity 入口绕过 SDK。

## 最终检查

最终 macOS 两线程、Linux 单线程各 1696 项/37组，零失败、零 ignored。
Mac 的 fmt/check/clippy(-D warnings)/test workspace all-targets 全部通过；
固定 Linux 完成同范围 check/test，镜像缺少 rustfmt/Clippy，未声称已运行。
新增四个行为测试，Agent 单元测试从49项到53项；原 Worker145项、78项视觉、
85个原生行为标记及 Agent原生26项/ONNX原生16项均保留并实际运行。

两端539份源码/合同/冻结输入指纹完全相同且前后不变，相对已完成调用绑定
检查点只改 Agent frame/lib/service 与 runtime semantic/agent 四个既有文件。
protoc35.1 DTO 生成逐字节一致，十二 crate 架构机器声明检查通过。
现有内部实体实际进程两端 Verified/Stationary/Clean/reaped、完整原流及
精确最终 ACK；Mac generation449e7bfd0557a2f2ca3399cae62d5380、物理2368条，
Linux generation1252cfed2b49c2cef7059ab79d06b0a0、物理2413条。
独立 SDK 默认/原部署联合回放、所有原事件查看和原生全4096概率位及投影
重现均通过。上述实际进程结果证明旧路径兼容，不能替代新公开模式验收。

原日志及源码 manifest：`/tmp/kinetra-public-agent-handoff-qualified-*`；独立
验证器 `/tmp/kinetra-verify-public-agent-handoff.py` 退出零，JSON与日志为
`/tmp/kinetra-public-agent-handoff-qualified-verification.json`、同名.log。
专属 Linux 容器4c4572f37d6d08aa7b4ba88e9adb1f08e94aae2d92f339a95afdb8577d9a821a
已停止、移除，独立验证确认不存在。开发中的类型/时间测试错误原日志保留
`/tmp/kinetra-public-agent-handoff-development-*`；最终修复后冻结源码再完整
检查，无放宽检查、忽略测试或以失败记录宣称通过。完整愿景保持 active。

后续：语义期限与独立控制期限的显式准入已完成，[双期限检查点](audit-0.7-public-visual-control-lease.md)
验证原SDK选择/期限/一次认领及实际仿真watchdog Stop。最新双平台1700项/37组；
本文1696项保留为原交接接口的历史资格，公开进程模式仍在实施。
