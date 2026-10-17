# V0.7 实际视觉进程证据发送与 ACK 验收

日期：2026-10-03。承接已认可的视觉进程集成架构与控制停止后的入口生命周期。完整愿景仍在实施。

## 实际入口

新增显式 `--vision-sim-session-stream`，接受与既有会话相同的五个绝对文件路径、私有socket和新代际。Hello采用独立 `visual-sim-stream-worker` 角色及其编译配置digest，不能混用旧本地会话的握手配置。旧 `--vision-sim-session` 仍只保留本地证据、输出 evidence_ack=unavailable。

新模式在原生模型退休、原始来源持久化、World实体调用入场、实际到达/Stop/Verified及完整归档校验之后发送证据。每批最多13个原始事件，一次只保留一批未确认；最后一批附带成功回执。收到匹配原Episode、最后连续序号且窗口未确认事件数为0的实际保留信用后才能继续，最后一批也必须确认才成功返回。

成功输出：

```text
visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=confirmed
```

confirmed表示收到精确传输确认，不证明远端认证、独立来源校验或完整supervisor。worker自己的完整成功profile与三流回放仍在发送之前执行。

## 复用与边界

`vision_transfer.rs` 是既有执行/记录职责中的普通停止后交付helper，不增加层、crate或依赖。它接收只读原始事件和已验证回执，没有设备或模型句柄。复用现有固定13项物理事件carrier、EvidenceEnvelope、64项未确认窗口、真实egress编码、入口ACK及状态通道；World意图、视觉来源、校准检查和全部字段均原样保留，没有伪装坐标请求或删掉World事件。4096是完整本地历史上限，不是同时未确认窗口大小。

采用整个交付过程唯一的5秒截止时间，发送新批之前和接收确认之前均检查，心跳和ACK不会延长截止时间。该期限仅用于停止后的证据交付；原控制任务4秒、初始lease、来源TTL和socket I/O期限不变。迟到确认即使在队列中也不能带来成功。缺少/错误确认、通道退出或整体到期返回非成功；已完成的实际Stop与完整归档不被改写为新的物理失败历史。

新报告接口只能在Completed且没有记录丢失时提取有限历史；生产调用顺序必须先归档重开成功。所有复制、编码、ACK等待和文件工作都在控制结束之后，控制不等待AI、网络、磁盘或父进程。

## 实际行为证据

现有子进程事务从八例扩展至十二例，保留全部旧路径，并增加：

- 真正流式角色的Hello/发现/实体接受、持续心跳、实际运动/Stop、逐批真实EvidenceAck、最终回执确认和成功退出；收到的全部typed事件与实际归档逐项相等。
- 未确认：只保留第一批，无法继续，也不能成功退出。
- 外来Episode确认：真实错误ACK被拒绝，保留原始前缀和实际已停止完整归档。
- 迟到确认：停止后持续合法心跳仍不能延长交付期限，超过期限不能成功。

测试始终由一个FrameWriter持有连续序号：心跳线程在首批证据到来后回收并把writer移交给ACK发送者。没有并发写同一帧序号、注入成功接受状态或改写事件时钟。成功与通信失败后的完整归档均由独立SDK executable重开，确认Completed / Verified、stationary、原代际及World3项/校准1项。全部真实子进程回收。

此实际父端测试使用原始批次保留与typed回执解码，明确 parent_profile=retained_only；它没有接入独立 `WorldSessionEvidenceExpectation` 的最终校验。先前原子最终回执接口及其独立profile原生socket事务仍回归通过，但不能把两项不同组合冒充已完成的production WorkerSession集成。

## 最终冻结源资格

macOS fmt/check/clippy/test、protoc35.1生成一致性及12 crate架构元数据通过。Linux locked/offline构建、完整check/test及原生进程专项通过。两端各 **1663项 /37组 /零失败 /零ignored**，视觉过滤各60项、48个原生标记逐项一致。新增场景扩展原有事务，没有按场景虚增测试数量。测试并发均为2。

529个实现/schema/模型/资产/模板指纹两端与当前源码一致。相对停止后入口基线变化六个输入：main、vision_bootstrap、vision_endpoint、vision_execution、新vision_transfer及vision_tests。没有改变crate依赖图、wire schema、模型资产或控制期限。

职责审视：endpoint503行仍是一次有限启动/线程/停止后交付事务；新transfer约86行只负责有限报告。两个入口事务的局部行数例外保留完整所有权/退出顺序。固定13事件内联carrier的数组大小有明确局部lint说明：仅在实际停止后的普通owner线程使用，沿用现有有界传输packet，不是控制栈分配或硬实时保证。execution仍为同一设备owner的有限执行/停止/报告；集中原生fixture仍为测试例外。

既有本地Run及独立SDK回归：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|macOS|4bd2c162016b579756d847966617b557|2165|3|1|Completed / Verified|
|Linux|59813b2fb1436093e4e18c8becf35e27|2318|3|1|Completed / Verified|

Check兼容、入口拒绝与不覆盖、原始RGB、完整张量和4096概率文件继续逐项复核。Linux另有Agent26、ONNX16和既有普通运动监督Verified/stationary/Clean/reaped；不代表完整视觉监督。

首次流式源码验收产物保留在 `/tmp/kinetra-visual-stream-delivery-qualified-*`，其后收紧整体截止时间并增加迟到场景，最终重新执行全量资格，以canonical产物为准。开发日志保留 `/tmp/kinetra-visual-stream-dev-*`。两个资格容器均已回收；最终唯一owned容器 `0eac6e834ef2ab5469d8488302d29ed3f566b9f5fe778f5d62b17cb4110ee2a2` 已停止/移除并独立确认不存在，资格进程全部终态。

最终证据：

- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-verification.json`
- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-final-*.log`
- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-linux-*.log`
- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-mac.py`
- `/tmp/kinetra-visual-stream-delivery-canonical-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-visual-stream-delivery-canonical.py`

## 剩余集成

实际成功证据发送与精确ACK已接通；production WorkerSession World监视器、独立启动/来源预期、最后回执原子校验、非成功终态证据发送、完整视觉supervisor和联合离线重跑仍需继续。独立CLI→Agent / supervisor→runtime提案状态不变。

持续视觉、公开Agent、联合模型资源/部署历史、真实硬件及原始完整愿景未完成。完整目标active，整体工程估计仍约63%，不按测试数量换算。
