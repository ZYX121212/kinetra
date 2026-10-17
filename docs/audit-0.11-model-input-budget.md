# 0.11 第三十检查点：供应商报告的单次输入 token 限制

在现有模型适配器与原记录回放中落实已认可方案的 8k 单次输入报告上限，没有新增文件模块、crate、依赖或协议版本。此检查点补足用量报告校验，不把它称为输入 tokenizer、压缩或完整 B10 资格。

## 运行与独立回放

公开 MAX_INPUT_TOKENS=8,000 明确表示单次供应商报告输入的接受上限，与既有 MAX_OUTPUT_TOKENS=2,000 和原任务累计 100,000 分开。模型响应接受前同时核对输入和输出报告；8,000 是含边界值，8,001 或算术溢出拒绝为 Capacity，合法工具建议也不会释放。失败保持原 request 的 admission 保留量、attempt 和原截止时间，tool_calls 不增加，reported accepted usage 不被提交；uncertain conversation 禁止重试续接或把原计数重置为零。

持久入口先保存完整原规范响应，再记录明确 capacity 拒绝。独立完整原记录冷重开保留拒绝响应及原单次 admission，不伪造工具结果、动作或成功。BrainBudgetHistory 在核验原接受前缀时执行相同报告上限；BrainContinuationHistory 与完整 BrainClosedHistory 的接受路径复用该核验，因此重封装的高输入接受决定不能仅靠未超累计额度通过。旧超限的 accepted history 会被拒绝，不把新限制伪装成旧执行已经符合预算；原文件仍可作为历史原字节读取。

输入未报告或 SDK 默认零值不构成已核验实际用量证据，保留既有规范模型表示。本检查点没有改变记录版本，也没有引入能区分缺失与零的供应商 usage 可用性契约。

## 三类不同限制

既有完整规范 ModelRequest 的 65,536-byte 体积上限继续限制消息/工具/schema/续接内容。既有保守 admission 将序列化 byte 数加 2,000 输出预留累计到原任务 100,000；学习专用原累计上限与工具隔离仍保持原边界。它不是精确 tokenizer，并且没有因供应商报告较少而退款或重置。

本次新的 8,000 报告上限在收到响应后生效，不能声称请求发出前已精确限制到 8k token，更不能补救已经发生的供应商费用。方案中的候选输入估算上限、可核验原 checkpoint 与连续窗口压缩仍需实现和独立验收。完整 reasoning/call/result 续接没有裁掉，所有已有正常/恢复/Memory/Context 进程测试继续运行。

## 行为证据

两个 provider 的规范 conversation 边界测试验证含边界、超界与 u64 溢出、原保留量不变、超限不增加 tool_calls、pending 为空、后续 UncertainResponse；这不是 live API。

原记录前缀测试通过实际文件读取核对含边界/超界/溢出与完整原 response bytes 不变。实际文件 gate 的超限响应保留原完整报告和拒绝原因；close 后独立冷重开与完整模型历史 verify 证明 accepted_decisions=0、attempts=1、tool_calls=0，没有重置原 budget。

当前锁定 Runifold 原生 OpenAI Responses encoder、event decoder 与 ModelStreamAccumulator 处理受控完整原事件。原请求输出上限 2k，原响应事件报告输入 8k 与 8k+1，在真实 SDK 规范化后分别接受/拒绝，并核对原保留量不变。该 SDK 行为证据不是真实 OpenAI/DeepSeek 调用，未证明供应商超过窗口的连续任务或压缩完成。

## 既有真实 DeepSeek 来源的本轮只读回放

另读取既有正常/恢复真实 DeepSeek 原 response 用量，单次最高分别为 4,317 与 5,683 token。用本轮重新构建的 supervisor/Worker 公共 replay 入口、独立 task/model roots/close 和完整 planning observations 重开原两条链：分别 3/4 个原动作、task_goal_verified=true、完整原模型 admission/消息/Worker 关联通过。保存本轮两个回放日志及完整原来源摘要清单，源字节未改，new_execution=unavailable。这是既有真实调用来源的本轮离线回放，new_api_calls=0，没有新供应商调用、Memory 跨任务决策或超窗口运行证据。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,184 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,140 个输入，其中 739 个编译/架构输入；相对第二十九检查点 6 个编译输入变化，包括 0 个现有模块内普通实现/测试文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及三项新增用量/持久记录/实际 SDK 标记；最终文档更新后再次核对编译源码。

证据见[固定源码资格](../tmp/model-input-budget-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/model-input-budget-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/model-input-budget-qualification-2026-10-08/checkpoint-summary.json)与[完整测试日志](../tmp/model-input-budget-qualification-2026-10-08/test.log)。

## 尚未完成

候选输入估算/报告可用性、可核验来源 checkpoint 与供应商兼容压缩、真实模型跨任务 Memory/Context/新观察纠错、三类完整 Memory/生产 IO、跨地图独立变换来源以及实机/相机仍未完成。完整愿景 goal 保持 active，不能用本轮报告校验替代 B9/B10 或物理验收。
