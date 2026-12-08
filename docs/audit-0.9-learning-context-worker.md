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

首轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16/`；最终通过的固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-18-r11/`。本轮尚未在 Runifold learning root 注册新 Context 工具/投影，也没有证明真实模型消费这些新来源。正式完成后进程退出，复合正式结果仍保存，不据此宣称有新的 terminal live-query 入口。跨任务学习经验的 aggregate 来源、模型消费绑定与真实任务验证继续实施；不把 Worker 组件通过当作完整愿景完成。


## 首轮完整检查中的既有测试失败

`tmp/learning-context-worker-qualification-2026-10-16/` 前六阶段通过，测试阶段在既有 typed-v2 导航上下文用例失败：原两次 Memory 请求分别收到真实 Expired（wall 113.014375ms / 133.904333ms），测试仍要求 Historical 条目。完整失败日志、原模型/Worker 87 份文件及 SHA 清单保留于该目录 `original-failure/`。新学习 Context 尚未进入该测试路径；没有放宽原 100ms 期限或伪造可用结果。

测试修正为按最后原 Memory 回执确定实时 Context 是否应有历史，同时仍验证完整 Worker/model/query/fresh-action 关联和拒绝行为。另从第六十七检查点保留的实际成功资料提取原 command-25 的 Context stdout 回复、独立 origin 和原 typed-v2 完整投影，固定重放必须包含 Historical 且全部投影字节相同，错误独立 robot scope 必须拒绝。另保存本次实际双 Expired 的独立 origin 与 Context 原回复，固定重放必须在 v2/v3 下保留空条目和不可用信息。实时 v1/v2/v3 的 Context/Worker/model/fresh-action 关联均按最后原回执核对；不以实时不可用为由删去正向来源验证。这些是原实际 Worker 数据的重放，不是本轮新实时成功或新模型调用。修正后的完整固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r2/`。


第二轮完整记录 `tmp/learning-context-worker-qualification-2026-10-16-r2/` 保留：前六阶段通过，protocol 新增负向测试发现 internally-tagged unit variant 会忽略多余字段，即使 enum 标注 deny_unknown_fields。原 v3 Context 带 `task` 字段因此被错误接受；测试正确失败。修正解码器在版本判断前做有界 JSON 语义 roundtrip，拒绝被 typed DTO 忽略的字段；同时验证既有 v1 无参数命令的额外 task/permit/url 字段被拒绝，合法旧帧保留原版本和语义。该修正不是放宽测试。第三轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r3/`。


第三轮 `tmp/learning-context-worker-qualification-2026-10-16-r3/` 前六阶段通过，brain_session 阶段六项失败：五项原 Memory 读取真实 Expired（100ms 原限制后的拒绝），仍被原测试强制视为 Response；一项 progress publication 原 Worker Scope 退出，随后单独复查原场景通过，根因尚未确认，不宣称已修复。第三轮完整日志保留；旧 unwind cleanup 已删除当次临时 Worker/warehouse 文件，不能补造冷回放证据。现在测试在 panic 时先重收进程，再保留原 Worker 与共享仓库供后续核对。

