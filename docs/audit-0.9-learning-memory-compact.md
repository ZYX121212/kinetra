# 第六十五检查点：紧凑历史与候选时序反馈

完整愿景仍 active。本轮针对第六十四检查点真实失败：历史模型反馈重复包含原 MemoryArchive hex 与 decoded snapshot；三个候选的时序拒绝只有错误名，随后实际输入 8,215 超过原单次 8,000 tokens 上限。原失败保留，不重新标为成功。

## 明确版本与完整来源

现有模型适配器新增 `LearningMemoryBinding::project_compact` 和 `BrainCallJournal::create_learning_memory_compact`；Supervisor 显式 Memory 组合使用 `bounded-learning-memory-v2` 根。v1 API/根及其确定性投影保持不变，公开只读模型/Memory 联合入口同时识别两类，并按原根选择唯一对应投影，拒绝版本与反馈混用。

v2 在完成原 sealed receipt、outer/inner、原身份/时间/预算/收费/terms/conditions/retention 以及完整嵌套 archive 校验后，仅从模型视图省去 `memory_archive_hex` 这个重复字段。完整 decoded snapshot、所有其余 receipt 元数据与完整原 query archive SHA 保留，附明确 `learning-memory-compact-v2` 标记。原 wire、admitted/completed 仍完整保存；没有摘要替代来源、删减命中或忽略缺损。计数只在完整检查及输出容量检查成功后推进。未改变原 24 calls/250k、单次输入 8k、输出 2k 或原 model/query/motion/期限账本。

完整模型历史必须验证原反馈确认、原查询收费与下一已接受请求中的精确结果。只保存或 commit 不证明消费。紧凑投影不认证 producer，不是当前状态、执行许可或学习成功。

## 当前身体时序说明

既有 Worker 的仿真身体构造、body 查询和拒绝反馈共用独立固定的半径、线速度与角速度常量。仅对已经过 wire 长度/数量/数值边界校验的被拒候选，给出每段上一 cue 释放时间、可用 transit、平移与转向各自最低时间，以及两者最大值。先前 hold 占用不再错误算入移动时间；与上一释放时间相等也明确拒绝。有限 wire heading 范围保证差值小于 pi，和编译器归一化角差一致。

这些是必要运动学下界，不是足够的轨迹、动力学或停止保证。编译器、隔离 trial、正式执行和安全检查保持原职责；不生成替代候选，不修改模型 proposal，不返还失败收费。只在普通静止阶段生成至多六段反馈，不引入控制路径等待、无界存储、新 crate/依赖边、设备权限或训练后端。

## 验收边界

行为测试覆盖紧凑结果与 v1 完整解码/元数据一致，移除前仍拒绝坏 archive，计数原子性，以及实际 Worker 与归一化模型的 v2 下一请求关联和 v1/v2 混用拒绝。实际进程时序测试复现角速度不足和 hold 重叠，检查精确 800/2,800 ms 下界、原候选收费且 motions/trials/model_calls 为零。受控回调仍不是真实提供方或学习迁移。

最终固定源码资格与真实运行结果以 `tmp/learning-memory-compact-qualification-2026-10-16/` 的独立记录为准；未通过前不宣称完成。原视觉 Deadline、Memory 容量首次失败及真实任务失败来源继续保留。视频、训练、广泛学习迁移、完整学习 context source bundle 和实机仍需要独立实现与验收。

## 最终资格与真实运行

最终七阶段全部通过：2,327 tests / 60 groups，13 crate 架构检查，805 份编译输入、1,244 份固定快照输入、四个二进制摘要一致；相对第六十四检查点只修改十份已有 Rust 文件，没有新增编译文件、依赖或目录边界。28 项独立核验通过，包含旧 v1 的完整/未消费前缀、原真实失败任务重放、新 v2 源/下一请求联合重放、六种公开拒绝变体和版本混用拒绝。本节为资格后文档追加；编译输入没有再次修改。

首轮独立 runner 缺少旧 Task H 位置索引，退出日志及结果保留为 `first-missing-index-*`；复制原位置索引后，所有 28 项重新完成，未改变原任务来源或 Rust 输入。开发期 Clippy 提示联合测试过长，已在冻结前提取同文件辅助函数，无新增 lint suppression。

受控实际 Worker 样本的模型历史从等价 v1 的 9,307 bytes 降至 3,989 bytes，减少约 57.1%；只省去重复编码，完整来源仍保存。新真实 DeepSeek 任务记录于 `tmp/deepseek-learning-memory-compact-live-1792115632783091000`，使用 `deepseek-flash` 和明确 v2 根，凭据未进入档案/argv/日志，无硬件动作。

该真实任务有八次模型响应，全部被原边界接受，报告输入 33,827 / 输出 1,001 tokens，原预留 80,000，单次实际输入最高 6,707，低于原 8,000；没有提高 24 calls/250k 或单次预算。实际历史反馈 3,994 bytes，等价 v1 为 9,318 bytes。公开 Memory 重放及独立提供方记录检查确认旧失败来源经完整 wire 到达下一已接受真实请求，原任务/时钟/停止时间保留。三次时序反馈也精确出现在各自下一已接受请求；每段时间下界由原模型 proposal 独立重算一致。

**任务仍失败，未完成正式执行。** 前三个候选因 ImpossibleTiming(1) 被拒，第四个通过静态检查；一次隔离 trial 执行三段，其中前两段 Completed，最后一段未在原时限内 settle，形成三个完整失败 Episode。原候选额度 4 已耗尽；即使 trial 仅用 1/3，继续必须提交新候选，系统仍按 candidate_budget 停止，不恢复额度。最终 phase=Stopped、model_calls=8、candidates=4、trials=1、motions=3、task_completed=false。正式执行次数为零。

`real-compact-memory-verification.json` 与 `real-compact-physical-joint/verification.json` 保存真实历史、当前参考、原候选、三份 Episode、原收费和停止状态的完整独立关联。物理工具核验全部反馈可用、无数值投影差异；实际 Worker 原文件与保留副本逐字摘要一致。补充时序脚本初次错误假定 decision 只有 accepted 字段，改为校验完整 accepted/call_id/response_id 后通过；未修改任何原响应。验收不再调用 API 或执行动作。

本轮完成紧凑历史及当前身体必要时序反馈，证明这次真实任务没有再次触发输入容量拒绝；没有证明训练、泛化迁移或记忆引导的任务成功。下一步需把当前策略的收敛条件、候选自检语义与原 trial 失败纳入完整学习上下文，让模型在原额度内自行形成可执行方案；不能放宽 settle、跳过 trial/formal 或提供完整动作答案。完整愿景仍 active。
