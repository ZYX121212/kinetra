# World 父端绑定接收层验收（2026-10-03）

## 结果与边界

已按获认可的视觉 Worker 集成方案实现 `WorldSessionEvidenceReceiver`：启动预期在构造时独立验证并固定，每批证据再次绑定 runtime、generation、消息类型和调用 correlation，完整最终回执必须通过既有独立会话证据 profile 后才能返回可确认序号。原始证据、最终批次和回执原子提交，任何拒绝保留旧前缀并锁定失败，成功后禁止追加。

本轮是父端接收状态机及真实 socket 原生组合的资格，不是 production WorkerSession World monitor 已接线。实际 executable stream 父端仍明确 `parent_profile=retained_only`。独立启动信息来源、实际父端 World 调用/监督、非成功证据发送和完整视觉 supervisor 继续实施。不得从待校验物理事件反推可信授权或原始入场时间。

## 实现

- 新普通 companion `crates/kinetra-platform/src/process/world_receiver.rs`，155行，拥有固定启动预期、调用关联、最多4096项原始事件和接收阶段；没有设备、模型、socket或 runtime 句柄。
- `FrameReader` 继续负责完整连接的版本、序号、长度及解码；receiver 独立复核启动身份，并拒绝重复或倒退的证据帧，包含重置 reader 后重新读出的帧。合法非证据帧可穿插，完整连接顺序仍由 reader owner 验证。
- 构造时固定 proposal/source/calibration/原始 grant/初始 lease/heartbeat window。批次 API 不再接受可逐批替换的 expected。最后一批复用完整 World 会话 profile，不放宽期限、不改写任何原始事件。
- 返回原 Episode、连续事件序号和可选完整成功回执；序号是事件序号，不是帧序号。拒绝不返回 ACK 结果。任何错误后不允许用修正批次恢复本次接收。
- Header 新增只读 runtime/generation getters，并在既有真实 frame roundtrip 行为测试中验证。Getter 不代表认证；认证、独立来源/完整 runtime 重跑仍分开。

无新 crate、外部依赖、wire schema 或版本变化。既有 crate 依赖图和12项架构声明不变。控制仍不等待AI、网络或文件；新接收层只服务停止后的有界证据路径。

## 行为证据

既有完整 World socket 事务改为新 receiver：实际 FrameWriter/FrameReader、固定独立启动预期、逐批原始历史、完整最终回执校验及真实精确 ACK；全部原始事件与 fixture 一致，sender 回收，成功后追加拒绝。控制时间明确是注入的原生 fixture，不冒充实际生产父进程启动组合。

新增两项行为测试覆盖：

1. 即使 reader 按外来 runtime/generation 配置且解码成功，receiver 仍拒绝；错误 correlation、错误消息类型、提前损坏回执、重置 reader 后帧重放以及不合法初始窗口均被拒绝。无批内前缀、无 ACK 结果、错误后拒绝重试。
2. 连续真实帧保留原始前缀后，缺失最终回执、损坏回执或与固定900ms窗口不符的原始心跳历史均拒绝最终批次；完整原始旧前缀保持不变，即使补发正确回执也不能恢复本会话。

之前实际 executable 十二例（成功、取消、看门狗、入口故障、缺失/错误/迟到 ACK等）继续回归通过，全部子进程回收；实际 stream 父端仍只保留证据并解码回执，未错误升级其资格范围。

## 冻结源资格

macOS 必需 fmt/check/clippy/test 全部通过，protoc35.1生成一致性和12 crate架构元数据通过。Linux locked/offline构建、完整check/test、原生Worker/Agent/ONNX和普通运动supervisor回归通过。两端各 **1665项 /37组 /零失败 /零ignored**；视觉过滤各62项，51个原生证据标记逐项一致。两端测试并发为2，没有调整控制、source、grant、lease或交付期限。

**530个源码/schema/模型/资产/模板指纹**两端与当前源码一致。相对实际流式交付基线，仅八个输入变化：platform process导出、validation导出、world_validation导出、world_session内部配置检查可见性、新world_receiver、protocol Header getters及行为测试、worker原生fixture。既有模型、schema及生产worker发送路径未变。

既有实际本地 Run 与独立 SDK 回放：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|mac|214a9c0d3da9bf5679ffb8396ce3a140|2210|3|1|Completed / Verified|
|linux|ba247599bbf1cdd2d0b5636ac1c28491|2372|3|1|Completed / Verified|

原始RGB、完整张量和4096项输出文件、Check兼容、Check/Run拒绝及不覆盖均独立复核。Linux Agent26、ONNX16、普通运动监督 Verified/stationary/Clean/reaped通过；普通运动监督不代表完整视觉监督。

开发期间一次 helper 返回型装配错误、两次只读测试参数借用修正均保留开发日志；最终源冻结后重新完整资格，两端源码期间未变。两个资格 harness 全部终态。唯一 owned Linux 容器 `0ad088294e9252a7ab7c7be0a09b754c3b9fea1493b1cbc13ffe6df415d2ca9f` 已停止/移除，并独立确认不存在。

最终证据：

- `/tmp/kinetra-world-bound-receiver-qualified-verification.json`
- `/tmp/kinetra-world-bound-receiver-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-bound-receiver-qualified-final-*.log`
- `/tmp/kinetra-world-bound-receiver-qualified-linux-*.log`
- `/tmp/kinetra-world-bound-receiver-qualified-mac.py`
- `/tmp/kinetra-world-bound-receiver-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-world-bound-receiver.py`

## 后续

接收层现在可用于独立固定启动预期的父端；接下来需要把可信启动/来源/校准/入场范围传入 production WorkerSession World monitor，再将实际流式子进程的最后 ACK 接到该接收层。启动元数据必须在消费证据前与可信配置核对，不能把未经检查的物理事件当预期。

实际跨进程视觉监督、非成功证据交付、联合离线重跑、持续视觉、公开Agent及真实硬件仍未完成；独立CLI→Agent / supervisor→runtime提案状态不变。完整目标active，整体工程估计仍约63%，不按测试数量换算。