需要实际成功读取才能检验删除、纠错、坐标隔离的测试，改为与既有 progress fixture 一致的最多四次独立付费请求；只允许原 Expired 重读，逐次核对同一原声明、原 query/cause 与两项累计 charge 均严格增加一。非 Expired 不重试，四次仍不可用就失败，不跳过主要断言。后续 Context 原收费与冷重开文件按实际原回执/输入标识核对，不伪报固定两次；每次原拒绝保留，原额度/100ms 截止不变，测试并未给生产添加自动重试。第四轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-16-r4/`。

第四轮前六阶段通过，`brain_session` 87 项通过、1 项失败。失败的 progress publication 原 Worker 和仓库已保留在 `tmp/learning-context-worker-qualification-2026-10-16-r4/progress-failure/`，逐文件 SHA 清单保留原字节：第 10 条 Context 输入有准备档案、没有 Response，进程随后以 Scope 退出。独立闭合解码和重新编码得到相同字节；原记录显示该次查询至关闭超过原 100ms 窗口。冷解码本身不能证明已丢失的原进程内存比较值，但源码明确存在“写盘后过期直接退出”的分支。

修复保留 `context-query-N.pb` 原准备档案；写盘后已过原交付截止时，另外独占发布 `context-expired-N.pb`，交付同一声明、同一请求、同一已收费 ordinal 的明确 Expired。原 100ms/任务余量不延长，不退款。独立重放必须核对两份档案的原请求、费用编号、拒绝类型、完成时间和原耗时；损坏、错号、不同类型或倒退时间不能退回准备档案冒充交付。只读 Context 的过期不会结束原 Worker，后续查询仍按原额度独立收费。确定性回归覆盖生产写盘后的实际选择分支、原档案不覆盖、同 owner 继续查询，以及冷重放拒绝损坏/错号/错误类型。此时完整工作区资格与独立检验仍未完成，不将定向测试通过描述为检查点验收。

第五轮 `tmp/learning-context-worker-qualification-2026-10-18-r5/` 七阶段通过，2,358 tests/60 groups、13 crate 架构检查通过，但独立核验未通过，不能验收。历史真实试验的系统临时目录已消失；保留副本与第六十七检查点已核验的完整原文件 SHA 一致，报告显式记录当前临时原件不可读，不重建目录，也不把历史一致性说成当前原件仍在。随后独立学习 Context 核验发现实际精度错误：原 `TrialFailed` 来源 `x_meters=0.09508203652002513`，JSON 解析后重编码的材料变为 `0.09508203652002511`；来源文件摘要虽正确，交付材料并不无损。原资料与 `source-material-roundtrip-failure.json` 保留，不放宽数字比较。

来源材料改为显式 `encoding=original-json-utf8-v1` 和 `document_json`，保留原文件完整 UTF-8 字节，包括原小数文字、Unicode、转义与换行；仍验证 JSON 结构、原 SHA/extent、来源关系和全部原有容量限制。移除会重新舍入数字的 `document` 对象，原 ContextArchive/物理 Episode 格式不变；新学习材料尚未获得模型消费验收。实际 Worker 每个 Prepared 查询逐字节比对材料与独立来源文件，专门回归覆盖上述难以往返的小数和中文/引号/换行。第六轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-18-r6/`；全量与独立核验完成前继续视为未验收。

第六轮 `tmp/learning-context-worker-qualification-2026-10-18-r6/` 前六阶段通过；Worker 测试 268 项通过、1 项失败，未进入后续会话测试，不验收。原视觉 Correlation 回执故障测试收到 Protocol/UnexpectedEof，而原断言要求 AgentReceiptMismatch；原测试清理删除了当次临时 fixture，缺少原注入 trace 和子进程诊断，不能确认故障是否已到达预定注入点，更不能宣称生产缺陷已修复。原失败日志与固定源码保留。

仅增强既有测试诊断与证据保留：panic 时不删除原 fixture；实际 actuator 与 relay 各自保留诊断；逐例记录实际返回类型；断言必须先看到原成功回执后的真实注入 trace，随后仍要求原来的精确错误分类、原最终 ACK 和物理回放，提前断连不能变成测试通过。第一次 14 场景定向复查全部通过，原 Correlation 正确返回 AgentReceiptMismatch；这不是原失败的根因证明。追加明确注入点断言和读写失败诊断后，第七轮仍需完整资格与独立核验。第七轮固定目录为 `tmp/learning-context-worker-qualification-2026-10-18-r7/`，历史提前断连原因继续显式保留为未确认。

第七轮 `tmp/learning-context-worker-qualification-2026-10-18-r7/` 前六阶段通过，OpenAI 131 项通过、1 项失败，尚未进入视觉故障和后续 Worker 测试。进度联合测试在三次动作反馈完成后，等待子进程退出时耗尽测试 Session 的原 30 秒观察窗口。174 份原模型、Worker、仓库文件已完整复制并固定 SHA 于 `progress-exit-failure/`：最后 Response 在原时钟 27.720028417 秒，LocalWriteCompleted 在 27.730051834 秒，command-close 在 27.750797375 秒；反馈明确 task_completed=true、stationary=true、steps=3。公开来源回放分别核验三个进度版本，最终原物理记录确认 home；初始 Task 根文件被不同的 progress 读入口拒绝，不把不同来源格式冒充有效进度。

