# 0.11 第三十一检查点：完整模型请求的有界输入估算与原预算记录

沿用已认可模型适配器、原记录和预算/续接回放职责，在现有模块内增加普通实现和测试文件；无新 crate、依赖、供应商、身体、依赖边或协议 envelope 版本。

## 原请求的候选输入估算

每个实际 model invocation 前，对完整规范 ModelRequest 执行有版本的估算，再按原规则保留预算。最终方法为 normalized-json-ascii-quarter-utf8-third-v1：序列化后 ASCII bytes 向上除四，非 ASCII UTF-8 bytes 向上除三，两者相加；包含全部消息、工具 schema、原 reasoning/call/result 续接、JSON 转义和规范元数据，不切掉内容或把跨任务全部历史挂载进来。

该方法是明确标记的候选估算，不是供应商 tokenizer、严格 token 上界或实测 usage；字节类型的权重不同并不证明任何特定语言/模型的精度。估算超过 8,000 时 Capacity 在调用供应商前返回；不存在新 request admission、attempt、tool_call 或预算保留，原 root/身份/截止时间保持。这里的零 admission/reservation 指模型适配器的原 Runifold 预算；可信入口若已消耗任务侧预约，不由该估算退款。正常候选仍按完整规范 byte 数加原 2k 输出预留计入原累计预算，不改成较小的估算值、不退款、不重置。收到供应商报告后继续独立执行上一检查点的 8k 输入、2k 输出和累计限制；估算不能替代报告或物理验证。

原先试用统一 bytes/3，在完整 Memory/Context 既有场景的 27,500-byte 规范候选上估算为 9,167 并提前拒绝，导致已有联合回放测试失败；该试验未通过资格。最终固定字节类型权重，保留同一 8k 上限与全部续接；模型适配器既有联合查询/动作测试恢复通过。测试替身的零/低 usage 不构成估算准确度或真实超窗口证据，未用它宣称真实供应商通过。

## 不可变预算元数据与独立回放

新 model root 保存 input_budget_profile：method/version、最大 estimated/reported input 和 output。每个 admitted request 保存相同 profile、完整规范请求 byte 数与 estimated_input_tokens；原 admission tokens/turns/tool_calls、maximum_tokens、检查时刻和原请求对象继续保留。metadata 位于现有有限规范记录 payload，既有 envelope v1 不变，不作为 provider wire 参数或权限。

BrainBudgetHistory 的原接受前缀及 BrainClosedHistory 的每个 admission（含 pending/rejected tails）从完整原请求重新序列化、重算估算，并逐项核对原方法/版本/限制/数值。BrainContinuationHistory 复用原预算核验。原记录缺失估算信息时明确 input_estimates_recorded=false；新 root 有 profile 而请求缺失、或旧 root 无 profile 而请求却声称新 profile 时拒绝，不用当前估算补写历史。原只读 replay 不创建新会话或预算。

公开原预算/完整历史 evidence 提供 input_estimates_recorded；该标志只表示原方法、限制和测量已核对，不表示实测 tokenizer。无 admitted request 的新 root 只证明原 policy，不能称为模型调用资格。

## 行为证据

完整 UTF-8 大上下文实际 file gate 在 provider closure 前 Capacity，原预算 reservation/admission 为零，原 root 留存且 close 后独立冷重开。32,000 与 32,001 个完整 ASCII 规范 bytes 分别估算为 8,000 与 8,001；边界候选保留原 34,000 单次 budget reservation，超界不消耗新预算。Unicode 用完整 JSON/UTF-8 字节独立重算，不按 Rust 字符数或正文长度替代规范编码。

两个原接受 turns 保存 profile/estimate 和原预算；独立接受前缀核对错误 byte 数、估算值、缺失元数据、未知 method/version 和加大限制均拒绝。完整 closed-history 测试实际替换 estimate 并重新封装原文件和 producer close 摘要：结构 extent 仍有效，但完整语义 verify 拒绝伪造值，原 admission counters 未动。另一完整 legacy history 移除估算字段后保留原消息/预算连续性，独立重读 accepted=2/admissions=2，估算标记明确 Unknown。

上述命令和规范 model response 由 fixture 控制，provider=none，未声称模型自行选择 Memory 或压缩成功。此前真实 DeepSeek 正常/恢复来源已用本轮 supervisor/Worker 构建、独立 roots/close 和完整 planning observations 只读回放通过：原目标完成、分别 3/4 个原物理动作及完整模型 budget/message/Worker 关联保持，311 个原来源摘要一致。旧估算 metadata 仍缺失，未补写其原预算，new_execution=unavailable、new_api_calls=0；不声称本轮新 live API 或估算精度已验收。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,188 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,143 个输入，其中 741 个编译/架构输入；相对第三十检查点 7 个编译输入变化，包括 2 个现有模块内普通实现/测试文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及三项新增输入估算/原历史文件 gate 标记，另核对原 DeepSeek 完整来源回放；最终文档更新后再次核对编译源码。

证据见[固定源码资格](../tmp/model-input-estimate-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/model-input-estimate-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/model-input-estimate-qualification-2026-10-08/checkpoint-summary.json)、[完整测试日志](../tmp/model-input-estimate-qualification-2026-10-08/test.log)与[既有真实来源的本轮回放](../tmp/model-input-estimate-qualification-2026-10-08/original-deepseek-replay.json)。

## 尚未完成

候选估算需要与各供应商实际报告校准，usage 缺失与真实零值还未建立独立可用性契约；当前完整历史达到估算/byte/累计上限仍明确停止，尚没有可核验 checkpoint/供应商兼容窗口压缩。真实模型跨任务 Memory/Context/新观察纠错、三类完整 Memory/生产 IO、跨地图标定、现场设备与相机仍未完成。完整愿景 goal active，本轮不替代 B9/B10 完整验收。
