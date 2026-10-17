# V0.7 视觉 owner 有界入口信号与真实 socket 停止验收

日期：2026-10-03。状态：有界入口消费器、实际通信信号与原生视觉/私有仿真停止已验证；生产视觉 endpoint、握手和子进程监督归档继续实施。

## 当前缺口与实现

上一检查点的 owner 只消费回调注入的 WorldControlSignal；真实 ingress 已将取消/关闭、心跳放入独立有界队列，尚无消费器连接这两端。

在既有 vision_session.rs 职责内增加 WorldControlInbox，独占现有 CriticalCommand/LeaseHeartbeat 队列消费者、独立可信 scope 和有限 heartbeat window。每次 poll 至多各检查一次队列，无等待、循环、分配、模型或 socket 访问。临界取消/关闭优先；没有临界命令时，任一生产者退出均先形成 SessionEnded，即使还残留旧心跳也不续约。健康空队列返回 Continue，由已有 owner watchdog 检查原始租约。

peer 心跳只提供 session ID；续期窗口由可信组合配置，限定100ms至5s。新期限来自原始 ingress received_at 加窗口，最多至原始独立 grant 有效期。溢出或不匹配的时钟形成失败信号；最终 owner 仍检查身份、未来接收时刻、旧/晚到心跳和非延长期限。不会把接收时间改成消费时间，不续期 World 源、任务、Authority 或 permit。

run_ingress_controlled 从同一 Inbox 取得 scope 和信号，避免两个独立参数误配。Shutdown 保留 Shutdown 终态；不合法入口元数据保留失败并沿既有恢复 Stop 结算。设备句柄仍只在 owner 内，模型/Agent 不获得它。

## 行为证据

新增两个消费器行为测试覆盖：取消优先且后续心跳原始时间保持、关闭映射、grant 上限截断、健康空队列、任一生产者丢失时不接受残留心跳、时间溢出与配置窗口拒绝。

新增原生真实 socket 测试覆盖七个完整事务。每例先实际捕获冻结RGB、运行原生模型、退休模型、持久交接 World/校准，再经 UnixStream 和原始 World ingress 收到实体请求，生成原始 proposal，执行唯一私有 SimDevice。父端在独立线程发送真正协议帧；owner 以实际 Monotonic 时间消费队列，不注入虚拟决定时间：

- 运动后取消，终态 CallerRequested。
- 运动后 GracefulShutdown，终态 Shutdown。
- 运动后对端实际断开，终态 SessionEnded。
- 实际心跳后取消；接收时间早于或等于应用时间，期限精确等于原始接收时间加可信窗口。
- 外来 heartbeat session 被 ingress 拒绝，生产者退出后 owner 停止。
- 不发心跳，原始150ms lease 精确到期，记录且只记录一次 WatchdogExpired，检测/处理时刻不早于原始独占期限；断开不能代替此事件证明。
- 两槽心跳队列压力导致明确 LaneFull。测试使用200ms OS pacing 间隔制造积压；入口退出后 owner 拒绝残留心跳并停止，不声称该注入证明正常吞吐或实时性能。

七例都保留已发生的运动，观察到实际 stationary，返回非成功并保存、关闭、重开三流终态，通过既有 runtime 因果回放。进入成功回放的旧本地 Run 仍执行严格父进程 World 成功 profile 校验。

**范围必须保留：** 此测试组合注入了已接受的 ProtocolState，未执行 Hello/发现响应/InvocationAccepted 的完整 egress 握手，也未启动视觉 worker/supervisor 子进程。生产 main/file 入口仍未调用新消费器，相关 crate-private 路径保留有明确原因的 dead_code 例外，接线后应删除。不能把本轮称为生产跨进程视觉监督完成。实际运行路径、认证与证据 ACK/归档完成还需下一阶段组合。

## 最终源资格

最终两平台均 RUST_TEST_THREADS=2，无生产期限/源TTL/输入改变，无测试跳过。macOS 完整 fmt/check/clippy/test、protoc35.1生成一致性、12 crate依赖元数据检查通过；Linux locked/offline完整 check/test、原生库与进程回归通过。两端各 **1654项 /37组 /零ignored**；视觉过滤各53项，40个原生标记逐项一致。Linux Agent26、ONNX16和普通运动监督 Verified/stationary/Clean/reaped 继续通过，普通监督不证明视觉监督。

526个编译源/schema/模型/资产/模板指纹两端与当前源一致。相对前一视觉会话基线只变更 vision_execution.rs、vision_motion.rs、vision_session.rs、vision_tests.rs 和 transport.rs（测试导出入口）。无新crate、依赖、schema、目录边界。execution556行仍是有限owner执行/停止/归档同一职责；session357行承接可信范围和入口消费；tests3646行是集中原生fixture例外，七例单事务局部lint说明避免拆散证据。

首轮完整资格亦通过，但审阅后补充了原始 WatchdogExpired 明确断言，使用 canonical 新前缀重新执行全量检查。首轮日志与容器清理证据保留，不混入最终编译源证明。开发阶段保留编译/fixture错误，修正字段类型、心跳计数、压力 pacing 与已关闭 socket 的明确 NotConnected 处理后，最终源重新资格。

本地生产 Run 与独立 Agent example 三流回放回归：

|平台|独立代际|物理事件|World|校准|回放|
|---|---|---:|---:|---:|---|
|macOS|a45e21e85f9f32223d8cb196c82b5d66|2156|3|1|Completed / Verified|
|Linux|268543a3cf22023a987750f4d02228c2|2336|3|1|Completed / Verified|

原始RGB、完整预处理张量、4096概率文件、Check兼容、两入口负例与不覆盖均重新核对。此 Agent example 只验证 World/校准/物理，不包含模型部署/资源历史或 native rerun。资格任务均终态，最终 owned 容器 dbb6e226a63a70a64a1198548fae96d3374b94aee3f47c55a01e10c3c993ed99 已停止/移除，独立检查确认不存在；首轮 cf9bbf1e7ec210d6488349790c517185446c7ab00b1c4381a8272d6b5781b153 同样回收。

最终证据：

- /tmp/kinetra-visual-live-ingress-canonical-qualified-verification.json
- /tmp/kinetra-visual-live-ingress-canonical-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-live-ingress-canonical-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-live-ingress-canonical-qualified-final-*.log
- /tmp/kinetra-visual-live-ingress-canonical-qualified-linux-*.log
- /tmp/kinetra-visual-live-ingress-canonical-qualified-mac.py
- /tmp/kinetra-visual-live-ingress-canonical-qualified-linux-bounded.py
- /tmp/kinetra-verify-visual-live-ingress-canonical.py

## 继续实施

下一步在既有 file/bootstrap/app/transport 认可职责内建立可启动的有限视觉会话入口，组合可信启动 scope、原始实体请求、真实接受响应和 Inbox。然后扩展父进程明确的 World 证据预期/profile，组合 WorkerSession 与视觉子进程监督。当前父进程成功 profile 仍拒绝未知 heartbeat/短初始lease/终态布局；不能绕过、删事件或重写时钟来通过。

持续视觉、公开Agent闭环、模型资源/部署联合历史、真实硬件与全部原始愿景仍未完成。独立依赖提案状态不变。完整目标active，整体工程估计仍约63%；测试数量不能直接换算此比例。
