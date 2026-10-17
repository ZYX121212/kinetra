# 0.8 模型提案与原物理调用的动作前绑定

日期：2026-10-06。落实已认可 0.8 方案中的 response/call ID、不可变参数与 InvocationId 关联，沿用原 adapter / worker / supervisor 模块，无新增依赖或依赖边界。

worker 从原任务预分配槽位生成 next_invocation_id，状态反馈在动作之前公布。新的 invoke-bound 命令检查该身份与当前物理槽位完全一致，随后仍执行原上下文、目标、预算、能力、Authority 和双 Safety 检查。该身份不是设备句柄或许可。完成反馈返回同一身份，原物理 WorldIntentProposed 记录也包含该 InvocationId。

BrainCallJournal 在已接受的 Tool 阶段新增 bind_action。它要求原 response ID、原 call ID 与全部已接受类型参数完全一致，只接受 InvokeSkill 和非零 InvocationId。记录包含原任务/会话/时钟、尝试、response/call ID、全部六项语义参数及原 worker invocation；使用原独占文件、sync、关闭、重开及完整字节检查，IO 在非控制的 blocking worker 上运行。写入期间失败或取消会使记录器保持 poisoned，绑定不能重复或改写。InvokeSkill 的结果继续入口要求绑定已经成功。

supervisor 在原状态检查通过之后、发送 invoke-bound 之前等待原绑定发布成功，收到结果再检查返回的 invocation_id。目标拒绝明确无执行，保留原提案绑定；后续重新观察可以选择更正目标。拒绝不会消耗物理槽位，因此更正提案可使用同一尚未执行的候选 InvocationId；单独 ActionBinding 不是执行发生或成功证据，必须结合原 tool result 与物理档案解释。未启用记录时仍使用 invoke-bound 做独立身份检查，但没有持久模型绑定证据。

新增两项记录器行为验证原提案完整关联、外来 response/零身份拒绝、重复绑定拒绝，以及文件碰撞保留原字节、poisoned 后无结果继续。新增实际子进程案例验证状态公布身份、实际物理档案 WorldIntentProposed 的身份一致，以及新上下文带旧 invocation 不会生成第二物理动作。固定刺激不能替代真实模型任务验收。

最终冻结 972 个原文件，macOS 原 worker/示例构建及 fmt、全工作区 all-targets check、严格 clippy、全工作区 all-targets test 全部通过。macOS 和隔离 Linux 各 1,866 项 / 45 组，零失败、零忽略；原 91 个 native 标识在两个完整日志各出现一次。四项新增绑定行为案例两边均通过，原 worker 188 项、模型记录器 10 项、supervisor 记录化 4 项、实际 Brain 会话 8 项均通过。

Linux 固定镜像、离线原生 ONNX 与 612 项选定输入完成全工作区资格，以及原 19 场景进程回归、13 项 receipt 故障、公开/部署/运行 SDK、原事件和独立档案重放。专用容器已停止、移除并独立确认不存在；较早冻结版本的 Linux 容器亦已移除。最终独立复核确认 live 与资格编译输入一致，差异仅为文档。依赖图检查仍通过原 13 个 crate。

完整复核为 `/tmp/kinetra-action-binding-reviewed-independent-verification.json`；macOS 资格报告为 `/tmp/kinetra-action-binding-reviewed-qualification.json`，Linux 原输入清单为 `/tmp/kinetra-action-binding-reviewed-qualified-linux-source-manifest.json`。完整测试日志为 `/tmp/kinetra-action-binding-reviewed-test.log` 和 `/tmp/kinetra-action-binding-reviewed-qualified-linux-test.log`，SHA-256 分别为 `24ae1dad1f6ab8c74a1ccf85b6673b29ea850f701578aa1114c0824ee836b6fa`、`7e19f56a99e985e62fc41d226a3ebc46f13828594910c14a9cf840850152b665`。本机证据路径不构成公共恢复 API。

首次严格检查发现冗余闭包，按原方法引用修正；第二次发现编排函数达到 111 行，将原参数核对整理为独立函数，并新增全部六项参数不符的拒绝测试。失败日志保留于 /tmp/kinetra-action-binding-focused-clippy.log 和 /tmp/kinetra-action-binding-focused-clippy-2.log。第一冻结版本只用于保留失败与原验证过程。新增 fixture 首次使用了不匹配的 identity 构造接口，按现有类型接口修正，失败日志 /tmp/kinetra-action-binding-supervisor-tests.log 保留；最终以修正后的最终修正冻结版本验收。

记录器及其集中 fixture 文件分别超过 500 行，已审视：仍各自只有有限模型记录阶段和相应行为验证职责，沿用已认可模块边界，不为行数引入新目录或 crate。

本轮是现有开发会话中的动作前因果绑定，不是完整去重协议、producer 认证或公共组合档案恢复。原 invoke 命令保留用于已有机械开发刺激，未声称它包含模型身份绑定。重复网络调用返回原进度/receipt、全部拒绝专用记录、原纯桥接空物理尝试与其他 admission/tick 故障捕获、独立公共组合重开仍待实现。真实 API 多步与纠错、Memory、实机、感知和学习验收仍未完成，完整愿景 goal 保持活动。

后续检查点：[原模型调用重复提交验收](audit-0.8-call-dedup.md) 已接入本地 worker 原 scope/key/参数去重及原反馈返回，保持本节原动作前绑定。完整生产重复调用协议、公共组合重开及真实模型验收仍未完成。
