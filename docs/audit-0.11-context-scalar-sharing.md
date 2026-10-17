# 0.11 第五十一检查点：完整 Context 标量共享表示

完整愿景未完成。第五十检查点的真实任务读取实际进度和 Context 后，后续请求仍以 8,485 实际输入 tokens 超过原 8,000 限制；不得放宽限制或把部分执行称完成。本轮进一步减少完整 Context 的重复表示。

新 model projection `complete-typed-v3` 将 scalar decision guide 中每个实体完全相同的字段保留为一份 shared map，不同字段保留为显式 columns/rows。每行与 shared 合并精确恢复原 guide 的所有字段，身份、时钟、时间、版本、来源、几何、置信度和有效性不丢失；任意差异不得共享，空与单实体行数保持。不是摘要、省略、重新观察或推断。guide 的目标、预算、进度、机器人、收据、遗漏和记忆仍完整保留。

完整 packet 继续使用既有可逆 `kinetra-context-json-v2` byte/time 标记，v3 projection 额外把 World 中原 protobuf byte arrays 编成既有 `$bytes`，所有原字节恢复相同。其他数值数组保持原表示。whole-query digest 仍绑定原独立 Query archive，不能改成规范化 JSON 摘要；传输 v1/v2 不变。原 `complete-typed-v2` 的 pack 与 scalar guide 按原算法生成并匹配，原 debug projection 也保留。

仅修改已认可模型适配器模块及普通测试，无新 crate、依赖边、协议 schema 或执行权限。预算、当前 State 要求和控制路径不变。

## 已交付 Context 的历史窗口

标量共享的实际任务把 read_state 请求降到 7,750 实际输入 tokens，但下一动作提案仍以 8,118 超限被拒，原目标未完成。因此本轮进一步实现 window profile v5：完整 Context 必须先原样交付给模型并记录；只有紧随其后的原 read_state 结果保留相同时钟域、严格更新的时间、原有效状态与相同控制坐标系，而且仍包含全部原目标和 home，才可在后续请求中引用历史完整 packet。完整 decision guide、原查询事实、assistant text 和全部 Memory history（连同原 clock table）继续提供；原完整 packet 与 State 原记录保持，引用绑定两个 native-pair SHA、packet SHA 和原 query digest。引用使用不同 encoding，不能解码冒充完整 packet。模型仍须通过新 State 和原执行链才能动作。

v1/v2/v3/v4 窗口均按各自原算法重放；v5 不能混入旧记录。时钟、坐标系、时效、目标范围、权限或相邻关联不满足时保留完整 Context，不作省略。普通 helper 文件仍位于已认可非控制模型窗口模块，无新 crate、依赖边或目录边界。

原公共非录制 `BrainClient::respond` 已拒绝带 record_scope 的会话；录制请求先通过 journal binding 和 request file gate，原 tool result 先记录后才进入可续接消息。因此新的 journal 引用只在原录制链内产生，不因普通内存会话而宣称文件存在。新增实际 Worker 测试核验完整 packet 先交付、紧随原 fresh State、guide/Memory 保持、伪造 State SHA 或修改 retained Memory 被闭合记录拒绝。全部 115 项模型库定向回归已通过；最终工作区资格仍以新冻结目录为准。

## 最终资格、真实模型与独立复核

最终固定证据位于 `tmp/context-source-window-qualification-2026-10-15/`：1,190 项完整输入、766 项编译输入；相对第五十检查点修改十个既有文件，新增一个既有非控制模型窗口模块内普通 helper。七阶段（Worker/Supervisor build、archive example build、protoc 一致性、fmt、workspace check、严格 Clippy、workspace test）全部通过；2,263 tests / 58 groups，零失败/ignored，13 crate 架构通过。当前编译输入和三个资格二进制摘要保持一致。先前 lint 与旧 world-array 断言候选日志保留；最终资格在新固定目录完整重跑。

新增模型 guide 的三个保留 Context 被独立展开，实体身份、protobuf 几何、置信度、时间、来源、版本、scene 和全部状态标记与原 World selections 精确相同；完整 packet 与原 Query transport 解码逐字段相同。v5 request 的完整 Memory fragment/clock table、guide、原 packet SHA、Context/State native-pair 引用和原 query digest 单独核验。原完整 Context/State/tool-result 保留，伪造引用与修改保留历史被实际 Worker 联合模型回归拒绝。v1/v2/v3/v4 窗口与旧 debug/typed-v2 Context 继续按原规则重放。

真实 DeepSeek 最终任务位于 `tmp/deepseek-context-window-live-1792043930729303000/`。模型自行选择 4→5→6 的目标/目标/home 顺序；实际工具序列为 State→Invoke→Memory(task-progress-v1)→Context→State→Invoke→State→Invoke。完整 Context 在 request 4 仍原样提供；只有原新 State 交付后，request 5 才采用 v5 引用，完整 Memory 与 guide 保持。八次模型调用全部接受，三个仿真动作均验证并完成原目标，progress revision 3、final_return_confirmed=true。原输入 8,000、输出 2,000、累计 100,000 界限及 Task 限制不变；八次原准入累计 reservation=80,000，provider reported tokens=39,408，最高实际 input=7,593。不是扩大预算、预设响应或重启同一失败任务。凭证未进入录制或 Worker。

最终任务从独立原 Task/model 根、闭合记录、Memory/Context Query archives 与物理来源进行 model 与完整 planning/physical 联合重放，全部 exit 0；task_goal_verified=true、physical_children=3，原文件 SHA 前后一致。独立标量复核对同一完整来源的等价表示测得 11,080→9,747 bytes；这不是 provider tokenizer 的估算替代，实际验收依据原响应中的 token 用量。

旧真实 H 的 model/physical/planning 三入口继续通过；原两次 9,791/8,485 输入容量失败记录继续有效。标量共享候选的第三次失败记录保留 7,750 的已接受 State 和 8,118 的被拒 Invoke；原模型闭合重放和全 action/physical 重放均 exit 0、原目标 false。严格 planning 验证按既有契约要求每个 State 被动作消费，因此该未消费 State 的历史按预期 exit 2；没有修改或弱化验证器来把它算作完成，原 command 10 的 State 交付及其后没有 invocation 另行核对。

本检查点实际发生 14 次模型 API 调用（六次候选失败、八次最终成功）及两次 models catalog GET；只读复核无新增 API/动作。三个失败任务的原身份、预算、记录及结果未被后续任务覆盖。完整愿景仍未完成；这只证明一个 nominal 仿真任务中真实模型的进度读取、上下文、新状态和可信执行闭环，不代表实机、GPT、相机、长期 Knowledge、学习创造或全产品验收。
