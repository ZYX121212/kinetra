# V0.7 World 会话原子回执与 ACK 验收

日期：2026-10-03。承接已认可的视觉进程集成架构与前次会话成功证据验收。完整愿景仍在实施。

## 实现

platform/process 的 `WorldEvidenceAccumulator` 新增 `retain_verified_session_batch`，返回有文档的 `WorldSessionBatchRetention`。非控制父端先验证帧身份、代际、关联与会话，再调用此接口。普通批次按原序号、身份、Monotonic时钟和原始事件时间原子保留；返回提交后的精确连续序号供 ACK。

含 `VerificationCompleted` 的最后一批必须同批附带成功回执。接口解码回执，构造至多4096项的有限试验历史，依据独立 `WorldSessionEvidenceExpectation` 验证全部原始来源、校准、授权、初始租约、心跳、permit、命令、ACK、实际 Stop 与 Verified。全部通过后才提交最后一批并返回回执和可确认序号。

坏回执、缺失时间、缺失回执、独立窗口不符、混合成功/非成功、序号缺口和过早回执均返回具名错误：不提交该批任何前缀，不返回 ACK 序号，保留此前历史，永久拒绝重试。成功后封闭批次接收；经原有 raw retain 接口继续追加也会拒绝，不能绕开封闭状态。

旧 retain 仍只用于原始批次保留，其回执标志不代表经过成功结果验证；新接口没有把旧语义静默改成成功证明。非成功终态流式 profile 尚需独立接线。所有解码、试验历史分配和验证均在父端非控制路径；控制 owner、生产期限、队列和设备独占规则未变化。

## 行为证据

新增两项原生测试：

- 完整历史在真实 UnixStream 双端 socket 上逐批传输，每批至多13项。FrameReader验证 runtime/generation，接收方另核对 correlation；先原子保留，最后一批还须完整独立验证，再发送实际 EvidenceAck。发送方等待并核对每个 ACK 的原始 Episode 和精确最后序号，完整事件与回执逐项相等，有限发送线程回收，成功后追加拒绝。
- 六类最后一批拒绝和过早回执：旧前缀不变、没有 ACK 返回值、验证失败、错误毒化后不可重试。拒绝矩阵检查的是接收接口不产生可确认结果；不声称额外发送了网络拒绝消息。

原始视觉准备、原生模型退休、实际仿真运动/到达/Stop 和三流重开来自现有可信原生 fixture；其控制时间明确为注入时钟。socket传输是真实的，但此测试没有模拟已完成 production视觉endpoint streaming、完整Hello或父进程认证。原有实际 executable持续心跳成功/终态/拒绝矩阵仍全部回归通过。

## 冻结源资格

macOS fmt/check/clippy/test、protoc35.1生成一致性和12 crate架构元数据通过。Linux locked/offline构建、完整check/test及原生进程专项通过。两端各 **1661项 /37组 /零失败 /零ignored**；视觉过滤各60项，47个原生标记逐项匹配。测试并发均为2，没有延长生产任务、lease、来源TTL或 I/O期限。socket专项等待上限仅适用于停止后的离线证据事务。

528个实现/schema/模型/资产/模板指纹在两端与当前源一致。相对前次基线仅改变5个源输入：platform process与validation导出、world_validation导出、world_retention实现，以及worker集中原生测试。没有新增crate、依赖或目录架构。world_retention250行仍只承担有限批次保留与最终原子提交；集中fixture属于测试例外，单个双端事务的长度例外有局部说明。

既有本地 Run 及独立SDK回归：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|macOS|64da434de38c926f8ff7531b42c83bb1|2111|3|1|Completed / Verified|
|Linux|d547dff81cc5977b06e6aec3c0d2ab36|2318|3|1|Completed / Verified|

Check兼容、入口拒绝与不覆盖、原始RGB、完整张量和4096概率文件继续逐项复核。Linux另有Agent26项、ONNX16项和既有普通运动监督 Verified/stationary/Clean/reaped；不能把普通运动监督称为完整视觉监督。

资格任务均已终态；唯一owned Linux容器 `fbad06a4239e654fdbf2bf3534d09b08afa172d57be3759e32782a542935ab43` 已停止、移除并独立确认不存在。开发 check/test/clippy日志保留在 `/tmp/kinetra-world-receipt-dev-*`；最终证据为：

- `/tmp/kinetra-world-session-receipt-qualified-verification.json`
- `/tmp/kinetra-world-session-receipt-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-session-receipt-qualified-final-*.log`
- `/tmp/kinetra-world-session-receipt-qualified-linux-*.log`
- `/tmp/kinetra-world-session-receipt-qualified-mac.py`
- `/tmp/kinetra-world-session-receipt-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-world-session-receipt.py`

## 下一项集成工作

实际视觉入口目前仍把证据留在记录目录，输出 evidence_ack=unavailable。新接收接口和真实socket事务为流式接入提供了必要保证，但尚未连接 production视觉批次发送、WorkerSession World监视器和完整视觉supervisor。需要继续处理4096总事件与现有有限egress窗口、持续心跳、逐批确认、最后回执及父端丢失，不能将已停止后的证据确认等待放回控制路径。

独立 CLI→Agent / supervisor→runtime提案状态不变。持续视觉、公开Agent、联合模型资源/部署历史、真实硬件及原始完整愿景仍未完成。完整目标active；整体工程估计仍约63%，不按测试数换算。
