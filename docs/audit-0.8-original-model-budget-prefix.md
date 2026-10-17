# 0.8 原模型预算与准入判断时刻

日期：2026-10-06。本轮补齐原记录中缺失的预算和时间依据，在现有模型适配边界内增加原预算前缀验证，无新目录、crate、依赖、依赖方向或 Cargo 测试目标。

记录端 Request 增加原 maximum_tokens。Request、Decision 与 ToolResultDecision 可携带 checked_nanos，值是实际准入判断使用的同一个 Instant 转换到原模型记录 epoch 的纳秒。记录落盘时间 at_nanos 仍单独保留；一次成功判断后的记录 IO 可能跨过期限，不能把落盘时刻当成原判断时刻。begin/accept/commit 的原时刻在普通非控制调用处采样，并传入原期限检查和记录方法；未记录调用仍按自身当前时刻检查。没有改成虚构历史时钟或为旧任务创建新期限。

checked_nanos 是向后兼容的可选 frame 字段，缺失时不序列化；旧 canonical 记录保持可读与原字节形式。读取拒绝晚于自身记录时间的判断时刻。旧记录缺失判断时刻时，预算前缀校验明确拒绝，不能用 recorded_nanos 代替。这不把旧记录改为已经验证预算的记录。

公共 BrainBudgetTurn 只选择独立重开的 request/response/decision；BrainBudgetHistory::verify 从原 Root 的同一 task/session/clock、轮次零开始验证显式选择的连续已接受前缀。每次以原规范化 ModelRequest 的真实序列化字节数加 MAX_OUTPUT_TOKENS 重建累计预留量，对照原 admission_turns/tokens/tool_calls；原 maximum_tokens 必须有界且不变。供应商报告的 input/output 用量独立累加并检查输出上限和总额度，所有加法检查溢出。原 begin、response 记录、accept 判断和 decision 记录的时序及原 deadline_nanos 均须一致。

这是原预算和判断时刻的一项只读校验，不创建 BudgetTracker、不恢复或重置额度、不采样新时钟、创建 provider 或执行许可。显式前缀不是完整生产者计数；失败/中止尾部、原工具 offer 的状态依据、消息续接、响应/调用去重、取消来源、所有跨轮次关联和生产者认证仍未由这个 API 证明。它不授予权限或宣称完整模型因果重放。

两项新行为测试用实际原 journal producer 和受控 provider 响应：两轮真实记录的累计预留、报告 token、工具计数和判断时刻符合原值；旧缺失元数据仍可 canonical 重开，但预算未知。遗漏第一轮、空前缀、额度续期、计数归零、期限到达、缺失判断时刻、输出超额及数值溢出均拒绝。旧动作/回执关联回归保留。测试不代表真实云端模型或物理任务验收。

首次增加的选择对象无法派生 Debug，因为原记录有意不暴露任意载荷诊断；改为仅可复制的借用对象，没有给原记录增加 Debug。严格检查随后拒绝测试夹具缺少分号，已修正。失败日志保留于 /tmp/kinetra-admission-history-focused-clippy.log、focused-clippy-2.log；修正后的 focused-clippy-3.log 严格检查通过，模型适配 43 项定向测试初步通过。额外初步 Linux 环境缺少 Clippy 组件，原受控记录类型编译错误也被复现，均不算通过的 Linux 资格。该临时容器已移除；它的原日志保留。

原记录模块 546 行，已审视仍为同一有界原记录生命周期；预算只读实现 242 行、新测试夹具独立放于现有模块的普通文件。固定源码验收已完成：994 项输入保持原哈希；验收后比较当前工作区的 636 项编译输入和资源，均与快照一致。macOS 执行程序及示例构建、全工作区格式、编译、严格 Clippy 均通过；单次完整测试通过 1,900 项、45 组，零失败、零忽略。原 91 项 native 检查标记各出现一次；新预算案例、既有命令历史/关闭、模型与 worker 关联、组合入口、独立物理/任务重放均在同次原始运行中通过。

最终 Linux 使用相同固定源码与无网络容器，实际构建 worker/supervisor，并定向通过协议 207 项、模型适配 43 项、执行端会话 21 项，共 271 项、13 组，零失败、零忽略。本轮两项预算案例在两个平台均通过。Linux 是这些目标的定向验收，没有宣称 Linux 全工作区或 Clippy 验收。最终与初步临时测试容器均已移除，并独立查询确认最终容器不存在。

原始结果/日志哈希为 /tmp/kinetra-admission-history-qualification.json、/tmp/kinetra-admission-history-linux-qualification.json 及对应日志；独立验证报告为 /tmp/kinetra-admission-history-independent-verification.json。macOS 完整测试日志 SHA-256 为 cbf198ddd15530f87c8f43b1a58718a0b7c3c0490a43c581179cb579ea8a7cb8。最后增加的输出超额/溢出夹具亦包含在最终固定源码验收中，/tmp/kinetra-admission-history-focused-clippy-4.log 严格检查通过。前述失败与初步测试记录未覆盖或替代最终资格。整个愿景目标保持活动；后续仍需完整状态/消息/模型历史、真实 API 恢复、Memory、相机和实机证据。
