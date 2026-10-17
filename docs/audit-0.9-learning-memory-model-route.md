# 第六十三检查点：学习模型只读记忆路由与后续请求关联

完整愿景仍 active。本轮继续第六十二检查点的实际学习 Worker 查询，在既有模型适配器与 Supervisor 内连接只读 Memory 工具和闭合记录校验。没有新增 crate、依赖、控制器或设备权限；库不依赖 Runtime/Simulator/设备实现。

## 独立模型配置与严格边界

新增明确 bounded-learning-memory-v1 模型记录类，沿用学习任务原 24 次调用和 250,000-token 保守总上限；不改变旧 bounded-learning-v1 或导航记录的额度/工具。新类只允许原六类学习工具加 ReadMemory，禁止导航动作、ReadState、ReadProgress、ReadContext。顺便收紧未录制 for_learning 的 ReadContext 漏口，使其与原文档和录制类一致；没有放宽旧类。新 Memory conversation 绑定原 dance TaskIdentity，必须走任务录制入口。

Worker bootstrap 明确保留 principal、原 declared/deadline、simulation clock 与 profile。LearningMemoryBinding 将完整 DanceTaskDeclaration、Scope、全部七项 limits、只增不减的查询 ordinal 与时序绑定起来；它是纯数据检查器，不能预留 Worker 工作、重置实际预算或认证生产者。

严格解码现有学习 Memory prepared receipt：重复/未知字段、非 canonical payload、SHA/外层与内层不一致、错误 task/session/principal/robot/clock/terms/goal/limits、回退/重复/跳过 read ordinal、超限或错误 causal ID、身体/技能不匹配、超时 Available、权限/新执行/已交付等伪造断言均拒绝。Available snapshot 完整重开，检查 scope、最多八条、无墓碑、身体/技能适用性、原 civil retention 和 literal terms；非 Available 不得带 healthy hits。保留全部原记录/evidence/source/time 元数据，输出历史数据和完整回执 digest，不升级失败、未知或摘要为当前观察、学会技能或执行权。源完整性不是来源认证。

## 实际入口与时限

```text
kinetra-supervisor --learning-sim ABS_WORKER openai|deepseek MODEL [GOAL_DESCRIPTION] --record-directory ABS_NEW_DIR --memory-repository ABS_REPO --context-robot ROBOT32
```

仓库与 logical robot 只能由操作者成对显式配置，Memory 模式必须提供新 model record directory。Worker 继续验证 private warehouse 和 scope；模型参数只含有限 literal query，不能选文件、robot、body、预算或设备。

驱动顺序是原 body discovery 后只提供一次 ReadMemory（指导 query stopped-motion-v1），再检索当前参考、提出新 body-relative candidate、独立 trial 与 formal execution。Memory 不替代参考或试演。每轮仍先向原 Worker 预扣 ModelCall；Memory/Body 继续共享原 StateQuery。调用的独立 roundtrip deadline 至多 100ms 且不超过原父任务期限；超时或边界错误终止并走原取消/清理，不将迟到的响应当下一条命令结果。

100ms 限制对应来源查询/往返，历史数据没有当前观察租约。反馈记录的同步/重开及 conversation commit 仍采用原整体 conversation deadline；读取准备时刻与归一化模型接受时刻分别保留，不冒称同时发生或原时钟互相转换。原录制器只有在 ToolResultDecision accepted 后才允许继续。

## 准备、提交与消费证据

新增 verify_learning_memory_feedback 先检查整个闭合模型历史，再用独立选定的原 dance goal/scope 和完整 Worker replies 重建确定性投影。每个有效 ReadMemory 都必须有确认的 ToolResultDecision；实际 ToolResult body 与原回执投影逐字相同，原 Worker model_calls 必须等于对应原 attempt+1。该反馈还必须完整出现在下一次归一化模型请求里，且下一次有已接受响应。缺失/额外/重复/替换 replies、预算错配、不完整交付和只有已保存回执的前缀都拒绝。

```text
kinetra-supervisor --learning-memory-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_MODEL_DIR ABS_BOOTSTRAP ROBOT32 ABS_REPLIES_DIR
```

replies 目录只接受连续 memory-0.json..memory-N.json，最多 24 个有限 regular source 文件。此入口只读，不启动 Worker、模型 API 或动作；输出明确 real_provider/source_authentication/physical_truth/task_success 未评估。普通 --learning-model-replay 可以读取明确的新记录类，但仍不等于 Memory 联合验收。

## 验证范围

四项纯边界 tests 使用第六十二检查点保留的 prepared sources，并明确标注 reconstructed bootstrap/首条 wire 元数据；保留原失败和十类更新 checksum 后的 task/budget/time/scope/permission 错配拒绝，拒绝不一致外层和重复 JSON。它们不是新真实模型证据。

实际当前 Worker 与受控 Runifold normalized callbacks 完成 body、Memory、后续 search-proposal 三轮记录；原 ModelCall/StateQuery 收费、历史失败、后续请求包含完整反馈和闭合关联均核验。后续 search 未执行实际检索，Actor 无 trial/formal/新运动，不能称学习完成。另用实际独立 Worker 录制两轮前缀：回执已保存且反馈已 commit，但没有下一次请求，新消费校验必须拒绝；普通闭合历史仍有效。

Supervisor 的成对/唯一 operator 参数和延迟进程 fixture 证明原 100ms roundtrip 拒绝、没有投影或计数前进并回收 fixture。新类拒绝导航工具，旧类仍拒绝 ReadMemory/ReadContext。开发期类型、函数规模和 fixture 拆分检查已修正，没有扩大 lint 容限或引入 unsafe。

最终七阶段、13 crate 架构与 25 个独立核验全部通过：2,322 tests/60 groups，零失败/ignored；805 编译输入、1,242 冻结输入，九个既有编译文件修改、十个普通实现/test/JSON fixture 文件新增，无 manifest/lock/依赖边改动。四个资格二进制 SHA 最终一致。新增独立核对三轮完整记录 28 文件及两轮前缀 23 文件：完整原 task/limits/clock/Scope、原模型与查询收费、canonical Worker 档案与 source 原字节、精确 ToolResult 及下一次请求/已接受响应。公开联合重放接受三轮、拒绝前缀；普通 closed-history 重放两者均有效，避免混为学习消费。六项公开 association 错配/缺失/额外/权限拒绝，以及三项使用有效 canonical 仓库的 operator 配置拒绝均验证；配置失败明确发生在 API 前，不依赖缺 key 偶然失败。原失败 source 以当前只读入口重开，原档案 SHA 保持。

最终资格与新增独立核验记录于 tmp/learning-memory-model-qualification-2026-10-16/。原视觉 Deadline、Memory 容量首次失败及未确认根因继续保留。本轮无新 provider API、网页检索或新注册/查询运动；全回归仍运行既有仿真动作。

仍需真实 provider 的记忆使用与新候选/参考/实际试演/正式动作联合验收、完整 learning context source bundle、跨任务迁移、视频、训练和实机；当前不能宣称 L3、自主学习或完整愿景完成。
