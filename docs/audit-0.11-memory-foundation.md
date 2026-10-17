# 0.11 三类 Memory 契约与有界索引

日期：2026-10-07。项目所有者在本聊天回复“确认修改”，认可[0.11 方案](proposal-0.11-context-memory.md)。本检查点落实 B1–B3 的 Memory 契约和内存索引基础，不表示阶段 B 或整个愿景完成。

## 实现与边界

core 新增 MemoryId、RobotId、MemoryRevision、MemoryScope，以及任务记忆、长期知识和经验记忆。任务类别保留完整原 TaskIdentity；长期知识和经验允许同一用户/逻辑机器人内跨任务查询。所有来源单独保留用户/机器人、原任务、Episode/Execution 身份、摘要、版本和时钟时间。正文最多 2 KiB、标签最多 8 个且每个 64 字节、来源最多 8 个；零身份、空摘要、外来作用域和无 Episode/身体条件的物理成功声明被拒绝。

历史终止证据可以发生在原任务期限之后，但原时间、原任务期限不变；保留这类证据不恢复执行资格。保留窗口使用单独 realtime 锚点，缺时钟、换 epoch、回拨与到期均返回明确状态。保留有效不代表观察新鲜。

runtime 新增每用户/机器人最多 256 条的 MemoryIndex，结果最多 8 条。检索用有界字面关键词及稳定 ID 顺序，显式报告匹配遗漏和任务不符、身体/技能条件不符、过期、时钟不确定、来源缺失/损坏/未检查等排除计数。不同仓库作用域在扫描及来源回调前拒绝。排序是首批确定性选择，不代表语义相关性评分已完成。

MemorySource 要求非控制适配器提供已经有界的来源检查结果，核对原用户/机器人、时间/版本、字节与预期结果投影；摘要匹配不能把失败解释为成功。本检查点测试使用明确标注的受控来源适配器，尚未接入原 Episode 文件读取器。所有命中均为历史数据，不创建 Device、Actuator、AuthorityGrant 或 ExecutionPermit。

内存纠错需要精确 expected_revision 和新来源，保留原 ID、创建时间、类别和 retention。内存移除立即不可检索，但明确不是持久删除：归档墓碑、正文清除、重开不复活和跨版本追溯尚待下一阶段。当前也不证明 Source 适配器 IO 期限、100 ms 子步骤、48 次任务查询预算或 ContextPacket 预算；这些在可信入口组合时验证。

改动仅在已认可的 core semantic 与 runtime semantic/autonomy 模块及导出、行为测试中；core 仍纯 std，runtime 仍只依赖 core。未增加 crate、依赖、传输、数据库或供应商边。

## 实际验收

新增 8 项行为测试覆盖两用户、两机器人、两任务与三类别的实际查询矩阵；跨机器人来源拒绝；256 条满仓与 8 条结果/遗漏；来源不可用与结果投影不符；retention 换 epoch/回拨/到期；新来源纠错、版本冲突与即时内存移除；正文/标签/来源/查询边界；任务过期后的历史终止证据。受控测试不是实际跨任务模型或实机证据。

最终固定源码完成 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`，四项全部退出 0。测试 **1,949 项 / 46 组**，0 失败、0 忽略。实际 ONNX Runtime 动态库和预构建公共回放入口已配置，未通过跳过原生路径代替验收。Worker/supervisor 与回放入口构建也通过。架构元数据检查通过 13 个 crate，未改变依赖声明。

最终核对固定副本与当前 654 个 crate 源码/资源、Cargo 输入及架构检查工具，内容摘要全部一致；全部六阶段日志摘要均与资格记录相符。见[资格记录](../tmp/memory-foundation-qualification-2026-10-07/qualification.json)和[独立核对](../tmp/memory-foundation-qualification-2026-10-07/independent-verification.json)。日志与被取代的检查记录一并保存。

原完整检查因修正超时后终止证据的语义主动中止；随后一次完整静态检查发现新增测试函数超过 100 行。拆分为独立行为测试后，保持其余固定输入不变，再完成全部检查。中止和静态失败未算作通过。core 文件超过 500 行，经审视仍只有纯 Memory 契约这一职责；未因行数机械拆分。测试与业务索引分开。

本次完整资格仅为 macOS portable 根 workspace；13-crate 元数据检查不等于被排除的 native workspaces 也完成运行验收。没有新增 Linux、最低 Rust 版本、真实跨任务 API、实机或真实相机资格。

## 继续实施

继续完成独立版本 MemoryArchive、可信来源适配、单写者与原子发布、纠错/删除/到期后的冷重开和不可用降级，再组装上下文并接入 Agent 只读查询。B9 用两个独立真实 DeepSeek 任务验证经验使用和新观察纠错；B10 分别验证供应商续接和来源可核对的 checkpoint/压缩，不恢复已撤回的四轮截断。

后续检查点（2026-10-08）：[Memory 快照、归档与文件冷重开](audit-0.11-memory-archive.md)已完成，新增墓碑/仓库版本和整个正文的来源检查契约。本页保留首批历史资格；新检查点仍未完成真实来源适配或生产原子发布。
