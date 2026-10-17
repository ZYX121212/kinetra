# 0.11 第四十六检查点：可信 Worker 自动生产与发布 Task 进度

实施日期：2026-10-15。完整愿景未完成。本轮把完整进度来源从手工仓库样本推进到实际 Worker 自动生产、版本更新和实际 Memory 工具查询；不宣称真实模型读取或完整 Context 验收。

## 实现与边界

显式可信启动配置 `--record-task-progress-memory` 替代 `--record-task-memory`，仍要求原 `--context-robot`、绝对私有 `--memory-repository` 和新的 evidence directory。原 declaration-only flag 行为不变。新配置复用既有声明发布，并在每次已落盘的 idle checkpoint 检查实际接受的非 WorkReserved transitions；原 query/model 等收费保留在完整 prefix，但收费自身不触发新版本。无额外动作、权限、任务恢复或预算退款。

每次变化只在 owner 无 active child、所有物理步骤已保留时执行普通 IO：重开原完整 Task prefix，与 owner 全部 canonical records 逐项比较；逐个验证原 child digest/原 runtime 根/World/physical 因果来源，构造原有有界 TaskProgressArchive，再独立完整重建。完整归档采用原 64 MiB/32 children 和原任务限额，正文沿用 2 KiB，超限明确拒绝而不删历史。

首次来源 whole SHA 派生独立 progress ID；ID 碰撞、声明 ID 冲突或 tombstone 均拒绝。之后只在当前仓库原记录与 writer 保留记录完全相同时更新，cold-reopen 首次及上一版完整源，以可信原 origin 逐字节校验后延续全部历史。更新保留 first/current 两源、原 ID/creation/retention，精确 revision +1。发布顺序为私有 immutable source、冷重开完整来源与记录核验、原 generation 下原子 Memory snapshot commit、冷重开仓库比较；从不覆盖损坏文件、重建空仓库或复活删除记录。失败可能保留未索引来源和已完成物理证据，不能把写入候选文件当作发布成功。

后台预准备沿用唯一普通 source service，Refresh 与 startup/source/query 共用原八个 outstanding credits，每个 revision 最多提交一次成功的 refresh hint；队列满则稍后再尝试入队，不分配无界队列。执行线程复用原有限来源扫描与解码，缓存沿用原 source slots 上限，满时只淘汰最旧缓存投影。控制 tick 不等待服务；预准备不收费、不创建 query、不给 freshness/期限/权限，实际查询仍逐次读取当前仓库及全部选中来源。冷 IO 可能使一个查询按原 100 ms 期限失败；测试中的后续请求具有新原始 ID 和新收费，绝不续期旧请求。

## 实际行为测试

provider=none 的真实 Worker 正向测试由启动配置和 invoke 驱动三动作，而不是注入 Memory records 或 Task progress bytes。原声明发布后，依次自动得到 revision 1→2→3；首次源字节始终不变，原 root/目标/限额/creation/retention 保留。原模型/Memory/Context 收费不会改变仓库版本。实际 Memory 工具交付 first progress，原 Context 查询保留原限制。最终三个物理子归档、目标和返回确认由实际完整来源 CLI 和独立原 root 再回放；无新 API/执行。

实际故障测试分别删除 first 文件、通过 sole writer 持久删除进度记录、删除或损坏仓库文件，再执行下一合法动作：物理结果已完成并留存，但发布拒绝、仓库字节不变、不发送成功 ACK、不执行第三动作；删除记录不会复活，仓库缺失时不创建空替代文件，损坏字节不被替换。另一个实际测试在首次进度前删除声明仓库，验证同样不产生空仓库。这里拒绝的是后置记忆发布，不是宣称历史记忆可以撤销已授权物理动作。实际 scene-change 失败与 stop 测试保留失败物理事实、原未解决目标和首次锚点，停止推进 revision 而不制造 completion/返回成功。独立缓存测试验证重复预准备维持原上限并允许新当前源替换旧缓存；缓存永远不替代当前文件核验。