模型根在第一个动作前已声明约 60 秒原生命周期，实际 Worker 原任务仍为 180 秒；30 秒是测试 Session 的整体读取窗口。仅对已经交付三次完整成功/停稳反馈的清理，使用首个动作前捕获的原模型 deadline 等待子进程退出；所有动作输入/读取仍受原 30 秒门控。没有增加模型期限、Worker 期限、查询期限、额度或重试。超出原模型期限时明确终止并有界重收该测试子进程，然后保留失败，不能把超时变成功。三目标联合定向测试和完整来源/动作回放通过；第八轮资格仍需重跑，路径为 `tmp/learning-context-worker-qualification-2026-10-18-r8/`。第六轮视觉提前断连的原根因仍未确认，不因本次测试修正而关闭。

第八轮 `tmp/learning-context-worker-qualification-2026-10-18-r8/` 模型 132 项、Worker 269 项（含严格实际注入点与 14 项视觉故障）全部通过；会话 86 项通过、2 项失败，不验收。五份原目录的 163 份文件已按 SHA 原样保存到 `original-failures/`。来源删除测试实际收到原 110.481375ms Expired，原断言却要求 Response；进度测试四次 Context 都在原 58.48–72.70ms 内准备数据，持久化/冷重开后的原交付时间为 131.18–140.53ms，因此四次明确 Expired，不能伪装成已交付 Context。查询档案与实际拒绝档案逐一保留，原收费 ordinal 7–10 无退款。只读成本探测输出与原件分开保存，不把探测写入作为原执行资料。

测试编排在真实 Expired 后、下一次独立付费 admission 前最多等待一秒，仍最多四次；原任务时钟持续，原查询截止、原总额度不改变。需要实际读取来源才能判断删除、损坏、纠错、到期和清理的 Worker 情景统一复用该有界入口；预热、容量/取消/控制中查询的专门拒绝路径保留原请求语义。每次重试核对完整原声明、原因果标识和两项累计费用严格增加，非 Expired 不重试；需要成功的来源/回放/字段断言保留。冷重开路径与费用断言改按实际回执核对，不虚报固定第几次；Context 重试也逐次核对原请求/收费与原耗时。超过原额度或四次仍不可用仍失败，不通过重启原任务消除费用。

Knowledge、Expiration、Collection 的独立核验逐份读取所有原准备/实际交付拒绝文件，核对原 scope、原因果标识和完整收费序列；选中的成功资料必须逐字节对应实际交付档案，未选中的重试必须是原 Expired，不能简单跳过或凭文件名猜测固定 ordinal。已完成原任务来源、删除/损坏、进度发布、知识纠错和到期的定向检查；第九轮全量资格与 33 组独立核验仍需完成，目录为 `tmp/learning-context-worker-qualification-2026-10-18-r9/`。模型消费、聚合经验、训练、视频和硬件等完整愿景工作继续 active。

第九轮 `tmp/learning-context-worker-qualification-2026-10-18-r9/` 前六阶段与模型适配通过，Supervisor 34 项通过、2 项失败，尚未进入 Worker 全量测试，不验收。两项旧路由测试仍直接要求 Available；保留的原 Worker/仓库 116 份文件及 SHA 清单位于 `original-failures/`。原回执实际均为 Expired：进度查询交付耗时 173.467625ms，独立历史读取预热和后续查询分别为 113.307500ms、111.967917ms，超过原 100ms；不把预热拒绝当作已读历史。

