# 0.8 原模型与 worker 命令回执关联

日期：2026-10-06。沿用已认可模型适配边界，不增加 crate、目录、依赖、依赖边或构建目标。上一轮原模型动作对象关联之上，BrainActionBinding::verify_worker_feedback 接收独立重开的 worker command-close、完整命令记录、原输入序号，以及模型 ToolResult 和 ToolResultDecision。

首先验证完整原 worker 命令关闭历史，不能将缺失或仍有待写记录的前缀缩小成完整记录。原输入必须完整，原 task/session、响应/调用 ID、invocation 与六项参数的规范化命令字节全部相等；上下文必须能无损表示为 worker 的 u64。仅关联原调用输入，缓存重复返回不能冒充原调用。本轮只接受已完成的本地写入；写失败、拒绝、缺失记录、未选中的输入或替换结果均拒绝。

模型反馈必须使用原 scope、attempt、模型记录时钟，并发生在原动作绑定之后；结果载荷精确关联原响应/调用标识及 worker 原响应字节，模型续接决定必须为精确接受记录。worker 和模型的时钟是不同的独立 epoch，不能直接比较它们的时间数值。返回仅是只读关联成立，不提供 device、permit 或当前执行权限，也不是远端 ACK、物理成功或生产者认证。

两项新行为测试沿用实际模型记录 producer 和受控 provider，使用独立编码重开的完整协议历史夹具。验证原回执即使 verified=false 也保持原字节，不把关联误认为物理成功；完整原本地写入、两个独立时钟及缓存重复历史可被验证，但缓存重复输入不作为原调用。逐一替换命令全部 12 项字段、回执、模型 scope/clock/attempt/time/kind/响应与调用 ID/额外字段均拒绝；截断完整历史、本地写失败、外来 worker scope 与拒绝的模型续接也拒绝。这些夹具不是已完成真实模型端到端验收的证据。

关联实现与模型记录夹具仍属于现有原记录生命周期职责；文件规模已审视，没有建立新的架构层。严格检查曾拒绝格式化字符串收集、测试夹具窄化转换及缺少分号，已修正，原失败日志保留在 /tmp/kinetra-worker-feedback-focused-clippy.log。

固定源码验收已完成：988 项输入保持原哈希；当前工作区的 632 项编译输入与资源仍与验收快照一致。macOS 执行程序与示例构建、全工作区格式、编译和严格 Clippy 均通过；单次完整全工作区测试通过 1,897 项、45 组，零失败、零忽略。原 91 项 native 检查标记各出现一次，原命令历史、关闭、物理/任务因果重放及本轮两项新增关联行为均在原日志中独立核对。

Linux 使用同一份固定源码、无网络测试容器及离线 native 资源，定向通过协议 207 项、模型适配 41 项、执行端会话 20 项，共 268 项、13 组，零失败、零忽略。本轮两项关联行为在两个平台均通过。这是定向复验，不是 Linux 全工作区验收。测试容器已停止、移除，并通过独立查询确认不存在。

原始结果和日志哈希保存在 /tmp/kinetra-worker-feedback-qualification.json、/tmp/kinetra-worker-feedback-linux-qualification.json 及对应日志；独立验证报告为 /tmp/kinetra-worker-feedback-independent-verification.json。完整 macOS 测试日志 SHA-256 为 1a642bd8f70848561558afd21e129647b912dbaef4f4ab9b61c14c8880c26b1f。首次严格检查失败日志仍保留，修正后定向严格检查 /tmp/kinetra-worker-feedback-focused-clippy-2.log 及固定源码全工作区严格检查均通过。关联实现 341 行、记录行为夹具 991 行，已审视为同一有界记录生命周期职责，未机械拆分。

当前环境未配置 OPENAI_API_KEY 或 DEEPSEEK_API_KEY；本轮没有真实 provider 请求。整个愿景目标仍活动。还需在 supervisor 的公开离线入口中把独立 worker 物理/任务重放与本关联组合，验证原工具 offer 状态来源、历史预算及截止时间，建立真实 API、反馈恢复、Memory、真实相机和硬件证据。
