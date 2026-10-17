# 第六十七检查点：学习上下文领域契约与历史档案

完整愿景仍 active。第六十六检查点交付了执行配置来源，但导航 ContextPacket 绑定 TaskDeclaration，不能用伪造导航任务承载真实 DanceTaskDeclaration。完整学习上下文需要先有正确的领域类型、来源关系与独立表示。本轮在现有 core context 与 protocol context archive 模块内增加普通实现文件，无新 crate、依赖边或执行权限。

## 原任务、状态与来源契约

LearningContextPacket 绑定完整原 DanceTaskDeclaration、原累计 ContextTaskUsage、独立选择的设备/地图/身体帧元数据、原 MotionObservation snapshot 与组装时间。所有状态保留原 time/version/source/validity；Current/Expired/Future/UnknownClock 是原组装时的明确分类，不能通过复制上下文续期。设备标识不是设备句柄，数据类型不包含 actuator、permit、控制器或预算恢复入口。

每份完整来源引用保存语义角色、原 task/session/principal/window、独立 causal reference/version/SHA、原记录时间、完整 byte extent 和候选 revision。至多 16 份引用，每份声明范围至多 16 MiB；不复制复合 Episode 或传感器 payload。原任务来源必须存在；候选/试验/正式结果相互关联同一 revision。执行准备必须引用当前候选的 passed trial；正式完成声明必须进一步有正式通过来源。失败、取消、未知与成功不同，矛盾结果不能同时占据同一版本角色。未配置/未查询/历史 prepared Memory 明确区分，不从缺失构造健康空结果。

这些是数据关系校验。来源引用不打开文件，不认证 producer，不验证原物理结果，也不自动成为执行许可；组合层仍必须读取独立选择的原文件、比对完整 bytes/SHA，验证复合子 Episode 与原声明。Stopped 是协调状态，不自动声称设备 stationary；Completed 是原 owner 的报告，不替代正式物理核验。

## 独立历史表示与只读入口

LearningContextArchive v1 使用独立 KLCTX001 magic、显式版本/长度与覆盖 header/body 的 SHA-256，完整档案不超过既有 64 KiB 上限。闭合 DTO 禁止未知/重复字段，数组在解码时限长； canonical 编码及重新领域构造共同拒绝有效 checksum 下的 scope、额度、角色/版本或 temporal assessment 替换。观测采用既有有限 motion evidence 编码。导航 ContextArchive v1/v2 保持原语义，两种档案不能互相冒充。

重开始终返回 Historical，即使原组装分类为 Current，也不恢复现在的新鲜性、预算或所有权。读流至多 ceiling+1 sentinel，写/flush 失败不算完整提交；原子发布和持久 sync 仍是组合层责任。

既有 episode_archive 示例增加只读入口：

```text
episode_archive --learning-context ABS_ARCHIVE TASK32 SESSION32 simulation|monotonic|realtime|external CLOCK32
```

调用方必须独立选择原 task/session/clock kind/epoch，不能从输入档案自行接受身份。输出明确 source bytes、producer authentication、physical truth 未核验，不启动模型、设备或动作。

## 验收范围与后续连接

行为测试覆盖完整原学习目标/额度/观测、过期/未来/异时钟不续期、内外观测时间/设备/帧冲突、来源容量/重复/异 scope、候选与 passed trial 版本关系、失败/取消/未知不晋升成功，以及 Memory prepared 与实际交付的区分。档案测试覆盖全量 roundtrip、历史分类、checksum/version/截断/实际容量、有界无限 reader、重新封口的错误关系、未知/重复/noncanonical 字段、解码数组上限和 IO 失败。

