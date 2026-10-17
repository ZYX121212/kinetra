# 0.8 原模型消息续接前缀

日期：2026-10-06。沿用现有模型适配边界，新增纯只读 BrainContinuationHistory / BrainContinuationTurn；无新目录、crate、依赖或依赖方向。原生产端的初始消息与工具结果消息改为内部纯函数共享，文本、数据结构和判断规则保持一致。

验证从 Root.original_context 与原系统消息开始，逐轮重建 Assistant 原响应和 Tool 原反馈；下一次 Request 的全部 messages 必须逐字段一致，不能用后来的请求重新建立初始上下文。原预算前缀同时验证，选择必须从 attempt 0 连续开始且不超过 24 轮，先检查容量再分配集合。重复 response/call 身份被拒绝。

每个工具响应必须提供原 ToolResult 和接受的 ToolResultDecision，同任务、会话、原模型 clock、attempt；记录与原判断时刻保持因果顺序，反馈实际判断不得超过原 deadline。反馈完整 payload 的 response/call/result 必须一致，原 raw_arguments 必须与结构化参数一致，工具须实际出现在该 Request 且 schema 与当前已审查工具一致，参数须通过同一原解析器。末轮无工具响应不接受额外反馈。每轮重建消息仍受原上下文容量限制。

当前接口仅支持成功解析且当轮提供的工具调用。RejectedProposal、失败/中止尾段、原始 allowlist 与状态来源、取消来源、完整 producer closure 和生产者认证尚不在验证范围内。选择的最后一轮反馈没有后续 Request 可以比较；其真实性仍须独立 worker-feedback association，不能凭本接口声称物理动作或设备成功。受控两轮响应用于行为测试，不是真实 OpenAI/DeepSeek 请求或私有推理证据。本接口不恢复模型会话、不申请预算、不创建新 clock、无 provider/device/permit。

验收：固定源码 /tmp/kinetra-continuation-history-final-source 共 996 个文件，当前工作区 637 个编译/资源输入与最终固定源码一致。macOS 单次完整 workspace/all-targets 测试 1,902 项、45 组，零失败、零跳过；fmt、check、严格 Clippy、Worker/Supervisor 与验收示例构建均通过，原有 91 项原生运行标记各出现一次。原消息测试覆盖实际记录的两轮续接、Root 上下文替换、反馈替换/遗漏、原判断时刻缺失、跨会话及无工具终止响应。额外将下一轮请求中的反馈改成相同长度的文字，明确断言原预算校验仍通过而消息续接必须拒绝；不是以预算变化代替内容检查。

同一份固定源码、锁定 Linux 镜像 sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950、网络关闭：构建 Worker/Supervisor 后，protocol 全目标 207 项/11 组，模型模块全目标 45 项/1 组，真实 Worker brain_session 21 项/1 组，共 273 项/13 组，无失败或跳过。这是所列模块的 Linux 范围验收，未声称 Linux 全工作区或 Linux Clippy 已验证。所属测试容器已停止、移除，独立查询确认不存在。

完整 macOS 测试日志 /tmp/kinetra-continuation-history-final-test.log 的 SHA-256 为 ccb451f1e3c4f78a0c9f7b28840e8b603e17c00d28a4a2315d1ff01c58028e00。独立验证报告 /tmp/kinetra-continuation-history-final-independent-verification.json 同时检查六项 Mac 结果、全部原始关键用例/标记、Linux 四项结果和源码哈希、当前编译输入、容器不存在。报告 SHA-256 为 eff5a5a3b8fa7397772725f3c60d50e9e762e52329c391a90bb26410bad19b79.

第一次固定源码严格检查因测试函数 102/100 行失败，原记录 /tmp/kinetra-continuation-history-clippy.log 和 qualification.json 保留，没有把该轮计入通过。删去与预算测试重复的成功计数断言后，重新固定完整源码并完成上述资格；行为断言保留。当前调用环境未配置 OpenAI/DeepSeek API key，未发生真实 provider 验收。整个愿景目标保持活动，后续仍需完整模型历史/状态来源、真实 API 与恢复、Memory、相机和实机证据。
