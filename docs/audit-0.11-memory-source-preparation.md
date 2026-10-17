# 0.11 第三十六检查点：有界来源准备与查询交付过期

日期：2026-10-13。普通来源线程提前核验历史来源，实际 DeepSeek 首次 Memory 查询直接命中 Task A 经验；最终交付检查发现过期时明确返回原查询的 Expired，保留原结果、原额度及拒绝证据。全仓 2,207 项测试通过。真实恢复 Task B 仍在返回 home 前触发 8,098/8,000 输入拒绝，**完整恢复链和完整愿景均未完成**。

## 普通线程准备，查询仍核对当前文件

承接[第三十五检查点](audit-0.11-source-linked-state-window.md)。上一轮真实 Task B 的首次冷来源回放超过原 100ms 查询期限，需要一次新的收费查询。恢复场景需要更多观察与动作，不能通过延长原期限、退还额度或扩大原 100k reservation 掩盖这一成本。

既有 World 来源服务在原普通线程启动时排入一次 Prepare，最多准备当前仓库的八个不同 Episode 来源。准备占用原八个 outstanding 名额中的一个，与查询和来源读取共用原队列、线程及停机标记；没有新线程池、无界队列或全局缓存。准备只保存独立原来源回放事实，不产生 Memory 查询、snapshot、租约、模型反馈或写者句柄。

实际查询仍先完成原 Agent admission 并消耗原查询额度；原 task/wall 双期限贯穿查询。每次查询重开当前完整 MemoryArchive，重新核对已选 binding/origin/World 完整源文件，并在过滤后复查当前仓库和来源。删除、篡改、墓碑、作用域或当前版本变化不能由准备缓存遮蔽。准备未结束时，实际查询仍可能按原期限过期；过期的排队或活动工作不会提前释放名额，关闭也不等待活动 IO。

四项新增测试使用实际 Sim 来源和归档，核对三份来源逐一删除、恢复及篡改，当前墓碑不复活，八名额共享和第九次拒绝，原查询期限及已消耗额度不变，以及关闭不等待准备、原线程结束后不交付 snapshot。这些是 provider=none 的受控证据，不冒充真实模型完成。

## 保存证据后过期，返回明确拒绝

首次全仓检查及随后定向复现发现：查询可能在原期限内完成，但保存、同步和冷重开完整查询证据后越过最终交付检查期限。旧实现安全关闭 Worker，没有交付过期历史；真实 supervisor 桥接因没有完整响应而失败。诊断目录保留原失败记录，修复后同一实际桥接测试连续十次通过。

现在保留 `memory-query-N.pb` 的原准备结果；如果最终交付检查已过原期限，则另存 `memory-expired-N.pb`，向模型返回原 request/cause、原 subset/shared ordinals 和实际原 wall wait 的 Expired。没有新 admission、额度退款或新的期限。只有实际交付的 Response 才能成为后续 Context 的原 Memory 引用，未交付的准备结果不能获得该用途。

独立回放先读取原结果。存在交付过期记录时，必须是原 Response 对应的 Expired，且完整 request、原额度、同域非倒退时间和原 wait 上限均符合；替换原因、额度、cause、早于原完成时间、未达到原期限、损坏文件或构造成功均拒绝。不存在附加记录时继续保留旧记录规则。协议 schema、归档版本、依赖边和原模型窗口 v1/v2 均未改变。

受控交付测试冷重开准备结果和实际拒绝，确认额度仍为一、没有运动或 Context 使用权。回放测试包含真实文件冷重开、损坏和来源替换拒绝。检查范围是原查询完成后、证据保存跨过交付检查期限的情形；不声称文件系统或 stdout 具有硬实时保证。

## 固定源码与回归

最终资格目录 `tmp/memory-preparation-delivery-qualification-2026-10-13/`。固定完整输入 1,157 个，编译/架构输入 749 个；相对第三十五检查点十个既有编译文件变化，没有新增或移除编译输入、crate、依赖边或 schema。Agent 只增加原 wall start 的只读访问器及行为检查，仍不拥有 IO、认证、模型后端或设备。

