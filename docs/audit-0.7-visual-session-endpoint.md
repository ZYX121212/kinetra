# V0.7 可启动视觉会话入口与实际子进程停止验收

日期：2026-10-03。状态：真实 worker 入口、握手、准备后的发现、实体调用接受及会话停止/终态归档已接通；父进程完整证据和视觉 supervisor 联合归档继续实施。

## 入口与线程组合

在已认可的 vision_bootstrap 职责内新增普通实现文件 vision_endpoint.rs，并在原 main/transport/vision_motion/execution 中组合，无新crate、依赖、schema或目录架构边界。新显式模式：

```text
kinetra-worker --vision-sim-session <trust-template> <native-library> <model> <frozen-rgb> <new-recording-directory> <private-socket> <fresh-generation-32hex>
```

前六值为绝对路径；第七值是独立可信启动参数中的非零32位十六进制代际，拒绝模板代际复用。runtime来自独立模板；session与两种时钟身份由既有 WorkerEndpoint 实际采样。私有 Hello 按角色 visual-sim-worker、编译构建、单次调用预算、4096本地事件容量和规范配置/能力摘要检查挑战。此配置摘要是既有编译握手 manifest，不声称认证外部Agent或代替完整视觉配置验证。

HelloAccepted 是初步握手，不是模型就绪。原生加载、冻结RGB实际采集/准备、推理、文件同步关闭重开与模型退休先完成，然后持久化独立World/校准前缀，才启动 ingress/egress 并服务 World-only 能力发现。模型失败或挑战不匹配不得发布可用场景或调用接受。

file::prepare 返回已结束模型工作、保留原始句柄/时间/代际的 PreparedFile，原 Check/Run 入口继续复用同一准备逻辑。Session 显式使用已握手的 worker Control Monotonic 时钟，不能退回历史模板 epoch。保存 simulation-session-v1 标记和独立仿真配置；仍仅使用已冻结合成文件和私有 SimDevice，不是现场相机或硬件。

启动时预分配临界2、心跳4、实体请求1、发现1、credit4、响应2、status4、协议状态2等现有有界队列。网络收发在既有 ingress/egress 线程；唯一 owner 的控制转换只消费 Inbox 和非阻塞接受响应。无模型、文件或socket同步等待进入活动控制路径。

## 调用、权限、停止与归档

请求仍只包含实体和有限预算，保留真正 ingress 接收时间；principal/authority 来自独立的有限本地启动规则，session来自握手，不能由请求自行授予。World 原始选择、Intent/Command Safety 和私有设备执行路径保持。

初始会话 lease 为1秒，心跳窗口为1秒，独立授权/permit最多至原始World源有效期。心跳只更新lease，原始时间和期限不重写。owner 在真实入场成功后的第一次控制转换将 InvocationAccepted 入有限响应队列，随后才允许策略命令；没有等待socket写入。接受消息投递失败产生明确 AcceptancePublication 错误，经真实 Shutdown Stop 结算，不能执行运动或虚报接受成功。

取消、原始lease到期、关闭、父端断连及入口错误均消费已验证的 Inbox 停止路径。控制结束后才同步保存、关闭、重开三流 archive；Draining 不充当 Verified receipt 或证据ACK。终态失败仍退出2，stdout无成功标记，原始错误与线程/归档清理错误保留。egress先按有限I/O期限排空响应，再关闭入口并join；测试对每个自有子进程均确认终态/回收，异常断言也通过仅持有该Child的守卫终止并回收。

## 新增行为证据

新增三项测试：

- 参数/启动配置拒绝：数量、绝对路径、非零代际、非法代际、模板代际复用；均在对应准备或endpoint步骤之前拒绝。
- 实际 executable 七例：真实Hello挑战/角色/构建/时钟与能力发现；原始实体调用经权限入场后收到实际InvocationAccepted；取消、心跳后取消、真实父端断开、外来会话拒绝、原始lease/watchdog到期，以及错误模型、错误挑战拒绝。后两类没有World源/物理archive；错误挑战连新记录目录也不创建。前五例记录已发生的运动、实际stationary、正确非成功终态，退出并被reap。
- 接受发布失败：入场后只尝试发布一次，保留 AcceptancePublication，零速度策略动作，实际Stop反馈和三流终态回放。

