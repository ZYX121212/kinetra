# 第六十八检查点：学习 Worker 的实际来源上下文

完整愿景继续 active。第六十七检查点完成领域/档案基础，本轮把实际学习 Worker 的原始来源、实际 formal-device 观测和原累计额度接入只读 Context 查询。实现仍位于既有 learning session/archive 模块，增加普通文件，无新 crate、vendor 或 Kinetra 依赖边；控制策略、驱动参数、安全判定和原额度不变。

## 原来源发布与冷核验

原任务、实际保留的文本参考、已接受候选、最近完成的 Memory 查询分别在发布前计算完整原字节 SHA/extent，发布后保留原因果标识、任务和记录时间。原任务摘要也在写入前固定，不再把写后重读的任意内容当作 producer 原始摘要。试验/正式结果另存版本化的复合来源清单，关联同版本候选、原参考、结果、hold trace 和所有物理 Episode 的完整摘要/大小/身份。失败和取消使用不同来源角色，不能晋升为 passed。原结果和 Episode 文件仍按原格式保存。

每次 Context 在独立普通 IO 线程冷读完整来源，核对 owner 固定的 SHA/extent、原目录身份、私有普通文件和独立链接条件，核对打开前/后文件身份；物理子档案另行闭合解码、核对原 runtime/generation/execution/episode，并执行原 causal replay。成功写盘时还比对重新打开的 Episode 全部事件与原运行事件，不以相同条数代替相同内容。复合清单包含原结果及完整子来源引用；模型相关文本/参数/结果作为有界数据材料保存，轨迹/hold trace 通过完整引用保留，不复制进通用状态快照。

这些是原 owner pin 的内容关联与原回放，不认证 producer、不证明硬件物理真实性、不恢复 owner 或执行许可。MemoryReply 指向原 prepared query receipt；重新读取该文件不等于重新核验当前 Memory 仓库或其外部历史来源。即使仓库后来丢失，原历史回执仍可保留，`memory_current_repository_verified=false` 必须保持。

## 有界查询、实际观察与停止

既有 LearningSimCommand 增加显式局部 frame v3 的 `Context`，没有 caller path/task/authority 参数；v1 Body/动作/Stop 与 v2 Memory 保持原版本语义，不相互重解释。它使用同一 DanceTaskDeclaration/TaskWorkBudget 的 StateQuery 原额度，最大 48 次，无独立免费查询额度或失败退款。Memory 计数与 Context 计数同时保留，未配置、已配置未查、prepared receipt 明确区分，Disabled/Expired 不变健康空快照。

单槽请求/结果通道仅有一个实际来源 IO job。原任务余量与原 100ms host/simulation deadline 共同约束准备；超时后原 IO credit 保留到实际 job 完成，期间新的已收费查询明确 Capacity。Stop 先返回实际 stationary 确认，不 join 来源扫描；parent EOF 时未完成的 Context 也记录取消，不虚构已交付回复；取消证据写入失败仍返回错误，不把已确认停止冒充完整干净收尾。查询只允许 idle stationary 阶段；活动动作仍走原可信链，模型或来源线程没有设备句柄。

IO 完成后从原 formal device 重新观察，保留实际 observed time/version/source/TTL、原 task clock、阶段、当前候选、原累计费用和原来源关系，再构造 LearningContextPacket。档案重开仍 Historical，不从 source、时间戳或 checksum 续期执行权。Prepared 仅表示准备完成，wire 的 `result_delivered=false`、`current_freshness_verified=false` 不变；真实交付及下一模型请求是否消费仍需另一层原记录证明。失败为 Expired/Capacity/SourceUnavailable/Cancelled，不构造健康空来源。

上限为 16 个领域来源、每复合来源合计 16MiB、10 个子引用、96KiB 模型相关材料、64KiB ContextArchive、256KiB 完整局部回复；读取和来源线程均不属于控制路径。只读结果与档案在 stdout 输出前独占保存；文件/输出/额度失败不算完整交付，文件 sync 不宣称跨系统原子发布或硬实时。

## 验收与保留边界