## 最终资格与独立复核

修改后的最终资格目录为 `tmp/task-memory-progress-publication-qualification-2026-10-15-r2/`。固定 1,180 项完整输入，其中 761 项编译输入；相对第四十五检查点修改 11 个既有源码/测试文件，新增两个既有模块内普通实现/测试文件，无 crate/依赖边/live schema 变化。Worker/Supervisor build、archive example build、protoc 35.1 生成一致性、fmt、workspace check、严格 Clippy、workspace test 七阶段全部通过：2,244 项测试 / 58 组，零失败、零 ignored；独立架构检查通过 13 crate。当前编译输入及三个资格二进制 SHA 在全部复核后仍一致。

最终自动样本完整 current source 为 918,227 bytes，first prefix 有五个原记录，current prefix 有 20 个原记录和三个完整物理 children；保留全部 first prefix/first child 原字节，最终仓库 generation 5、declaration revision 1、progress revision 3。独立验证器重新检查 envelope/嵌套 checksum、完整原 root、first/current 源摘要、Task 记录前缀延续、三次 GoalAccepted 原分类、原创建时间和 retention anchor/expires、完整 Memory 查询交付与原 Context 拒绝。当前原收费为 [motions,recoveries,models,queries,searches,candidates,trials]=[3,0,1,7,0,0,0]；这里 models=1 是测试中的原工作预留，不是实际 provider 调用。独立 actual CLI exit 0，完整报告与测试内 original CLI 字节完全相同，所有保存来源 SHA 不变。实际 Context 原拒绝为 Capacity/code 6，原 query ordinal 保留，不能计为 Context 交付成功。

六项新自动发布/缓存行为标记及既有投影/更新/字节来源/双来源查询标记全部复核。原纯 Sim 557,817-byte 来源的 CLI 成功及错误摘要/根/参数拒绝仍通过。全量测试终止后串行复核旧真实 DeepSeek H 的模型、物理和 Memory/Context/planning 三条独立根入口全部 exit 0；八次原 admissions、80,000 reservation、45,990 reported tokens、三次验证动作与原目标/仓库字节保持。这些只读复核未发起新 API 或执行；联调测试执行了前述仿真动作，重放只证明兼容性。最终独立结果明确 direct Worker 自动发布/实际 Memory 查询=true，完整进度 Context/真实模型读取/full vision=false。

## 未完成与真实限制

携带 first progress 的实际 Context 联调发现本地完整响应超过既有 7,500-byte transport ceiling，当前正确返回 Capacity；在冷准备并发时也可能按原 100 ms 返回 Expired。没有扩大上限、截断历史/收据、取消收费或将拒绝改成成功。完整 Task progress 的 Context/model 表示仍需在现有完整来源引用与可复核紧凑表示基础上实现；旧 Context 新 revision 撤回的领域测试不能替代本轮完整实际 Context 交付验收。

新 flag 当前只接通直接 Worker 启动，Supervisor/真实 provider 任务编排和真实模型进度读取尚未接入验收。当前严格发布失败终止本地录制会话并保留现场；独立 Memory 故障健康表示与更细的继续/取消策略仍待完善。较大失败/恢复历史超过正文上限、长期来源容量/回收、跨任务 Knowledge、完整学习/创造、OpenAI/GPT、实机/相机及其他愿景要求仍未完成。


## 资格期间追加复核

第一份固定候选源码开始完整回归后，人工复核发现共享 `open_repository` 在 archive 缺失时有创建路径，不能用于已经完成声明发布的进度 writer。本轮改为只调用 `MemoryArchiveStore::open`，并补充首次进度前丢失仓库及已有进度后丢失/损坏仓库测试。原候选日志保留，但不能作为修改后当前源码资格；须重新固定并跑完七阶段。没有放宽来源、存储、原期限或原预算门槛。
