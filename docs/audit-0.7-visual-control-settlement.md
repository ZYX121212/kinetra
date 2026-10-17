# V0.7 视觉控制停止后的入口生命周期验收

日期：2026-10-03。承接已认可的视觉进程集成架构。完整愿景仍在实施。

## 解决的问题

此前实际视觉会话在 Stop 后关闭 socket读半部并回收 ingress，再归档。这能避免持续心跳与消费者释放竞争，但无法支持随后从同一入口接收流式证据 ACK。本轮将正常成功路径改为显式内部停止状态，保留读端和现有 ACK 路由，为后续证据发送提供必要生命周期。

## 内部状态与所有权

实际 owner 完成到达、Stop、Verified 后，才向有界响应通道发布 `ControlSettled`。egress核对原 accepted correlation，拒绝未接受/外来/重复转换，先把同一状态交给 ingress的有序状态通道，再发布本地确认。owner最多等待1秒本地确认，此等待发生在全部控制结束之后，不在控制 tick。

ingress应用该状态后只接受原范围的 heartbeat 与 EvidenceAck。合法heartbeat成为非驱动的连接存活消息，不再续租或写入已停止的控制队列；原会话和correlation仍需匹配，外来心跳继续拒绝。取消、重新调用、发现或恢复控制不能重新启动设备。ACK继续走原信用通道，并由既有窗口检查精确Episode/序号。

本地确认仅证明状态已交给入口通道，不能假定阻塞读线程已经应用它。因而控制接收端保留到最终 ingress join完成：转换前已解析的在途消息即使晚处理，也不会与消费者释放竞争；停止后owner不再执行控制poll，不会由这些消息生成动作。最终 Draining与egress退出唤醒入口，线程回收后才释放消费者。

若执行非成功或内部转换失败，仍关闭读半部并回收入口，保留原错误和实际停止记录。归档继续在控制之后执行。新内部状态没有对应wire成功回执，不代表Verified证据或父端 ACK；当前标准输出继续为 evidence_ack=unavailable。

## 行为证据

新增两项真实socket/线程测试：

- World入口矩阵：先建立实际请求与受信任测试接受状态，再验证退休后的控制消费者不存在时，10次合法心跳仍不会投递到旧队列，真实EvidenceAck仍进入信用通道；外来转换、接受前转换、外来会话、停止后取消、重复转换全部拒绝。此低层测试的accepted状态来自明确测试组合，不宣称Hello或认证证明。
- egress事务：真实Accepted wire frame后发布内部停止状态，最后只有Draining wire frame；分别核对有序状态和本地确认通道，有限线程回收。没有把内部状态伪装为远端成功消息。

已有真实视觉 executable八例完整回归：持续心跳的正常到达/停止/成功归档/独立SDK回放及取消、心跳后取消、父端断连、外来会话、watchdog、错误模型、错误Hello。正常成功必须通过新增内部确认才能退出0；失败保持非成功退出和已停止终态。实际Monotonic时钟、生产4秒任务预算、来源TTL和I/O期限未放宽。

## 冻结源资格

macOS fmt/check/clippy/test、protoc35.1生成一致性和12 crate架构元数据通过。Linux locked/offline构建、完整check/test及原生进程专项通过。两端各 **1663项 /37组 /零失败 /零ignored**；视觉过滤各60项，47个原生标记逐项一致。测试并发均为2。

528个实现/schema/模型/资产/模板指纹两端与当前源一致。相对前次原子回执基线仅改变worker的 app.rs、transport.rs、transport_world.rs、vision_endpoint.rs。没有新增crate、依赖、目录层或wire schema。普通坐标控制路径拒绝此内部停止状态，不会改变其原有动作流程。

职责审视：endpoint472行仍负责有限启动/线程/归档生命周期；transport_world645行包含既有类型化路由及集中socket矩阵，新增转换仍属同一入口职责；共享transport的DTO/事务/测试及app控制状态消费边界保持原有结构。没有为概念名称拆出新的层。

既有本地Run与独立SDK回归：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|macOS|69015af87324c841cc13c6a49043bd0d|2183|3|1|Completed / Verified|
|Linux|12c182cd332db3903e18243481d93834|2291|3|1|Completed / Verified|

原始RGB、完整张量、4096概率文件、Check兼容、入口拒绝与不覆盖继续核对。Linux另有Agent26项、ONNX16项和既有普通运动监督 Verified/stationary/Clean/reaped，不能据此声称完成视觉supervisor。

所有资格进程终态；唯一owned Linux容器 `98aa62ce9d741827eecd422b9b2969bcf651e092195259d5e9264e29be2bf7bb` 已停止、移除并独立确认不存在。开发日志保留 `/tmp/kinetra-visual-settlement-dev-*`；最终证据：

- `/tmp/kinetra-visual-control-settlement-qualified-verification.json`
- `/tmp/kinetra-visual-control-settlement-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-visual-control-settlement-qualified-final-*.log`
- `/tmp/kinetra-visual-control-settlement-qualified-linux-*.log`
- `/tmp/kinetra-visual-control-settlement-qualified-mac.py`
- `/tmp/kinetra-visual-control-settlement-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-visual-control-settlement.py`

## 继续集成的范围

本轮是停止后保留传输入口的必要基础，并未发送实际视觉证据批次。4096项本地事件、现有有限egress窗口、逐批发送、最后回执与精确父端ACK仍需接线；WorkerSession World监视器、完整视觉supervisor及联合离线重跑也未完成。确认等待必须始终留在控制结束之后。

独立CLI→Agent / supervisor→runtime提案状态不变；持续视觉、公开Agent、联合模型资源/部署历史、真实硬件及原始愿景继续实施。完整目标active，整体工程估计仍约63%，不按测试数量换算。
