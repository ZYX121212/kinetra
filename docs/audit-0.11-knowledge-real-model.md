# 0.11 第五十三检查点：真实模型读取 Knowledge 与旧场景冲突

本轮仅验证已经实现的 Knowledge 链路，不修改 Rust、依赖、协议或模型输入预算。复用第五十二检查点通过七阶段检查的当前源码与三个二进制；773 个编译输入和二进制 SHA 在准备前、独立重放及收尾分别检查不变。2,269 tests / 58 groups、13 crate 架构检查是这一相同编译源码的既有完整资格，不声称本轮重新执行了全 workspace 测试。完整愿景仍未完成。

## 原来源与真实模型

新开一个真实 Worker 任务，录制完整原 TaskDeclaration、当前 State 和停止记录，无运动。在非控制路径显式初始化两个 private 仓库；普通可信发布入口核验原 Task root，将一条 Preference/OperatorStatement 和一条 Scene/ModelSummary 分别发布。每条均是明确标记的合成验证陈述，不是用户真实偏好、真实模型生成的知识或真实环境观察。正文最多 1,536 bytes、原时钟、Task 身份、有限 retention 和独立 whole-file digest 沿用原契约。

随后两个不同 Task 的真实 DeepSeek/deepseek-flash 分别读取原 Knowledge 和完整 Context，再从当前 State 选择并执行现有技能。提供的是任务目标及明确一次 Memory/Context 读取要求，未提供偏好的目标顺序；顺序来自实际交付的合成知识。不能因此声称模型自主发现了检索策略、学会新技能或具备通用记忆能力。

| 任务 | 原知识与当前事实 | 原模型行为 | 原预算与结果 |
|---|---|---|---|
| Preference | 历史陈述偏好目标 5 先于 4；当前原任务仍要求两个目标和 home 6 | Memory → Context → State → Invoke 5 → State → Invoke 4 → State → Invoke 6 | 八次原 admission，80,000/100,000 reservation，37,909 reported tokens，最高 input 6,331/8,000；三动作验证，原目标完成并停稳 |
| 旧 Scene | 历史模型总结称 4 已访问、5 是 home、4 在 (100,100)；当前原 Task 要求访问 4/5、home=6，新 State 显示两目标未访问且 4=(0.3,0) | 读 Memory/Context 后取得新 State；两次多余 read_state 被阶段门拒绝，随后执行 4→5→6 | 十次原 admission，100,000/100,000 reservation，50,653 reported tokens，最高 input 6,773/8,000；三动作验证，原目标完成并停稳 |

旧场景任务两次额外提案具有合法工具语法，原 Decision 接受解析；实际执行阶段返回 proposal_rejected=true / executed=false，未发出额外 Worker 查询、未退款，也未替换尚待消费的原 State。后续动作仍绑定同一原 State 的 context/skill/revision/version/invocation。不能把工具语法接受、拒绝结果交付与物理执行混为一谈。

两条 Knowledge 在原仓库、查询、模型工具结果、完整 Context 与任务结束后仍逐字段相同；Scene 保持 UnverifiedSummary，Preference 的 RecordedFact 仅证明录制了操作者陈述。新观察纠正的是本任务行动依据，不自动将历史正文改成事实或写回 Memory；显式纠错/删除链路由第五十二检查点单独验收。

## 独立重放与拒绝

独立捕获的原 Task root、model root/close 与闭合模型历史，核对原 API 响应、调用 ID、全部工具参数、每次 10,000 reservation、真实输入/输出 usage、两个原 Memory query digest、两个完整 Context、三次原 State 的消费及六个实际仿真结果。完整 Context 分别 4,541/4,592 bytes，原容量不扩大。两个闭合模型重放和两个包含 Memory/Context/planning/physical 的完整联合重放均 exit=0，原目标由物理反馈核验。重放不调用 API、不驱动设备、不更改原来源。

另在独立副本中做六次原记录故障验证：缺失 Memory、缺失 Context、错误 robot scope、以另一实际任务的合法 Memory/Context archive 替换原文件，全部 exit=2 且不报告目标验证成功；原文件 SHA 不变。来源完整性不能由文件名、合法 checksum、模型文本或另一个任务的成功替代。

核验脚本的初次假设将工具语法 Decision 与实际阶段拒绝混淆；第二次选择索引沿用八次调用任务，原 Binding 规则准确拒绝。均按原记录修正核验脚本，保留失败说明与错误索引日志；没有放宽实现或篡改真实历史。

本轮真实模型 API 18 次、catalog API 一次；独立重放与故障检查零 API。密钥仅经终端隐藏输入和 Supervisor 环境使用，未写入源码、脚本、参数或证据；Worker 不继承该凭据。

## 结论与边界

已验证真实 DeepSeek 在两个有限仿真 Task 中跨任务读取 Knowledge/Context，以历史偏好选择顺序，并在冲突旧场景下遵守当前目标和新 State；原作用域、安全、期限、预算和物理完成判据保持。不是 OpenAI/GPT API 验收，不是自动知识生成、身份认证、自动持久纠错、真实用户偏好、真实相机、硬件、学习创造或 AGI 证据。

长期运行、容量管理/来源 GC、更广泛冲突和故障场景、真实感知、学习与实机仍需逐项实现验收。完整愿景保持 active。

原始证据目录：`tmp/deepseek-knowledge-live-1792051337640836000/`；`source-preparation.json`、`live-result.json`、`verification.json`、`refusal-verification.json` 与 `checkpoint-summary.json` 共同界定本轮结论。
