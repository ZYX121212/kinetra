# 0.11：带原始来源的状态窗口设计与离线原型

日期：2026-10-08。对应愿景 28.4 的“不得将全部历史持续堆入提示词”。这是下一轮实现的具体设计与原记录实验，**尚未接入运行时，不是第三十五个 Rust 资格检查点，也不证明跨任务目标已完成**。

## 原因与实际测量

[第三十四检查点](audit-0.11-context-compact-projection.md) 已无损缩短完整 Context。但真实 Task B 第二次动作提案 reported input=8,118，超过原 8,000 上限。该请求仍携带已被第一次动作消费、随后出现更新状态的旧 ReadState 原生调用/结果对。无限追加状态不符合愿景，继续压缩单个 Context 不能替代有界上下文窗口。

离线原型从原始 request/response/decision/tool-result/tool-result-decision 重建 Task A 六个、Task B 七个原始请求，逐项核对完整原生消息。只在旧状态已关联一个已交付动作、且已有同一任务、同一时钟域/坐标系的更新已交付状态时，才把旧状态对改为显式历史来源引用；最新状态及全部 Memory、Context、动作与回执保持原生消息原样。

| 原记录 | 原完整规范化请求 bytes | 窗口候选 bytes | 被引用替换的旧状态轮次 |
|---|---:|---:|---|
| Task A attempt 3 | 10,329 | 8,863 | 0 |
| Task A attempt 5 | 14,285 | 11,082 | 0、2 |
| Task B attempt 6 | 23,050 | 21,579 | 3 |

Task B 原请求下降约 6.4%。这些数字包含新的历史引用、原根消息、原工具定义及所有保留的原生消息，不是仅比较反馈文本。原候选估算算法在原 Task B attempt 6 得到 5,763，而供应商实际报告 8,118：再次说明本地估算不是准确 tokenizer 或上界。候选估算 5,395 **不能证明**候选的实际输入小于 8k；必须在新实现、新独立任务与原预算规则下重新调用模型验证。

## 保留与替换契约

1. 任务根上下文和系统消息保持原样；原任务/session/clock、总期限、工具许可集、输入/输出和累计 reservation 上限不改变。
2. 最新已交付 ReadState 的完整原生 assistant/tool 对始终保留。旧状态只有在一个动作的原 action-binding 参数准确匹配该状态的 context、state、scene、skill/revision，且原动作反馈已提交，并出现更新状态后，才可选择为历史引用。仅模型宣称消费、仅 ACK、尚未交付反馈或尚无新状态都不足以替换。
3. 完整 Memory 和 Context 反馈，以及全部动作提案和执行回执继续保留原生调用/结果对。不能只留最后四轮，也不能让模型总结改写实际成功或失败。
4. 历史引用记录原状态轮次、消费动作轮次、context/state/scene、原 clock/frame、原观察时间与失效时间，以及原生消息对摘要和完整原状态/动作绑定/回执文件的 SHA-256 引用。引用可独立打开原始完整记录，不重写、续期或翻译原时钟。
5. 引用明确 `historical_record=true/current_observation=false/execution_authority=false/fresh_state_required=true`。旧状态即使此前可用，也不能成为下一动作的新观察或权限。
6. 被替换对若含额外文本、reasoning 或 provider opaque 内容，原型保留整对原生消息，不删除、不解码或伪造其语义。正式实现需继续验证供应商原生 opaque 续接规则；没有充分证明时保留或明确拒绝。
7. 完整原始记录继续写入有界 journal。模型提示窗口与审计源记录是两种表示；缩短提示不删除来源。窗口来源缺失、改变、跨任务、未知版本或原始消息不一致必须拒绝，而不是静默回退到无来源摘要。

原型中的 JSON 参数匹配是表示选择实验，**不认证实际状态消费、Worker 来源或执行权限**。正式生产/冷回放仍必须组合既有独立 Task、Worker、Memory、Context、fresh State 和动作来源验证；不能用此原型取代它们。

## 既有模块内的实施方案

不新增 crate、依赖边、控制线程等待或协议 schema。正式实现属于既有 `kinetra-openai` 非控制模型表示/记录模块，supervisor 只在原桥接与 journal 提交边界组合它。

- 原 `BrainConversation` 保留有限原始观察与原生消息事实；单独生成模型窗口。所有工作在原非控制模型线程上。若完整来源或窗口超过有限容量，明确拒绝，不创建无界集合。
- 新任务的 root 声明明确、版本化的窗口 profile。每个 request 同时记录原窗口选择/完整来源引用、真实送出的完整 normalized request 和原累计 admission counters。窗口必须在对应原反馈完整提交之后构造，文件门失败继续毒化会话。
- 根没有窗口 profile 的旧记录继续使用原完整消息连续性规则。禁止把旧原根重开为新窗口、把旧拒绝重新定价或为同一任务重开累计预算。
- `BrainContinuationHistory` 及完整 closed-history/失败尾校验从独立原 response/result 重新计算窗口，比较整个原 request；同时验证未选择部分仍存在于完整原 journal。未知 profile、缺选择记录、混用旧规则、错误 source/hash、伪造消费和 opaque 丢失均拒绝。
- 输入估算依真实窗口请求计算，原 reported input 8k/output 2k、每次 reservation 10k、累计 100k、24 attempts、48 tools 及原总期限不放宽。拒绝响应与全部实际 usage 仍保留。
- 单独实现明确的失败尾历史验证：最终未消费状态记录为历史未消费，不能伪造动作消费。现有要求全规划状态均消费的接口仍保留其原契约。

这不是新增架构边界；仍需完整 Rust 行为测试和源码冻结后的全仓 fmt/check/严格 Clippy/test、协议一致性、13 crate metadata 以及旧原记录回放。离线原型不会被导入正式运行时。

## 本次实际验证及限制

实验目录：`tmp/context-state-window-experiment-2026-10-08/`。`window_experiment.py` 生成 13 个明确 `runtime_request=false/admitted=false` 的候选与完整来源 SHA 清单；`verify_experiment.py` 运行 24 项边界检查。

检查包含：完整原消息改变/遗漏/多出拒绝；跨 scope、未提交反馈、拒绝提案、错误反馈身份、动作参数、绑定 scope/call 与原 invocation 替换拒绝；在一致修改原生消息对的受控副本中，跨 clock kind/id、frame 与非更新观察仍被专门语义检查拒绝；最新未消费状态保持精确，已消费但没有更新状态仍保留；Memory/Context/动作回执原样；含 opaque 的原生对完整保留；来源摘要改变拒绝。受控副本不写回任何原始记录。

本轮构建的公开 `--brain-model-replay` 对两条独立原 Task/model-root/model-close 闭合历史均 exit=0；原 Task A/B 来源文件前后 SHA 清单相等。Task B 原失败尾仍是 Rejected，70k 原 reservation 和未完成结果保留。此公开命令证明原闭合模型历史，**不证明候选窗口协议被现有运行时接受、完整 Worker/Memory/Context 联合来源已通过或新的物理成功**。

实际新增 API 调用=0，动作=0。747 个编译/架构输入与第三十四检查点资格清单完全一致，包括文件集合；本轮没有 Rust 改动，因此未把此前 2,197 项测试表述为本轮新增测试。文档完成后再次验证集合。下一步按上述 profile 与门控实施正式窗口，再做真实跨任务完整目标及失败尾、新观察纠错与学习效果验证。完整愿景继续 active。


2026-10-09：后续正式运行时实施与真实完整目标见[第三十五检查点](audit-0.11-source-linked-state-window.md)。本文件原离线测量与限制保留为实施前证据，不将候选估算冒充实际 token。
