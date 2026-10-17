# World 原始终止证据的会话绑定接收验收（2026-10-04）

## 范围和接收约束

新增 `WorldSessionTerminalEvidenceReceiver` 与 `WorldSessionReceivedTerminalBatch`，在既有已认可的 platform/process 职责内固定独立 World/call/session/authority/lease 预期、correlation 与可信停止原因。原因来自可信调用/生命周期事实，不从 peer receipt 复制；排队取消不等于已应用取消，成功与取消竞态仍须由完整实际证据判定。

成功接收与终止接收复用私有 frame guard，保持原成功公开接口。逐批复核 MessageKind、runtime、generation、correlation 与证据 frame sequence；即使调用者换了 reader context 或重建 reader，也不能更换冻结身份或重置证据帧顺序。FrameReader 先校验 framing/version/完整正文和有界尺寸，接收层不会代替认证。

每批最多13个原事件，累计4096项；最终完整原始 terminal profile 通过后才原子保留最终批次、封存并返回 receipt/原 Episode/contiguous EventSequence，调用者随后才允许 ACK。缺失/外来/mixed outcome、gap、moving feedback、错误独立 cause 或 frame 替换均拒绝，不返回 ACK token，不提交失败批次前缀，保留此前原事件并锁定失败。完成后额外批次拒绝。Superseded/无效启动配置在接收前拒绝。

该接口不拥有 socket/model/runtime/actuator，不改变控制路径。它仅接受上轮有限 ControlledStop/watchdog 终止 profile；adopted/partial Stop、task deadline、grant/source 到期后的其他停止、异常 fallback 未被此接口证明。

## 原始设备行为与实际通信

扩展既有真实 native 输入/输出与实际仿真 owner 的五例事务：CallerRequested、SessionEnded、Shutdown、exclusive watchdog、receipt-relative renewal 后取消。原始三流归档保存/重开和 runtime causal replay 继续验证；控制决策时间明确注入，并非真实墙钟停止通信或硬件资格。

五例的全部原事件经实际 UnixStream pair / FrameWriter / FrameReader 按13项单飞传输，最终 terminal receipt 独立严格验证通过后才确认。发送端逐批检查准确 correlation、Episode 与最后原事件序号；父端最终保留历史与原 owner 完全相等。发送线程有界等待并回收。

CallerRequested 原始历史额外验证六种最终错误：缺失 receipt、外来 execution receipt、混入成功 receipt、序号 gap、将实际 stationary Stop observation 换成原运动 velocity、独立预期原因改为 Shutdown。每例真实 socket 最后批次没有 ACK，发送端观察关闭，父端保留原先完整前缀并拒绝重试。另用真实编码/解码、外来 reader scope 检查 runtime/generation/correlation/kind 替换与 frame replay；失败不得逃出 ACK token。完成后的追加批次以及无效 heartbeat window / Superseded 配置均拒绝。

新增标记明确 `actual_socket=true injected_control_time=true production_monitor=not_evaluated`。生产 WorkerSession 仍为成功回执交付；非成功仍返回错误并保留实际停止归档，尚未把终止 sender / 生产 monitor 接上。旧纯 terminal 标记中的 `transport=not_evaluated` 保留其原验证范围，新接收矩阵单独标记实际 socket 证据。

## 架构、复核与后续

仅修改5个源输入：platform process/validation/world_validation 导出、world_receiver 实现、worker vision_tests 既有行为矩阵。无新 crate、文件模块边界、依赖、live schema 或 protocol version；platform 仍仅依赖 core/protocol。world_receiver.rs 249行，负责同一有限会话 frame 绑定与原子 outcome 接收；private guard 不暴露可切换结果类型的接口。大型 native fixture 保留集中行为证据例外。

开发首次构造 MotionObservation 的参数顺序与返回类型错误已修复；新增 fixture 借用/lint 修复时遗漏一处 dereference，首次资格在 check 正确失败。失败日志及当时 harness 已保留 `/tmp/kinetra-terminal-receiver-dev-*`、`/tmp/kinetra-terminal-receiver-first-*`，不覆盖、不称为资格通过。修复后完整资格重新开始，未放宽任何拒绝规则。

后续继续 stopped-only terminal sender、生产 monitor 对真实成功/取消竞态的判定、partial/adopted Stop/期限失败证据，再推进公开 Agent/CLI 和完整视觉监督入口。独立 CLI→Agent、supervisor→runtime 提案状态不变。完整目标 active，整体工程估计仍约63%。


## 最终资格与原始证据

macOS ARM64 的 cargo fmt/check/clippy/test、protoc35.1生成一致性和12 crate依赖元数据全部通过；Linux ARM64 locked/offline build/check/test、原生Worker66/Agent26/ONNX16和普通运动supervisor全部通过。两端各 **1672项/37组、零失败/零ignored**，原生视觉各 **59组标记精确匹配**，**537个源/schema/模型/资产/template指纹**两端和当前实现一致。实现资格期间未变；macOS并发2、Linux并发1，未声称并发负载或所有体系结构资格。

独立核验脚本exit0，核对指纹、5个变化源输入、所有原生标记/测试计数、原始RGB/12288输入张量/4096完整输出、Check/Run拒绝及不覆盖、真实local Run与独立SDK重开回放。macOS generation `75d6200fb24bf2cda04c9099cde7ede5`（2030物理事件）、Linux `f82f109b31bb9cd579bea2d01f11e6fb`（2309物理事件），各World3/校准1、Completed/Verified；model_deployment仍not_evaluated。该Run/SDK为既有路径回归，不把新注入控制时钟的terminal receiver fixture称为生产终止回放。

本轮唯一owned容器 `5f70af5b63f56cadbd3fb4604acab3652659a6abce6e9f1cfe90beb7f38d6e04` 已停止、移除并独立确认不存在。Mac/Linux资格harness和全部开发检查均终态。旧并发超时记录保持原结论，不宣称由本轮确定根因。

证据保存于：

- `/tmp/kinetra-terminal-receiver-qualified-verification.json`
- `/tmp/kinetra-terminal-receiver-qualified-verification.log`
- `/tmp/kinetra-terminal-receiver-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-terminal-receiver-qualified-final-*.log`
- `/tmp/kinetra-terminal-receiver-qualified-linux-*.log`
- `/tmp/kinetra-terminal-receiver-qualified-mac.py`
- `/tmp/kinetra-terminal-receiver-qualified-linux.py`
- `/tmp/kinetra-verify-terminal-receiver.py`