新增行为验证包括显式 v3/闭合 schema、真实 parked source thread 的超时/credit/停止顺序、原额度跨不同查询类型共用、字节/权限/硬链接/目录替换拒绝，以及实际 Worker 两个候选：第一候选隔离 trial 失败，第二候选隔离 trial 通过；上下文保留两个原版本、四份物理子 Episode 与七次原查询，改变子文件拒绝、恢复原字节后重新核验。另验证未配置和已配置未查询、Disabled 原回执、仓库丢失后原历史回执不伪装当前、矛盾阶段拒绝，以及 admitted/wire 碰撞不覆盖或交付未记录回复。候选和参考均为受控 fixture，不是新模型/新搜索或自主学习验收。

完整固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16/`。本轮尚未在 Runifold learning root 注册新 Context 工具/投影，也没有证明真实模型消费这些新来源。正式完成后进程退出，复合正式结果仍保存，不据此宣称有新的 terminal live-query 入口。跨任务学习经验的 aggregate 来源、模型消费绑定与真实任务验证继续实施；不把 Worker 组件通过当作完整愿景完成。


## 首轮完整检查中的既有测试失败

`tmp/learning-context-worker-qualification-2026-10-16/` 前六阶段通过，测试阶段在既有 typed-v2 导航上下文用例失败：原两次 Memory 请求分别收到真实 Expired（wall 113.014375ms / 133.904333ms），测试仍要求 Historical 条目。完整失败日志、原模型/Worker 87 份文件及 SHA 清单保留于该目录 `original-failure/`。新学习 Context 尚未进入该测试路径；没有放宽原 100ms 期限或伪造可用结果。

测试修正为按最后原 Memory 回执确定实时 Context 是否应有历史，同时仍验证完整 Worker/model/query/fresh-action 关联和拒绝行为。另从第六十七检查点保留的实际成功资料提取原 command-25 的 Context stdout 回复、独立 origin 和原 typed-v2 完整投影，固定重放必须包含 Historical 且全部投影字节相同，错误独立 robot scope 必须拒绝。另保存本次实际双 Expired 的独立 origin 与 Context 原回复，固定重放必须在 v2/v3 下保留空条目和不可用信息。实时 v1/v2/v3 的 Context/Worker/model/fresh-action 关联均按最后原回执核对；不以实时不可用为由删去正向来源验证。这些是原实际 Worker 数据的重放，不是本轮新实时成功或新模型调用。修正后的完整固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r2/`。


第二轮完整记录 `tmp/learning-context-worker-qualification-2026-10-16-r2/` 保留：前六阶段通过，protocol 新增负向测试发现 internally-tagged unit variant 会忽略多余字段，即使 enum 标注 deny_unknown_fields。原 v3 Context 带 `task` 字段因此被错误接受；测试正确失败。修正解码器在版本判断前做有界 JSON 语义 roundtrip，拒绝被 typed DTO 忽略的字段；同时验证既有 v1 无参数命令的额外 task/permit/url 字段被拒绝，合法旧帧保留原版本和语义。该修正不是放宽测试。第三轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r3/`。


第三轮 `tmp/learning-context-worker-qualification-2026-10-16-r3/` 前六阶段通过，brain_session 阶段六项失败：五项原 Memory 读取真实 Expired（100ms 原限制后的拒绝），仍被原测试强制视为 Response；一项 progress publication 原 Worker Scope 退出，随后单独复查原场景通过，根因尚未确认，不宣称已修复。第三轮完整日志保留；旧 unwind cleanup 已删除当次临时 Worker/warehouse 文件，不能补造冷回放证据。现在测试在 panic 时先重收进程，再保留原 Worker 与共享仓库供后续核对。

需要实际成功读取才能检验删除、纠错、坐标隔离的测试，改为与既有 progress fixture 一致的最多四次独立付费请求；只允许原 Expired 重读，逐次核对同一原声明、原 query/cause 与两项累计 charge 均严格增加一。非 Expired 不重试，四次仍不可用就失败，不跳过主要断言。后续 Context 原收费与冷重开文件按实际原回执/输入标识核对，不伪报固定两次；每次原拒绝保留，原额度/100ms 截止不变，测试并未给生产添加自动重试。第四轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r4/`。