仅在现有 Supervisor 测试模块扩展同样的有界编排：真实拒绝只有 Expired 才允许等待后新发请求，最多四次，原调用者 deadline 不更新；每次核对原原因果 ID、StateQuery/Memory 两项费用和实际耗时。所有成功内容、Unicode 词、当前 State、完整 Context、三次动作/home 的断言继续要求原值。冷重开改以实际交付档案完整摘要定位，不猜测固定文件名。进度资料额外记录 `test_orchestration_refusals` 与显式 profile，成功路由仍保留十个原步骤；这些拒绝是受控测试编排证据，不冒充模型决策或生产自动重试。独立核验要求每一拒绝对应原完整档案、原 Scope、原费用、实际 Response 与 LocalWriteCompleted，且所有原拒绝必须完整列出，不能只删去失败的请求。

两项 Supervisor 定向复查通过，测试成功时仍按原流程回收/清理，失败目录保持并输出路径便于定位。已保存的新路由在额外原拒绝为零的实际场景通过独立解析，不把零拒绝样本宣称为已验证真实重试消费；原失败样本另行保留。第十轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-18-r10/`，完整验收与学习模型消费仍未完成。


第十轮 `tmp/learning-context-worker-qualification-2026-10-18-r10/` 前六阶段、Supervisor 36 项、Worker 269 项、brain_session 88 项均通过；learning_session 23 项通过、1 项失败，仍不验收。配置 Memory 的旧断言读取已移除的 `document` 对象，实际回复使用 `encoding=original-json-utf8-v1` 与 `document_json`；同次查询在该断言前已经逐来源核对原文件完整字节。失败日志和固定源码保留于原目录，原 Session/Repository 的 unwind 清理已删除临时原件，不能补造原档案。

修正该断言读取明确编码的原 JSON 字符串，再核对完整原回执；保留现有逐字节来源核验和无旧对象断言，不改变生产逻辑、期限或收费。Session 先终止并重收子进程，panic 时保留原证据目录；Repository 同样保留失败原仓库，成功时仍清理。该实际 Worker 配置 Memory 场景定向通过，并保存新原资料；这只证明本次定向运行。第十一轮固定资格目录为 `tmp/learning-context-worker-qualification-2026-10-18-r11/`；七阶段和独立 33 组完成前仍未验收。


## 第十一轮验收结果

固定目录 `tmp/learning-context-worker-qualification-2026-10-18-r11/` 的七阶段全部通过：Worker/Supervisor 构建、公开只读示例构建、protoc 35.1 schema、fmt、workspace all-targets check、Clippy -D warnings，以及 workspace all-targets tests。2,359 项测试、60 组，零失败、零忽略；13 crate 依赖架构通过。822 份编译输入相对第六十七检查点为 31 份变更、9 份新增、零删除，完整固定资料 1,264 份；33 组独立核验全部通过，四份二进制与当前编译输入在验收时再次核对完整 SHA。最终限定范围见 `checkpoint-68-acceptance.json`，独立逐组退出值及日志摘要见 `independent-script-results.json`。

独立检查的准备/脚本问题也保留：缺少历史目录位置文件时恢复前轮同一原引用；Context 核验分别处理准备前直接 Expired 的 `memory-query-N.pb` 和写盘后独立 `memory-expired-N.pb`，后者必须与原准备档案保持完整请求/收费关联；汇总检查按新增诊断后的精确测试身份及随后 ok 核对，并显式固定两份已审查视觉测试诊断文件的摘要，其他视觉生产源码和 ONNX 源码仍须与原历史失败一致。各次失败日志、旧脚本摘要和调整审计保留，不修改 Rust、不重跑模型、不覆盖原执行档案。

据此验收第六十八检查点的实际 Worker 学习 Context 来源组装与历史回放。第六轮视觉提前 EOF 的原根因仍未确认；本轮严格视觉故障测试通过不构成旧根因证明。当前没有新增供应商调用、没有新增模型 Context 消费或正式执行证明，聚合经验、训练、视频、硬件与完整愿景继续未完成。


实际 Worker 来源组装之后，模型适配器的纯校验与完整投影 API 已另外通过 2,363 项测试、60 组和 34 组独立复核；这不是模型工具/消费验收。该阶段测试观察窗和原来源窗口的修正不改写本审计第六十八检查点的历史结果，详见 [投影层审计](audit-0.9-learning-context-model-projection.md)。
