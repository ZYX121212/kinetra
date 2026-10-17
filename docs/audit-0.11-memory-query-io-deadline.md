# 0.11 第十六检查点：查询原期限贯穿普通 IO 子步骤

新增平台 MemoryIoBudget::within_query，可信组合入口把 Agent 预约中的 task-clock deadline 与 wall deadline 传给普通文件服务。每个子步骤同时受原任务剩余期限、100ms 文件服务上限、原查询双期限约束；后续子步骤不能续期。拒绝异时钟、超原任务期限、已经到期或零剩余时间。平台保持 core/protocol-only，不增加 Agent/runtime 依赖；模型不接收或指定截止时间。

该构造器是可信入口的约束，不认证调用方或恢复 reservation。Agent 最终完成仍核对原 owner lineage、预算、任务状态及交付时间。底层阻塞 IO 超时仍占用信用，真实完成后才能回收，晚到读取不交付；没有系统调用强行取消或全链实时保证。

## 行为证据

平台两项测试：同一查询的先后子步骤保留同一绝对墙钟期限，异时钟/越界/过期拒绝；实际普通线程在受控阶段停留超过继承期限，原信用保持、后续同查询构造拒绝、原线程完成后抑制晚结果并回收信用。

实际 Sim/公开 Agent 组合测试：同一次原 owner 查询预约覆盖仓库打开和独立重读，公开完成返回原查询序号 1；第二次预约实际等待超过墙钟期限，文件子步骤与 Agent 完成均拒绝，原 owner 查询计费仍为 2、原任务声明不变、动作数 0、文件线程实际退出。空仓库只证明计费和期限组合，不是模型经验检索或物理成功证据。

## 工程资格

macOS 固定源码七阶段构建、公共回放构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 全部退出 0。**2,112 项测试 / 56 组，0 失败、0 忽略**，新增三项行为测试；13-crate 架构元数据检查通过。固定完整输入 1102 项，当前 714 项编译输入与固定源码逐 SHA 一致，七阶段原日志逐 SHA 一致。本批仅修改三个既有编译文件，不新增 crate、实现文件、依赖、架构边或协议版本。

[资格记录](../tmp/memory-query-deadline-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/memory-query-deadline-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/memory-query-deadline-qualification-2026-10-08/test.log)、[检查点摘要](../tmp/memory-query-deadline-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`d1110390bb50027b888e7c201148359ece40f3d4cff0853d33e4251a5e389539`。原 world_memory_query_deadline 标记证明实际 Sim 公开 Agent 预约、共享 IO 截止时间、查询计费 2、晚结果拒绝、原任务不变及零动作；此前来源重读、Memory 历史跨任务读取与 Context/Memory 实际故障标记再次通过。

## 尚未完成

本批为组合所需期限接口与实际行为验证，Worker 模型生产查询路由尚未接通；自动 World 经验发布、最新仓库与来源联合复查、事实投影线程编排、模型读取/实际跨任务模型使用和供应商预算/续接仍未验收。provider=none，完整愿景仍在实施。
