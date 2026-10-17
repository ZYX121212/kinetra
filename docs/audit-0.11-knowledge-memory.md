# 0.11 第五十二检查点：有来源的 Knowledge 声明与纠错

完整愿景未完成。本轮实施已认可 0.11 中的长期知识路径：用户/机器人范围内的历史偏好与场景声明，可供独立任务检索；不把模型总结、操作者陈述或通常位置当作当前物理事实。

## 领域与来源

纯 core 的 KnowledgeStatement 保留原 TaskIdentity、MemoryScope、原录制时间、Preference/Scene 类别、OperatorStatement/ModelSummary 归属、可选 body/skill 条件和原文。Task 必须在该原时间有效；正文最多 1,536 UTF-8 bytes，控制字符仅允许换行。归属是录制声明，不是生产身份认证。

独立离线 KnowledgeSourceArchive v1 使用 KNOWSRC1、完整长度和 SHA-256 校验；全文件 digest 另作独立来源引用。最多八个完整修订、64 KiB，保留每条声明和完整原 TaskDeclaration，追加只接受相同用户/机器人/主题且不同的原声明。超过容量明确拒绝，不截断历史。原文、原时钟、创建与有限 realtime 保留窗口不被纠错或重开改写。每个完整前缀有独立 digest；初次和当前完整来源分别登记与核验。

Runtime 确定性投影为 MemoryKind::Knowledge，ModelSummary 永远是 UnverifiedSummary；OperatorStatement 的 RecordedFact 仅表示录制了这条陈述。正文显式说明不是独立观察、物理结果、当前任务指令或执行权限。来源检查严格匹配正文、证据、条件、三个派生标签、身份、修订、创建、retention 和原来源集合，不能伪造 VerifiedSuccess。纠错要求完整旧前缀和来源逐项相等，再通过已有 expected_revision CAS；不能只换一个摘要或自述修订号。公开 Agent byte reader 不拥有 IO、socket、认证或设备。

## 可信发布、查询与删除

现有 Worker 的普通操作者入口：

```text
--memory-publish-knowledge ABS_REPOSITORY ROBOT_HEX EXPECTED_REVISION ABS_CURRENT_SOURCE ABS_FIRST_SOURCE ABS_CURRENT_TASK_ROOT
```

EXPECTED_REVISION=0 仅用于初次插入；纠错指定原非零修订。调用者提供 private canonical 文件，独立当前 Task root 必须与来源的完整当前声明相同。入口只 open 已有仓库，不因缺失而创建空替代；核对独立初次来源、旧当前来源和完整修订延续，单写者与 atomic archive publication 复用现有 platform 契约。模型工具不增加写入/纠错能力。原记录或来源缺失、旧 revision、异范围、错误 root、重复声明和活跃写者均拒绝。

知识来源沿用非物理 Task-source 引用种类，通过独立 archive magic 分流；该种类原本就容纳偏好/显式纠正。查询使用原普通 source worker、原 100 ms 期限和八 credits，仍重查初次和当前文件。缺失、损坏、不安全权限、过期、条件不符和范围不符都显式排除；不缓存当前可用性。Knowledge 明确跨 task，但不跨用户/机器人，不复活旧任务权限或预算。

既有 --memory-remove 对当前 Knowledge 正文发布墓碑；纠错立即使已交付旧 revision 的 Context 引用撤回，删除后查询不返回旧条目，重开或重新插入同 ID 不复活。删除不抹除已交付查询或仍按审计保留的原来源；长期来源 GC/保留管理仍待后续完成。

没有新 crate、第三方依赖、Kinetra 依赖边或 live Agent schema。新增的只是已认可模块内普通文件及独立 source archive。完整模型记录、真实模型使用 Knowledge、生产身份认证、场景知识的自动适用性/冲突判断、长期容量与 GC、学习创造及实机仍未验收。


## 固定源码验收

最终固定源码七阶段全部通过：Worker/Supervisor 与 archive example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings、workspace 全目标测试。2,269 tests / 58 groups，零失败、零 ignored；13 crate 架构元数据检查通过。773 个编译输入、1,198 个冻结全源码输入，相对第五十一检查点修改 21 个既有编译文件、增加七个既有模块内普通文件。编译输入与三个实际核验二进制的 SHA 均复查不变。

14 个独立重放/核验脚本全部通过。新增 Knowledge 核验独立重开 128 个原文件，验证两个原完整 TaskDeclaration、每个 canonical 修订前缀、初次/当前来源 digest、原 creation/retention、仓库 generation 2→3→4、六次原查询与两次 Context。缺失和 0644 权限来源分别排除；恢复 private 来源后准确交付当前修订。原 Context 的旧 revision 被撤回，墓碑 revision 3 阻止实际独立 CLI 重新插入，同一批原文件 SHA 不变。测试陈述是合成 fixture，不是用户真实偏好、真实模型总结或独立场景观察。无运动、无新 API 调用。

第五十一检查点的真实 DeepSeek 单一名义仿真任务，用本轮构建只读重放再次通过，原八次调用、三动作、预算与查询历史不变；这不构成真实模型读取 Knowledge 的证据。旧真实容量失败与严格未消费 State 拒绝也完整保留。

验收目录：`tmp/knowledge-memory-qualification-2026-10-15/`；以 `qualification.json`、`independent-verification.json`、`knowledge-verification.json` 和最终 `checkpoint-summary.json` 为准。完整愿景仍 active，下一步继续 Knowledge 的真实模型读后决策及有界生命周期验收。