实际子进程测试没有注入 ProtocolState::Accepted；该状态由真正 egress 接受响应建立。前五例在worker退出后，由独立Agent example executable重开 simulation.pb 和 visual-episode.pb，确认 Terminal、原始代际、3项World与1项校准历史。此SDK证明范围是 World/校准/物理；没有宣称模型部署/资源历史或完整原生重跑由该example验证。

## 冻结源资格

macOS完整 fmt/check/clippy/test、protoc35.1 DTO生成一致性与12 crate架构元数据通过。Linux locked/offline完整 worker/example构建、check/test、原生进程回归通过。双方 RUST_TEST_THREADS=2，生产期限、源TTL和输入不变；各 **1657项 /37组 /零ignored**，视觉过滤各56项、42个原生标记逐项一致，无原生跳过。Linux另有Agent26、ONNX16及普通运动监督 Verified/stationary/Clean/reaped，普通监督不等同于新视觉supervisor。

527个编译源/schema/模型/资产/模板指纹两端与当前源一致。相对前次有界入口消费基线，只变化 main.rs、transport.rs、vision_bootstrap.rs、vision_endpoint.rs、vision_execution.rs、vision_file.rs、vision_motion.rs、vision_session.rs、vision_tests.rs。production视觉路径已移除先前待接线的dead_code例外；shared MuJoCo 不组合视觉入口的明确feature例外仍保留。

模块审视：endpoint385行只承接有限会话启动/线程/退出；file548行仍是单次文件视觉准备与原始证据核对；execution573行仍是同一owner的有限执行/停止/归档；tests4142行为集中原生fixture/进程事务例外，两个较长事务有局部lint原因。没有为行数新增层或机械拆分架构。

本地既有 Run 与独立 SDK 完整成功回归：

|平台|独立代际|物理事件|World|校准|回放|
|---|---|---:|---:|---:|---|
|macOS|45b4810729d569250c2148cc082ae3ee|2111|3|1|Completed / Verified|
|Linux|3219d9069566984af5e0c8d875260521|2381|3|1|Completed / Verified|

原始RGB、完整预处理张量、4096概率文件、Check兼容、两个旧入口拒绝与不覆盖均复核。Linux资格在全量测试前先构建实际worker，确保新子进程测试使用最终源二进制。所有资格任务终态，唯一 owned 容器 bc491e691f0517c7ffd64c525ff737ddeb7800a9e2cf70db9b7662c19fcf75d4 已停止/移除，独立检查确认不存在。

证据：

- /tmp/kinetra-visual-session-endpoint-qualified-verification.json
- /tmp/kinetra-visual-session-endpoint-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-session-endpoint-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-session-endpoint-qualified-final-*.log
- /tmp/kinetra-visual-session-endpoint-qualified-linux-*.log
- /tmp/kinetra-visual-session-endpoint-qualified-mac.py
- /tmp/kinetra-visual-session-endpoint-qualified-linux-bounded.py
- /tmp/kinetra-verify-visual-session-endpoint.py

开发失败日志保留 dev-check/dev-test/dev-clippy 前缀。修正包括具名投递错误转换、短私有测试socket路径、macOS接受流显式阻塞/期限、实际错误Display与有限Draining语义断言；所有失败子进程均由拥有者守卫回收。最终固定源重新执行全量资格，未修改生产期限以迁就测试。

## 明确未完成的范围

新会话模式的停止/非成功终态路径已证明，但尚无完整正常成功会话验收。平台现有严格World成功profile要求初始lease与permit期限相等，并拒绝heartbeat事件；本模式的短初始lease/真实心跳成功历史尚不能通过该profile。persist_execution继续执行该验证器，未绕过或删事件：这种Completed历史会拒绝成功归档/命令成功，不应当作已支持的正常成功调用。

当前证据留在worker显式记录目录，未流式发送World批次/receipt或完成父进程ACK。预算声明4096指本地有限事件容量，不能据此声称现有egress窗口已支持同量流式视觉证据。完整视觉supervisor尚未组合该入口、独立来源与预期验证/归档。下一步扩展明确的World会话证据profile和独立启动预期，验证正常heartbeat成功归档，然后接入WorkerSession/视觉supervisor、证据ACK和联合离线重跑。

持续视觉、公开Agent闭环、模型资源/部署联合历史、硬件与全部原始愿景继续推进；独立依赖提案状态不变。完整目标active，整体工程估计仍约63%，不按测试数量换算。
