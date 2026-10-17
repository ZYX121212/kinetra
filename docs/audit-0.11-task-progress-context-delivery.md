# 0.11 第四十七检查点：完整 Task 进度 Context 交付

实施日期：2026-10-15。完整愿景未完成。本轮解决第四十六检查点实际 Context 的容量拒绝及换版后重复冷准备问题，保留完整事实、原查询关联、费用和期限；真实 provider/模型进度决策仍未验收。

## 无损独立归档编码

新增显式 `ContextArchive::compact` 和独立 Context archive version 2；默认 constructor、原 v1 DTO/格式/完整原字节保持。Magic 家族沿用，version/length/body 仍由 SHA-256 一并绑定。实时 Agent/平台协议字段不变，无 crate、依赖边或第三方依赖变化。新增普通 codec 文件属于既有 protocol 的 Context 历史归档职责。

v2 采用排序字段字典、仅在节省字节时采用的小写 hex byte-array 标记，以及完整重复子树的共享原子表。原子定义无引用，不能递归或循环引用；不截断正文、SourceReferences、收据、原 Task/时间/元数据或缺失分类。完整展开仍经过原 v1 闭合 DTO、原领域校验及逐字节 canonical 重编码，随后 v2 也必须精确重编码一致。不能把 checksum 合法或字典结构合法当作事实、当前状态或执行权限。

编码前保留原 64 KiB 完整未压缩 Context 上限；输入/最终编码上限不变。字典与原子表各最多 256，键最多 64 bytes，递归深度最多 32；原子定义展开共用原完整 byte budget，完整 packet 展开另受同一上限，未知索引/重复或未使用表项/非规范 hex/循环/放大输入拒绝。合法但过大的 v1 数据也不能通过 v2 逃避原容量限制。

每个不可变 ContextArchive 用一个实例内 OnceLock 保存已验证的完整 canonical 编码，避免同一原响应在容量核验、写入、重开和完整响应比较时反复转换。cache 不参与历史值相等性，不保存来源可用性/当前 State/权限，不存在全局 mutable state。decode 只有通过完整 envelope、闭合领域及 canonical gates 后才保留原字节。

## 实际交付与来源准备

Worker 仍先尝试原 v1 完整响应；超过原 7,500-byte local archive ceiling 才尝试 v2，原 16 KiB line/command bound 与最终原 wall/task deadline 完全保留。仍超限则原 ordinal/elapsed 下明确 Capacity。既有两份收据的恢复测试现在核验完整 v2 响应、两份原收据/原收费和原任务未完成，替代“永远必须 Capacity”的旧断言。

可信进度 publisher 已完成完整 cold replay、first/current 原 root 检查及原子 commit，并 cold-load 仓库一致后，才交出 immutable PreparedTaskProgress。Actor 以原八个总 credits 发送给唯一 ordinary source service；只安装已验证的 immutable facts，不重复占用 service 做刚完成的整份归档冷回放。Hint 不做 IO、不等待服务、不更新费用/时间，实际每次查询仍重开并重哈希当前文件，缺失或损坏照常排除。首次 root 和历史完整 witness 都保留，不允许 Agent/model 构造这些内部 hint。

Context recapture 只复查原成功查询交付的准确 Memory records。当前仓库仍完整有界读取、双次 byte 比较；如果记录已换 revision 或字段不同，不先重放无关新版本来源，原 Context 领域规则据当前记录撤回旧引用。原记录仍完全一致时，first/current 两份当前文件仍必须都核验。当前原始查询健康为 unavailable 时，不凭后来的 cache 虚构一次成功交付。

## 行为证据与资格

实际 Worker 三动作流程已定向验证：first progress 与更新后的两源 progress 均以完整 Context v2 交付；原查询完整 body/来源 metadata 保留，旧 revision 明确 WithdrawnOrChanged，原创建时间/retention/first source/原费用不变，每次动作使用新 State，原目标与返回完整完成。保存初次查询/Context、更新后查询/Context、旧引用撤回 Context，以及 initial/updated/current 三份完整 Task 来源，供独立核对。没有 provider 调用；实际动作均为仿真。

纯归档测试覆盖 v1/v2 原字节回读、全部 robot/bulk 类别、原容量拒绝及字典/原子索引、未使用项、循环和展开预算攻击。普通 recapture 测试覆盖换版先于 source IO 排除、准确原记录仍需两源，以及可信预准备后真实文件删除仍排除。
## 最终资格与独立复核

固定源码目录及全部证据位于 `tmp/task-progress-context-qualification-2026-10-15/`。固定 1,182 项完整输入，762 项编译输入；相对第四十六检查点修改 17 个既有文件，新增一个既有归档模块内普通 codec 文件。Worker/Supervisor build、episode archive example build、protoc 35.1 一致性、fmt、workspace check、严格 Clippy、workspace test 七阶段全部通过：2,248 项测试 / 58 组，零失败、零 ignored；架构检查通过 13 crate。无新 crate/依赖边/第三方依赖/实时 schema 字段，新增的独立 Context archive v2 已明确区分。全部复核后当前编译输入及三个资格二进制 SHA 仍一致。

独立验证器从保存的原 Context query envelope/protobuf body 展开 v2 字典与原子表，核对完整原 Task declaration、完整初次/更新后 MemoryRecord、原 query cause/SHA、原创建时间/retention、当前 warehouse generation、收据数和费用关联；旧引用明确为 Excluded/WithdrawnOrChanged，并继续指向原查询摘要与原收费。完整原子定义和 packet 的 byte budget 也独立核对。

| 实际原响应 | 同数据独立重构的 v1 完整 bytes | 实际交付 bytes | 实际格式 |
| --- | ---: | ---: | --- |
| 初次完整进度 Context | 8,139 | 6,198 | v2 |
| 更新后两源完整进度 Context | 10,232 | 7,072 | v2 |
| 原 revision 撤回 Context | 6,615 | 6,615 | v1 |

完整展开保留全部字段，原 7,500-byte ceiling 未改变；原 packet/消息元数据用于独立重构 v1，实际 v2 protobuf 也逐字节重建比对。撤回响应原 v1 已能交付，因此不迁移格式。三份原 Task 来源均保持 first prefix/first child 字节；最终 current source 932,384 bytes，21 原记录/三完整 children，原使用 [motions,recoveries,models,queries,searches,candidates,trials]=[3,0,1,8,0,0,0]。models=1 是原测试工作预留，不是 provider 执行。实际 source CLI 原 root 回放 exit 0，结果与测试内 CLI 报告逐字节一致，11 份保存证据的 SHA 不变。

四项新归档/选择/预准备行为标记、既有 Model compact fault 标记、既有 Task 投影/版本更新/来源/当前双来源及六项实际自动发布标记全部复核。旧纯 Sim 完整来源 CLI 和错误摘要/根/参数拒绝仍通过。全量测试终止后串行复核旧真实 DeepSeek H 的 model、physical 与 Memory/Context/planning 三条入口全部 exit 0，原八次 admissions/80,000 reservation/45,990 reported tokens/三次动作和全部原来源字节保持；这些只读回放无新 API/动作，联调仿真动作单独记录。真实模型读取新进度仍未验收。


## 未完成

Supervisor 启动配置和真实 provider/模型进度读取、完整任务决策联合验收尚未完成；本轮实际 Context 成功不是这些证据。较大合法 Context 仍可能在原上限或原期限内明确拒绝，不能声称任意历史必可交付。Memory 独立故障降级、长期容量/GC、Task/Knowledge 全覆盖、学习/创造、OpenAI/GPT、硬件/相机与其他完整愿景要求继续推进。
