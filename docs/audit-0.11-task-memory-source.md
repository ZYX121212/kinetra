# 0.11 第四十一检查点：原任务声明的真实 Memory 来源

日期：2026-10-14。完整愿景尚未完成；本文件记录 Task 声明来源接入，不将它等同完整 Task 计划/进度记忆、Knowledge、学习或实机完成。

## 实施边界

在既有 runtime Memory 模块、Agent Task 来源适配器、Worker 普通来源查询线程与 supervisor Memory 入口内实现，不新增 crate、依赖边、第三方依赖或协议 schema。既有 TaskOriginArchive 增加严格完整解码并返回原完整 envelope SHA-256 的窄接口；原 archive/version/bytes 不变。

可信入口显式配置 `--record-task-memory`，与原私有仓库、Robot scope、原会话记录配对。Worker 在原 `record` 处理且未开始物理动作时，独立重开原任务归档，按原用户/机器人 scope 生成一条 Task 类声明记忆。ID 来自原 Task ID；完整 TaskIdentity、原声明时间、所有目标/home、原 clock/window 和全部累计预算原样保留，正文有界且不会裁剪目标或预算。Task 来源为原完整 TaskOriginArchive，登记私有独立 `.task.pb`，不保存第二份 Memory 正文。

事实类别仅 RecordedFact；正文明确 declaration-only，不断言计划、进度、物理结果、当前状态、学习收益或执行许可。runtime/Agent/来源读取器均没有执行器句柄；模型仍只有原只读 Memory/Context 工具，写入标志来自可信进程配置。Task 生产不要求物理经验导出；supervisor 现有共享 Memory 路径仍保留原显式经验导出行为。

生产查询的候选选择首先验证完整 TaskIdentity 隔离，然后在既有八名额普通 IO 服务上读取全部当前 Task 来源，核对准确源 digest/schema/原 task/原时间与确定性正文。启动预准备可能在私有线程检查同用户/机器人下其他 Task 的来源；查询候选隔离发生在来源核验之前，外任务不会进入模型可见查询。准备和交付后复核继续使用原查询双期限和收费，不产生新预算。Context 使用实际交付的原查询，再复查当前仓库和来源，源删除/损坏后排除原引用；Task 不提供 World 几何，也不替代下一步新 State。

原唯一写者、当前 generation 比较、墓碑、原子发布和容量上限保持。活动写者或损坏仓库拒绝 Task 发布；不把损坏仓库替换为空仓库，不启动动作或复用失败目录。原 World Episode 登记/核验及既有 Expired/Capacity 交付规则保持。

## 验证状态

已完成针对实际 Worker 生产发布、查询/Context、源删除/损坏/恢复、外任务隔离，以及原目标/预算和三动作完成路径的行为验证。实际 supervisor→Worker→模型工具投影桥接与独立完整 Task 来源字节核验使用 provider=none；不能称为真实模型请求。固定源码七阶段全部通过：Worker/supervisor 构建、独立回放入口构建、协议生成一致性、格式、全工作区检查、严格 Clippy 和全工作区测试。2,221 项测试 / 57 组，零失败、零忽略；13 crate 架构检查通过。固定 1,167 个全源码输入，753 个编译/架构输入；19 个既有文件修改、4 个既有模块内新文件，无 crate/依赖/schema 增加。最终源码与资格快照、实际使用二进制摘要一致。

真实 DeepSeek H 使用全新私有仓库及显式 Task 发布标志，先准确查询 task-declaration-v1，再读取完整关联 Context，每个动作前读取新 State，完成两目标及 home。8 次已接受且关闭的模型 admission，原 reservation=80,000/100,000，reported total=45,990，最大 input=7,704/8,000；三个动作均 verified success，最终 Completed/stationary。独立核对原完整 TaskOriginArchive 的完整摘要、私有登记来源、查询中原声明 bytes、全部目标与七项累计限额；原声明记忆在物理完成后保持不变，仓库 generation=5，包含一条声明及三条真实经验。

完整模型、物理，以及 Memory/Context/规划联合独立冷回放全部通过，源字节不变，回放不产生新 API 或动作。八个历史回放/核验脚本全部通过，包括旧经验、纠错、删除和容量拒绝；旧 8,098/8,000 输入失败及严格规划拒绝仍保留。实际 API 模型为 DeepSeek，此证据不冒充 OpenAI/GPT。独立核验脚本首次因 DTO 时间字段误写为 id 而失败，按原 DTO epoch 修正后通过；没有改写实际来源或重新运行模型。

资格与证据目录：`tmp/task-memory-source-qualification-2026-10-14/`。实际请求目录：`tmp/deepseek-task-memory-live-2026-10-14-1791964995429924000/`。独立总核验见 `independent-verification.json`，真实来源核验见 `task-live-evidence-verification.json`。

## 剩余范围

完整 Task 记忆还需独立原任务转移、World 和物理回执证明的计划/进度来源，不能从声明推断成功。Knowledge 还需明确用户陈述/偏好及纠错来源。三类保留/压缩、mutation/crash 恢复、长期容量、学习/创作、OpenAI/GPT 实际 API、实机/相机及完整愿景的其他要求仍未完成。
