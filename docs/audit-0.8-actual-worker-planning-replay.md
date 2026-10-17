# 0.8 实际 Worker 规划观察关联验收

日期：2026-10-07。此前规划观察关联具备受控原始字节测试，并在实际 Worker 公共组合回放中检查缺观察和缺关闭记录拒绝；尚缺实际 Worker 原状态、下一次技能调用与完整模型历史的正向公共入口验收。本次补齐该路径，不修改生产执行或关联规则。

新增集成测试通过实际仿真 Worker 查询一次原状态，执行一次原 invoke-once 并取得 verified=true 的真实仿真反馈，再关闭进程并重开原命令记录。模型的两轮 read_state/invoke_skill 决策和模型日志是明确标注的受控输入，工具反馈采用 Worker 原始完整字节。调用 Supervisor 的 --brain-sim-replay --model-close --planning-observations，独立关联状态、所消耗上下文、六项调用参数、InvocationId、执行反馈和原物理子记录。成功输出保持 task_goal_verified=false、real_provider=not_evaluated、observation_authority=not_evaluated、new_execution=unavailable。

测试还一致重建模型侧被替换的观察、后续消息、预算累计及日志摘要。普通完整执行反馈关联仍能通过，但规划观察关联因独立 Worker 原字节不一致拒绝，且不输出部分成功声明。恢复原观察后再通过；原物理记录损坏仍在联合声明前拒绝。回放前后 Worker 文件字节完全一致，不重新执行动作或访问供应商。

首次测试失败是受控两轮关闭记录的 attempt 被误写为 0；生产检查正确拒绝。修正为最后一轮 1 后定向测试通过，首轮失败记录保留。新增普通测试叶文件位于既有 tests/fixtures 内，无新目录、crate、依赖方向、公共 API 或控制权限。

同源完整验收已通过：冻结 1,019 个源码与资源文件；Mac 单次全工作区 fmt、check、Clippy（-D warnings）和 test 均退出 0，45 组、1,941 项通过，0 失败、0 跳过，原有 91 个原生验证标记各出现一次。Linux 同一冻结源码的限定协议、模型、恢复场景及实际 Worker 会话范围共 15 组、317 项通过，0 失败、0 跳过；不是 Linux 全工作区验收。独立验证核对全部日志哈希、退出状态、新增实际观察测试和原行为；650 个编译输入与资源与当前工作区一致。测试容器已移除并确认不存在。

证据位于本机临时目录，清理或重启后可能丢失：

- Mac 报告：`/tmp/kinetra-observed-worker-qualification.json`；测试日志 SHA-256 `730e640e894316bea0b085083f5a01e354df163cfa09096f900e90e72bed0744`。
- Linux 限定范围报告：`/tmp/kinetra-observed-worker-linux-qualification.json`。
- 独立验证：`/tmp/kinetra-observed-worker-independent-verification.json`，SHA-256 `96ebeb4527d5fd57b045ca71f7c1485b745645357e66a3ec9bbf852b163c132f`。
- 首轮失败日志、受控模型失败文件及初次 Clippy 函数规模失败均保留；后者通过提取普通测试记录发布辅助函数解决，不放宽检查。

此验收证明实际仿真 Worker 的历史观察关联路径，不证明供应商真实性、观察来源认证、当前新鲜性、真实 GPT 自主任务、跨任务 Memory、相机或实机。整个愿景仍未完成。
