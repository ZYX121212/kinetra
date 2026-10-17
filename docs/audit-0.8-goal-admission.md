# 0.8 基于原验证事实的动作前目标约束

日期：2026-10-06。落实已认可方案中“新 call_id 不能绕过已满足子目标”的要求，沿用已有 runtime / worker 模块，没有新 crate、目录、依赖或依赖方向。

## 修复的缺口与实际改变

原 Brain 提示要求模型只选择 remaining_targets，但可信 worker 的 start_step 只验证实体属于原任务三实体范围。已经验证到达的目标仍可能被重新选择；提前 home 也可能进入物理执行，然后才在目标评估中发现任务尚未完成。给模型的提示不能替代动作前的可信约束。

`VisitAndReturnEvaluator` 新增公开、只读的 `require_next_selection`，基于独立接受的原目标事实拒绝已完成任务、外来实体、已访问目标、目标未全满足时的 home，以及坐标系不一致或 home 偏离原测量起点。查询不会修改事实、预算、时间、记录或生成权限。成功仅表示目标约束允许；原任务时限、来源新鲜度、能力、Authority 和两次 Safety 仍是独立必要检查。特别是没有把前一已结算子任务的旧租约错误地当成新步骤的生存时限。

实际 worker 在申请新物理尝试、绑定子计划、激活提案、产生新设备状态版本或开始设备 admission 之前调用该约束。拒绝不会增加物理槽位或动作预算，不产生新设备动作，原验证事实、测量 home 和进度保持不变。错误以具名 `VisitGoalError` 保留，worker 的嵌套错误来源亦保留。

Brain 开发会话将这一拒绝报告为 `proposal_rejected=true executed=false`，包含具体目标错误和原 feedback。记录化路径仍先保存并重开原前缀再回应；拒绝不销毁原任务。supervisor 原调用流程消耗已读上下文，下一轮需重新观察，因而可以改选尚未满足目标并完成原目标。此前 model/查询配额仍消耗，整体 24 次模型及 64 条会话输入上限不变；没有新的无限重试或物理重复执行机制。

## 行为证据

新增领域行为测试验证候选检查不能凭空标记访问、提前 home/外来目标/错误坐标系/已访问目标/偏移 home 拒绝，并以受控 sealed 结果接受原目标事实后允许最后 home，真正完成后拒绝新的选择。它是受控领域证据，不是实际设备或真实 API 证明。

新增设备拥有者测试使用真实持续 Sim 控制与结算，验证拒绝前后记录数、物理尝试数、储存槽位、实际反馈不变；首次目标真实完成后，即使新查询产生了新上下文，仍在动作前拒绝重复目标。随后剩余目标和原 home 正常完成，总共仍只有三次物理尝试。

新增实际子进程测试在记录化 Brain 会话先尝试提前 home，再实际到达第一目标，然后以新查询上下文重复选择同一已访问目标。两次拒绝均明确无执行，前缀保留原进度，没有生成额外物理子档案；更正选择后真实完成另外的目标和 home，只有 step-0 至 step-2。固定刺激用于机制验证，不能当作真实模型自主纠错的验收。

首次领域测试忘记先让 coordinator 接受原 settlement，评估器正确返回 ClosedTask，失败日志 `/tmp/kinetra-goal-admission-runtime.log` 保留。测试已改用原有受检 settle/apply 辅助方法，不放宽领域规则。修正后的领域、设备拥有者和实际会话检查通过，原 38 项 autonomy 相关案例通过，严格目标代码检查通过。

## 全工作区资格

冻结 970 个原文件的副本完成 macOS 的 fmt、全工作区 all-targets check、严格 clippy 和全工作区 all-targets test，原 worker 与公开示例构建也通过。macOS 和隔离 Linux 均为 1,862 项测试 / 45 组，零失败、零忽略；原 91 个 native 标识在每个平台完整日志各出现一次。新领域、拥有者和实际子进程三项目标约束案例在两边均通过，worker 共 188 项。

Linux 使用原固定镜像、原生 ONNX 与 612 项选定输入，离线完成完整测试，以及原入口、部署/运行/公开 SDK、档案重放、原事件、19 场景回归和 13 项 receipt 故障场景。独立复核确认冻结文件与资格输入一致；复核时 live 差异只有文档，没有编译源码变化。专用容器已停止、移除并独立确认不存在。

完整复核证据为 `/tmp/kinetra-goal-admission-independent-verification.json`，macOS 资格报告为 `/tmp/kinetra-goal-admission-qualification.json`，Linux 原输入清单为 `/tmp/kinetra-goal-admission-qualified-linux-source-manifest.json`。原始完整日志分别为 `/tmp/kinetra-goal-admission-test.log` 与 `/tmp/kinetra-goal-admission-qualified-linux-test.log`，其 SHA-256 分别为 `27e249f4adc245394aa85ef1f795faeeedcf6eff82340ca016322bf8196eddd8`、`726493c0a4a650f6d35eeb525798a21e5420e412c6bb1c588bbfcc56b7688b51`。这些本机证据路径不构成跨机器可用的公共恢复入口。

## 仍未完成

本轮约束是实际新步骤的动作前检查；历史结果评估与只读档案重放保留原接受事实的语义，不会改写旧历史或授予重新执行权。它不是 producer 认证、完整调用去重协议或公共任务恢复入口。

模型 invocation 与物理 InvocationId 的不可变直接绑定、拒绝操作的完整专用记录、组合档案公共重开、原纯桥接空物理尝试与其他 admission/tick 错误捕获仍需接入。真实模型的多步任务与实际反馈纠错、Memory、实机、真实感知和学习验收仍未完成；完整愿景 goal 保持活动状态。

后续检查点：记录化开发会话的动作前 response/call/参数→原 worker InvocationId 绑定已在 [模型提案与原物理调用绑定验收](audit-0.8-action-binding.md) 接入并独立验证；完整去重、全部拒绝记录、公共组合重开与真实模型验收仍需完成。本节不改写本轮原资格范围。
