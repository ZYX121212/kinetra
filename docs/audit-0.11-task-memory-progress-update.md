# 0.11 第四十三检查点：Task 进度版本更新与原创建锚点

日期：2026-10-14。完整愿景未完成；本轮补齐第四十二检查点的领域进度版本更新。生产完整原字节 producer/reader、实时来源复查和真实模型读取进度仍待接通。

## 实现

既有 runtime Task Memory 内实现 `extend_world_history` 与 `corrected_progress_record`，不增加 crate、依赖边、第三方依赖或协议 schema。经过原 Task/World/物理重建的进度保留有界私有 witness：完整声明、原 measured home metadata、World profile、goal verification config、原记录序列、已用 capability descriptors 和全部 sealed physical outcomes。只复制最多 32 个计划实际用到的 descriptor，不复制外部可任意容量的 registry；原记录与物理结果分别受原 403/32 上限约束。witness 不序列化给模型，也不持有设备或执行许可。

新进度必须逐字段延续全部旧 transition，保留同一完整声明/home/configuration、旧 physical outcomes 及已用 descriptor；原 user/robot/task/session/schema 和时钟相同，完整 source digest 必须变化，且确有新增接受记录。允许同一 clock instant 有新接受工作，不编造时间流逝；只更换 digest、缩短历史、改变原收费或声明/验证参数不能构成更新。

首次发布进度的 source 是不可变 creation anchor。后续 projection 只保留 first/current 两个 source 引用，连续更新不增长引用链；新记录保持原 ID、类别、最初创建时间和 retention，以准确 expected revision 生成 next revision。旧 projection 必须核对旧记录完整正文/来源/事实类别；RecordFact 不能被声明为 VerifiedSuccess。唯一写者、当前 generation 比较、持久原子发布仍使用既有 MemoryArchiveStore；原 Task/World/物理事实不被改写。缺失 initial source 时当前查询排除记录，不能只验证最新源。

## 行为证据

五个新增 provider=none 测试使用实际持久 Sim 任务的两次原动作和 sealed outcomes，再独立 Task 重建。持久仓库测试连续生成领域 revision 1→2→3，将两个领域修正合并为最新 snapshot 原子发布，再冷重开真实 MemoryArchive；新查询仅返回同一 ID 的最新 revision，当前 Context 对旧 query 记录返回 WithdrawnOrChanged，且在来源检查前排除旧 revision。原 query charge=1/3，Context 消耗下一共享查询，原两 motion attempts 不变。冷重开的是 MemoryArchive；独立 prefix witnesses 由领域回放重建，不能称作完整原来源文件已登记/冷重开。

故障覆盖：未绑定 initial anchor、stale revision、伪造成功/正文、重复 digest、回滚，以及一个内部仍可通过 Task 回放、但改写了原 StateQuery 收费为 ModelCall 的新历史。完整声明目标顺序、原 home version、独立 verifier tolerances、robot 或 schema 改变也拒绝。declaration-only 来源不能当作 progress witness。另验证同一原时间的新查询可形成合法 extension，独立重建 initial/current witnesses 后查询一致，initial source Missing 明确排除。

固定源码七阶段全部通过：Worker/supervisor 构建、独立回放入口构建、协议生成一致性、格式、全工作区检查、严格 Clippy、全工作区测试。2,229 项测试 / 57 组，零失败、零忽略；13 crate 架构检查通过。固定全源码 1,171 个输入，其中 755 个编译/架构输入；相对第四十二检查点三个既有文件变化，以及既有 Worker 测试职责内新增一个普通测试实现文件。没有 crate、依赖边、第三方依赖或 schema 改动。

五个新版本更新行为和五个既有进度行为标记均由最终测试日志独立核对。当前编译源码与冻结输入逐文件摘要一致，七阶段日志、架构日志和实际使用二进制摘要一致。原真实 DeepSeek H 的完整模型、物理和 Task Memory/Context/规划关联历史以当前构建、独立 root 再回放，三个 gate 全部通过，原来源字节不变；没有新 API 或动作。它是旧声明读取案例的兼容证据，不是新进度读取案例。

资格与独立证据目录：`tmp/task-memory-progress-update-qualification-2026-10-14/`；冻结与七阶段 `qualification.json`，总核验 `independent-verification.json`，原 H 回放 `task-live-independent-replay.json`。总核验明确记录 warehouse cold reopen 与领域版本更新通过，同时 progress source bytes cold reopen、生产 source adapter 与模型进度查询验收仍为 false。

## 下一步的来源约束

可信适配器须独立核验 initial/current 两份完整原字节与摘要，再调用领域接口；只将 TaskTransitionArchive 的摘要当作全部物理来源证明不够。需要把完整原 prefix、原 origin 及其各个 World/physical child bytes 或已绑定的完整 leaf digests 一同关联到受校验来源。不能从磁盘发现的最后 phase、自报成功或同名 execution 文件推断来源完整性。

生产更新应由有意义的计划/物理进度变化触发，不能每次 Memory/Context 查询收费就发布新 revision，否则 Context 的自身收费会立即撤回刚交付的进度引用。原查询/model 工作消耗仍留在 Task journal，Context 显示当前真实累计预算；历史 progress usage 不代表退款或当前额度。初始进度、动作后更新、取消/拒绝、source 缺失/损坏、旧引用撤回、容量不可发布与实际模型读后决策还需完整生产验收。

完整 Task/Knowledge、生命周期/压缩、长期容量、学习/创作、OpenAI/GPT 实际 API、实机/相机及其他愿景要求仍未完成。