首次完整资格记录保留于 `tmp/learning-context-contract-qualification-2026-10-16/`：前六项通过，测试阶段出现两项既有超时假设失败，不能视为整体通过。原始 Memory 冷读在 100 毫秒后 44,249 纳秒完成，正确返回 Expired；另一测试误选 prepared 档案而非实际交付的 expiry refusal。修正只涉及测试：正向模型消费场景固定执行两次各自付费的读取，保留第一次 Available/Expired 回执并证明进入下一次请求，第二次必须实际取得完整快照；导航重放选择并严格核对实际交付拒绝，增加原失败字节回归样本。生产预算、100 毫秒期限、拒绝与物理控制逻辑未调整。第二轮 `tmp/learning-context-contract-qualification-2026-10-16-r2/` 的前六项也通过，但既有 tombstone/storage-loss 测试在丢弃首次读取后，再次读取收到真实 Expired（wall 127.391708ms）却强制解作 Response，测试阶段失败。原完整日志保留；该既有测试的 unwind cleanup 已删除其临时原文件，不能声称仍有这次拒绝的可冷重放二进制。修正后的测试使用首次实际交付的历史；仅在首次 Expired 时允许一次原账本内的付费读取，并严格核对原拒绝、后续额度与新结果。tombstone/storage-loss 两次 Context 查询的 Memory 累计使用量必须仍等于原真实交付的 charge，不能跳过主要断言。可选测试证据出口在每次查询断言前保存独立原查询及当时有限 Worker 前缀，前缀不冒充封闭 session。第三轮完整资格目录为 `tmp/learning-context-contract-qualification-2026-10-16-r3/`。测试样本是显式构造的来源断言，不能冒充真实 Worker 捕获、真实来源内容验证、模型消费或物理 trial。本轮尚未把新 Packet 接入 Worker/Agent/Supervisor 的活跃上下文读取和跨任务经验存储；这些仍按原愿景继续实施。原有已完成的实际 Memory/执行配置来源与所有真实失败记录保留，不因新数据类型或绿色测试而升级结论。


## 最终固定验收

第三轮七阶段完整通过：Worker/Supervisor 构建、两个 Agent 离线示例构建、protoc 35.1 schema equality、fmt、workspace/all-targets check、Clippy -D warnings、workspace/all-targets tests。最终 2,342 tests / 60 groups，0 failed、0 ignored；13 crate 架构声明通过。813 个编译/测试输入及四个程序 SHA 保持一致，较第六十六检查点 10 个既有输入修改、7 个输入新增，无删除；完整冻结输入 1,254 个。32 项独立核验全部通过，记录为 `tmp/learning-context-contract-qualification-2026-10-16-r3/independent-verification.json` 与 `independent-script-results.json`。

新增独立核验读取真实生成的有限历史上下文测试档案，独立验证版本、长度、header/body SHA、canonical JSON 与原 scope/额度/观测/来源角色；只读入口原档通过，27 项 scope、封口、额度、失败/取消/未知晋升、版本关系、重复/未知字段、noncanonical 与数组上限变体被拒绝。该学习档案仍是显式 synthetic assertions，不是真实学习 Worker 捕获。既有实际 Worker + normalized model 的 v1/v2 正向 Memory 场景分别保留两次付费读取和四次模型请求，两个原回复均进入下一次被接受的请求；前缀场景仍因缺少下一请求被拒绝消费证明。原始大快照 wire 保留，不改生产期限。新导航 tombstone 样本首次读取成功，Memory/query charge 为 1/2，实际交付字节与原 `memory-query-2.pb` 完全相同；20 份当时原 Worker 前缀文件保留，两次后续 Context 重查未追加 Memory 费用。它是导航测试的未封闭前缀，不能冒充新的学习 Context 或完整 session。

首次、第二轮资格失败保留，不能以第三轮通过回写。原首次 cold read 的 Expired 与其 44,249ns 超时、原 prepared/实际交付 refusal 字节得到独立比对；第二轮仅保有原完整失败日志，不能补造已清理的原文件。本轮没有新增实时 API、模拟动作方案或硬件操作；未声明新的源束交付、物理真实性、跨任务学习或完整愿景完成。完整愿景继续 active，下一步在既有 Worker/Agent/Supervisor 边界接入实际来源组装与模型消费核验。