Worker/supervisor 构建、Episode example 构建、协议生成一致性、fmt、all-targets check、严格 all-targets Clippy、all-targets test 七阶段全部 exit=0。macOS 配置原限定 ONNX runtime，2,207 项测试 / 56 组通过，0 失败、0 忽略，13 crate 架构检查通过。固定完整输入、当前编译输入集合和 SHA、七阶段日志及既有/新增行为标记经独立核对。

首轮资格的真实桥接失败保存在 `tmp/memory-preparation-qualification-2026-10-13/`；随后一次完整静态检查发现新增测试断言使原测试超过 100 行，记录保存在 `tmp/memory-preparation-final-qualification-2026-10-13/`。断言移入既有测试 helper 后重新冻结源码、重跑全部七阶段，没有删断言或新增 lint 豁免。

当前构建重放第三十五检查点完整真实 A/B、第三十二至三十四检查点六条完整原模型记录、早期 nominal/recovery、原历史部分执行反馈和 v1 原拒绝尾，均保持其原事实与预算；原来源 SHA 不变。回放 new_api_calls=0/new_execution=unavailable。最终文档更新后再次核对当前编译输入集合和 SHA。

## 本轮真实 DeepSeek：来源准备有效，恢复仍被容量拒绝

真实源目录 `tmp/deepseek-memory-preparation-recovery-live-2026-10-13-1791872749034556000/`。使用原任务指令、DeepSeek `deepseek-flash`、8k 输入/2k 输出/100k reservation，以及原 24 attempts、48 tools 和任务期限。Task A 在新私有仓库导出经验，Task B 使用同一显式机器人作用域及不同 task/session；Task B 启用原 `recoverable-scene-change`。

| 原实际记录 | Task A | Task B |
|---|---:|---:|
| admissions / accepted decisions | 6 / 6 | 10 / 9 |
| 原 reservation | 60,000 | 100,000 |
| 所有响应 reported tokens | 13,739 | 60,854 |
| accepted reported tokens | 13,739 | 52,598 |
| 最大 reported input | 3,020 | 8,098（拒绝） |
| 已执行 physical children / verified success | 3 / 3 | 3 / 2 |
| 原任务结果 | Completed | Stopped，目标未完成 |

Task B 的第一次 literal `read_memory` 即 Available，选中一条来源 task 与实际 Task A 完全一致的 Experience，没有第二次冷查询。随后读取完整 Context；第一次目标4动作受到实际场景变化影响，反馈 verified=false；模型重新 read_state，采用新 scene/state/context，完成目标4和目标5。最后一次 home 提案 reported input=8,098，在发布动作前被原 8k 检查拒绝，没有对应 action-binding 或 tool-result，也没有执行 home。

十个 admissions 的原 reservation 已达 100k，未退还或重置。9 个已接受响应 reported=52,598；包含拒绝响应的所有 reported=60,854。模型报告 usage 与供应商账单是不同证据，不声称账单验证。

原 A 的完整模型/物理/新状态联合回放通过。原 B 的闭合模型历史和实际物理反馈回放通过，核对 Stopped、goal=false、三个原 physical children；严格完整 planning 回放仍拒绝最后未消费的新 State，不能通过删除尾部观察使失败记录变绿。因此本轮不能宣称完整 Memory/Context/恢复/目标完成联合验收。

## 后续要求

接下来处理恢复任务的有限输入容量，保留完整原来源、最新状态、动作与失败反馈及版本兼容，继续遵守原 8k/100k 上限。仍需真实纠错、完整三类 Memory 生命周期与长期容量、自主学习和技能创作、OpenAI/GPT 实际 API、真实机器人/相机/标定和实机停止故障验收。完整目标保持 active；本检查点不缩小愿景或宣称完成。
