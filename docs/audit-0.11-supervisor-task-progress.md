# 0.11 第四十八检查点：Supervisor 进度配置与模型可读 Context 路由

实施日期：2026-10-15。完整愿景未完成。本轮将已验证的 Worker 自动进度接到 Supervisor 操作员配置和模型只读工具路由，不宣称真实 provider、模型决策或完整模型记录联合验收。

## 实现

Supervisor `--brain-sim` 的可信 `--record-task-progress-memory` 与原 `--record-task-memory` 互斥且必须唯一；内部使用 Disabled/Declaration/Progress enum，仍要求 private canonical 仓库、非零 robot 及原录制目录。只转发选定的 flag，不产生新的 crate/依赖边/协议字段。原声明 flag 继续 declaration-only，缺省及旧声明模式的初始提示字节不变。Progress 模式说明 `task-progress-v1` 是已验证历史，初次 settled progress 前可以为空，当前 feedback 与下一次 fresh State 仍约束动作。

接入发现模型反馈适配器此前直接把 nested Context archive body 当作 v1 DTO；遇到 v2 会把内部 keys/atoms 当领域数据。现在先以完整解码 ContextPacket 重建原不变 v1 闭合 DTO，再使用既有 typed model compact projection。不更新任何字段、State/time/费用或源引用；模型反馈中的 query_archive_digest 始终绑定原完整 v2 Query receipt，不能换成规范化 DTO 的摘要。v1 原始字段和旧反馈结果保持。

## 实际行为与边界

新增实际 Supervisor 读路由测试使用真实 Worker、真实配置转发、原 `invoke-once` 全部 scope/Context/Skill/scene/state 字段，三个仿真动作均先取新 State。首个和更新后的进度由 Supervisor Memory/Context 工具方法读取，核验 revision 1→2、同 ID/creation/retention、原 Context query digest 关联以及完整模型领域数据：`original_context_packet` 恢复结果与独立原 Query receipt 解码后 v1 DTO 逐字段相同，不能出现内部 keys/atoms。两份实际 transport 均为 v2。最终原目标和返回完成，progress revision 3；原声明及 World experience 导出继续保留。

测试可按资格环境保留 private `worker`/`repository` 原文件和十条实际 route events（State/原 scoped invocation/Memory/Context），供独立字节、反馈和物理回放核对。route 明确 provider=none/model_calls=0，不伪造模型 request/response/journal。它验证真实工具路由的数据与动作约束，不证明模型自主选择或真实 provider 接受了这些数据。

## 最终资格与独立复核

最终固定源码及证据目录为 `tmp/supervisor-task-progress-qualification-2026-10-15/`。固定 1,184 项完整输入，763 项编译输入；相对第四十七检查点修改三个既有实现文件，新增一个既有 Supervisor Memory 模块内普通测试文件。Worker/Supervisor build、archive example build、protoc 35.1 一致性、fmt、workspace check、严格 Clippy、workspace test 七阶段全部通过：2,250 项测试 / 58 组，零失败、零 ignored；13 crate 架构检查通过。全部复核后当前编译输入及三个资格二进制 SHA 一致。

独立验证器核对 103 份保留原文件与十条 route events：State→scoped Invoke→Memory→Context→State→scoped Invoke→Memory→Context→State→scoped Invoke。三次调用的完整 Task/session/Context/Skill/revision/scene/state 字段与紧前原 State 一致，并与原 command Input/Response 字节及 scope、序列、收到/记录时间关联。初次与更新后的 Memory records 分别 revision 1/2，ID/creation/retention 原样保持。

两份原 transport Context archive 均为 v2，分别 5,889/6,779 bytes（不含 Query envelope）；独立展开 transport 字典/原子表与模型 packet 的 `$bytes`/`$time` 表示后，完整领域字段逐项一致，version=1 的原 DTO 中不存在内部 keys/atoms。原 query digest 绑定各自实际 Query receipt，记录、声明、收据数和当前运动计数一致。最后 progress revision 3、三个目标动作与返回完成；实际 Worker 完整 source CLI exit 0，原 source SHA 不变。所有 103 份原文件在复核前后保持 SHA。

既有 Worker 自动进度/完整 Context、旧引用撤回、缓存当前文件要求、source CLI 正常及错误摘要/根/参数拒绝均通过。全量回归结束后串行复核旧真实 DeepSeek H 的 model、physical、Memory/Context/planning 三条入口全部 exit 0，原八次 admissions、80,000 reservation、45,990 reported tokens、三次动作及全部原字节保持。只读复核没有新 API/动作；本轮新动作属于明确记录的 provider=none 仿真测试。

本轮最终状态为 Supervisor configuration/normalized tool route/transport-v2 domain projection=true，model record joint progress acceptance/actual provider progress acceptance=false；不能把预设工具序列的成功称为模型自主决策。

## 未完成

真实模型读取新进度及读后决策、完整 Brain model/Worker/Memory/Context 记录联合验收仍需完成；真实 API 或归一化模型 fixture 应分别标记，不能把本轮 provider=none 路由当真实模型结果。其他原愿景要求，包括 scoped/长期 Memory 容量与降级、Knowledge/学习/创造、OpenAI/GPT、硬件/相机和完整产品验收，继续推进。
