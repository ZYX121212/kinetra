# 第六十四检查点：学习记忆原响应持久化与真实运行验收

完整愿景仍 active。第六十三检查点已连接学习 Memory 模型路由，但生产 Supervisor 只保留了投影反馈，丢弃完整 Worker 原响应；受控测试单独保存 raw reply，不能冒充生产流程已具有同样来源。本轮先补齐这处实际来源缺口，再进行有原额度限制的真实模型验收。

## 原始响应合同

在现有 LearningArchive 中保存完整 memory-read-N-wire.json，内容与随后 stdout 响应（含唯一换行）使用同一 JSON 表示。它包含原 sealed prepared receipt、Worker phase/完整收费及原 task/scope/clock 信息。在输出前完成 exclusive creation、有限字节编码和 file sync；已存在文件不覆盖，持久化失败不输出无档案反馈。即使 inner completed 已准备好，也不将其解释为已交付。

健康、拒绝、disabled、超时等通过同一现有学习输出分支保存，不新建 crate、依赖、协议、工具、预算、设备权限或控制器。原 Memory/Body 共用 48 queries，原模型 24 calls/250k 不变。每份 wire 至多 16,384 bytes；每任务仍受原 command/query/期限约束，不增加无界队列。保存位于静止普通阶段；停止确认先于取消归档的顺序保持不变。

实际学习 Worker 查询测试检查原文件与收到的 JSON 一致，实际 Worker+normalized-model 联合测试进一步检查原文件与收到的原响应字符串逐字一致。新增碰撞测试：原 sentinel 不变、原 charge=1、inner result 已准备但 stdout EOF/非成功退出，不会把缺少 wire 的结果当交付。此原文件仍只是 prepared source，消费结论必须由原 model ToolResultDecision 与下一已接受请求共同证明。

## 验证范围

保留第五十九检查点真实失败 Episode 的原 bytes、task/time/body/skill 与独立 association。新显式仓库可以发布它作为历史失败；新的独立学习任务须读历史、获取当前参考、提出新候选并按当前身体/原预算通过 trial/formal，不能把旧失败或旧许可用于新动作。

本轮真实模型运行只使用已授权的 DeepSeek、原学习任务上限和本地加速仿真；凭据只经隐藏输入/进程环境，不写源码、argv 或运行日志。API 失败、预算耗尽、缺失反馈或原档案不完整均保留，不改写成成功。是否真实完成以保存原档案与独立重放结果为准，不能由退出码或模型口头说明替代。

最终软件资格与受控来源核验记录于 tmp/learning-memory-wire-qualification-2026-10-16/。真实运行与样本验收结果另行追加。原视觉 Deadline、Memory 容量首次失败及未确认根因继续保留。真实模型收到历史、使用当前身体后完成一个仿真样本，仍不等于广泛学习迁移、视频理解、训练、实机或完整愿景完成。

## 最终软件资格及真实失败记录

固定 Rust 源码通过七阶段资格：格式、workspace check、Clippy、workspace tests、Worker/Supervisor 构建、两个 Agent 示例构建及协议生成一致性；2,323 tests / 60 groups、13 crate 架构检查、26 项独立核验全部通过。805 份编译输入与四个二进制摘要保持一致。最后 Rust 修改后未再修改编译输入；本节追加文档不冒充原固定文档快照。wire 碰撞行为、八份受控原响应与模型消费完整/不完整记录均独立核验。

两次新真实任务分别保留原额度和全部失败来源：

- `tmp/deepseek-learning-memory-live-1792113262076972000` 使用 `deepseek-chat`，第一个请求在适配器提供方边界返回 UnsupportedFeature；没有模型响应、候选或动作。公开只读历史入口重放通过。随后采用此前已有真实资格的 `deepseek-flash`，未放宽工具能力或安全约束。
- `tmp/deepseek-learning-memory-live-1792113374655062000` 使用 `deepseek-flash`，共七次真实响应，报告输入 38,594 / 输出 1,003 tokens。独立原 Episode 的历史失败经真实 Worker 查询得到；原 task/session/clock、停止结果时间与 SHA 保留。完整 wire 与实际收到的原响应逐字相等。公开 Memory 模型重放确认一笔查询，保存反馈出现在下一真实归一化请求且响应被接受。提供方响应档案另行核对，公开入口自身不认证云端或物理结果。

第二次任务没有成功：三个候选分别因 ImpossibleTiming(1)、ImpossibleTiming(1)、InvalidTiming 被拒绝，原候选收费 1/2/3 保留，trial/motion 都为零；第七次响应报告输入 8,215 tokens，超过原单次报告输入上限 8,000，被 Capacity 拒绝，任务 CallerFailed。归一化输入估算为 5,888，不能代替真实提供方报告；总预留 70,000 未耗尽原 250,000 总额度。不能将此误写成总预算耗尽或 64 KiB 上下文溢出。

真实任务消费关联的独立核验在 `real-memory-verification.json`；第一任务的失败重放在 `first-real-model-failure-verification.json`。核验不再调用 API、不再执行动作，原来源摘要前后不变。缺少实际动作档案，所以未调用要求 trial/formal 的物理成功核验器，也未削弱其验收条件。一次检查脚本误用输入预算 JSON 字段名产生的 KeyError 已改正；没有修改任务结果或 Rust 输入来消除它。

## 继续实施的具体缺口

现有 v1 模型反馈重复包含原 MemoryArchive 十六进制和已解码 snapshot，实际反馈 9,308 bytes。后续应在保留原 wire、完整来源及独立重放的前提下提供明确版本的紧凑模型投影；不能直接改写既有 v1 的确定性语义，使历史闭合记录失效。候选时序反馈应说明当前身体的平移/转向下界及上一段 hold 占用，帮助模型自行修正，仍由原编译器与实际仿真决定接受。不得提供完整候选答案、提高原预算、恢复失败任务额度或把新任务算作原任务成功。

本检查点完成原响应持久化与真实模型历史消费验收，尚未完成记忆引导的新动作/学习任务成功验收。完整愿景仍 active。
