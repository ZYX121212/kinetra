# 0.11 第五十检查点：真实任务暴露的重复记忆输入容量

完整愿景未完成。本轮在真实 DeepSeek 仿真中发现：完成首目标后模型读取实际 task-progress-v1 与完整 v2 Context，下一次响应报告 9,791 input tokens，超过原 8,000 上限。原准入估算为 6,711，估算不是供应商 tokenizer。边界拒绝该提案，原任务没有伪造成功。本轮保留失败原记录，不能用后续新任务覆盖或续期它。

新 message-window profile v4 仅在后续完整 Context 的原 Memory query digest 相同、全部历史 records 逐字段唯一匹配时，将先前 Memory tool result 中重复的 records 改为带原 Memory/Context native-pair SHA 和完整 entry indices 的显式来源引用。其他原 Memory wrapper、query facts、原 assistant text 和原 Context 均不变。原 model journal/tool-result 与独立 Worker query/source 字节继续完整保留。不是删去历史、空结果、重置预算或重写权限。

v4 也支持含普通 assistant Text 与唯一 ToolCall 的已消费 State；只有后续新 State 和原 action 身份/时钟/版本满足原退休规则时才退休旧 State，普通文字逐字保留。未知/不完整/opaque/Reasoning continuation 不做这一替换。旧 v1/v2/v3 仍按各自精确规则重放，不混用新表示。

新增行为测试验证全部原记录保留、重复记录唯一匹配、query facts/assistant text/Context 完整保留、摘要与版本变化拒绝替换、错误权限/未知编码/缺失记录/重复匹配/逆序或 opaque 保留原文、旧 v3 闭合记录兼容，以及重封 request 中伪造引用/修改查询/代际被独立 continuation 重放拒绝。

仅改变现有非控制模型窗口与普通测试文件，无新 crate、依赖边、协议 schema 或设备路径。原输入、输出、累计 token、调用数、任务期限和控制界限不变。真实 provider 验收以最终新任务记录与独立重放为准。

## 最终资格与真实结果

最终固定证据目录为 `tmp/model-task-progress-window-final-qualification-2026-10-15/`：1,188 项固定完整输入、765 项编译输入；六个既有文件修改，新增一个普通窗口测试文件。七阶段全部通过：2,257 tests / 58 groups，零失败/ignored，13 crate 架构通过。首次资格候选中的嵌套引用篡改测试仍使用已投影请求重建原消息，因新引用导致它提前在表示校验处失败；已改从完整原日志重建，内部一致链通过后，独立原 Memory reference 检查仍拒绝伪造。该候选日志保留，最终全量资格在新固定目录重新运行。

旧真实 H 的 model/physical/planning 三条独立入口通过；新受控 v4 完整模型/Worker/Memory/Context 联合链、自动发布、完整 Context 与来源 CLI 的独立复核通过。原来源、编译输入和资格二进制摘要保持一致。

本轮两个隔离的真实 DeepSeek 任务分别位于 `tmp/deepseek-task-progress-live-1792038926452922000/` 与 `tmp/deepseek-task-progress-window-live-1792039909763190000/`。两者均实际完成首目标，原工具序列为 State→Invoke→Memory(task-progress-v1)→Context→下一 State 提案；最后提案因实际输入超限被拒绝，没有执行。第一次实际 input=9,791，v4 新任务实际 input=8,485，原上限始终 8,000。新任务另用了更短指令，任务身份/时间/响应文字也不同，因此这个差值不是控制变量下对单一优化效果的度量。

两个真实任务各五次模型原准入（50,000 reservation/100,000），总十次实际模型请求和两次 models catalog GET。完整原 provider response 与 Capacity decision 保留，未生成被拒提案的 tool result 或动作绑定。分别从独立原 Task/model 根和闭合记录进行 model 与完整 Memory/Context/planning/physical 重放，全部 exit 0 且 task_goal_verified=false，来源 SHA 前后一致；只读复核没有新增 API 或动作。凭证只经交互输入用于 provider 环境，runner 对全部证据做未泄漏检查，不进入录制或 Worker。

最终结论：真实 provider 读取实际进度及完整 Context 的原记录与来源关联已验证；读取后的完整任务仍因容量限制未通过。v4 来源关联表示和旧版兼容已通过完整资格，但不足以关闭真实进度决策验收。下一步进一步去除 Context 领域表示中的重复，保留完整数据及旧版重放，不放宽任何预算。长期 Memory/Knowledge、学习创造、真实硬件/相机与完整愿景仍未完成。
