# 0.11 第二十二检查点：实际会话 Memory 查询与当前联合复查

既有开发仿真会话在显式配置 `--memory-repository`、原 context robot、原证据目录和经验导出后，提供有限 `memory <literal terms>` 命令。目录仍由操作者选择；模型仅提供最多 256 字节关键词，不传任意文件路径。未配置不会默默创建默认经验库。沿用既有配置的显式导出要求，没有增加 read-only 参数、crate、依赖边或协议版本。

## 原任务、后台查询和历史事实

请求使用原 command index 的因果 id、完整当前任务声明、当前 trusted 时间和独立已委任 Sim body version=1 / 当前 Skill revision。Agent 预约先消耗原共享 query/memory 预算；scope 和原 task-clock/wall deadline 经 MemoryIoBudget::within_query 贯穿服务，不创建新期限。文件线程只接收 typed keywords/query/budget，不持有 Agent 预约、任务执行 owner、Device 或 actuator。

普通线程读取完整当前 `memory.archive`，规范私有目录、600 普通单链接文件、原 owner/inode/长度及各归档上限均复查。严格独立解码后，既有 MemoryIndex 按 task/scope/conditions/civil retention/literal keywords 选择候选；最多 256 条记录、每条八个来源。候选来源独立验证，而非将候选匹配视为成功。Agent 完成端收到的 CapturedMemory 来源视图仅有限内存检查，不含文件 IO 或回放。

每个新的原来源独立完整重放 World/物理记录，保存有界的不可变事实投影、原 reference 和完整 binding/origin 指纹；不保存 Memory prose 或传感器 bulk 字节。每个服务最多缓存 2,048 个来源，满额不重建服务或悄悄忘记名额。独立冷准备可能超过原查询 100ms：原请求保持名额直到实际结束、迟到结果拒绝且不退款；后续是新的原任务查询，不掩盖失败、复制旧预约或延长期限。一次过期后不继续准备其余未准备来源。准备只是在普通线程建立历史事实，不是该过期查询已交付的证据。

复用投影前，每次完整重读当前 binding/origin/World 三文件并核对原完整指纹。候选扫描后再复查当前三文件，最后重读完整 Memory archive 并要求原完整字节相同、目录身份未改变。读取期间删除、替换、纠正或新提交均不能用旧健康数据交付。缺失/损坏来源分别降级并排除；仓库损坏、外国 scope 或读取期间新提交明确 StorageUnavailable；缺少其他类型来源 adapter 标 Unchecked，不伪造三类 Memory 都已完成。复查是查询内的明确时点，不监测其他进程在最后一次复查后的改变，也不是目录/来源认证保证。

任务端只做有界后台 poll，最多一个待完成查询，其余拒绝为容量不足并保留已消耗原预算。超时的实际后台请求进入最多八个待收集 id，继续占用服务名额直到实际完成/终止。当前输入仍可处理 Stop；移动路径拒绝 Memory 命令，执行原受控停止且不启动查询 IO。任务关闭会记录原未完成查询的明确完成/拒绝，不等待活动文件 IO。服务 Drop 不证明阻塞读已经退出；实际进程终止分别验收。

## 结果与本地交付

最终 Agent 核对原 owner、task-clock/wall deadline、最新当前 Sim Skill 条件、当前 civil retention 和原预算。历史结果最多八条，不成为当前观察、执行 permit 或新任务的目标进展。完整 MemoryQueryArchive 独占保存、同步及冷解码；本地响应提供完整 archive hex，且明确 historical_record=true / execution_authority=false。

沿用既有 16 KiB command journal，本地 archive 编码超过 7,500 字节拒绝而不截断。查询准备记录先保存；在本地响应准备之后再次检查原 wall deadline，不能写出迟到的成功响应。原记录不宣称 actual pipe delivery，实际响应/写失败仍由既有原 command journal 区分；本地准备失败保留原记录/预算并关闭任务。普通持久记录/管道写仍沿用既有开发会话机制，不能声称内核 IO 可抢占或生产非阻塞持久交付已完成。

## 实际证据

新增七个实际 Worker 集成测试：Task A 保存真实 World 经验、原证据目录删除，独立 Task B 历史查询/冷重开，任务 B 无动作且共享原记录不变；当前来源删除、损坏、原样恢复；最新仓库墓碑/版本重读、存储损坏；冷准备期间立即 Stop，静止/零动作/原查询重开；已经准备的缓存逐一拒绝独立合法外国 binding/origin/World 替换并接受原样恢复；当前 civil retention 到期排除、合法外国 scope 仓库明确不可用；实际移动中 Memory 请求拒绝、原停止和物理回放、未执行查询 IO。

另有两个确定性实际发布/文件变更测试，在候选事实扫描后、最后复查前提交新的墓碑或删除 World 来源，分别拒绝旧快照和排除失效来源；一个实际 Agent/普通服务测试验证准备记录保留、交付期限已到期时不写出成功响应。冷准备失败与后续新查询各自保留真实计费、原 query archive 和原状态，不把首次拒绝隐藏为成功。

## 工程资格

固定源码共 1,117 个输入，其中 723 个编译/架构输入；相对第二十一检查点有 11 个编译输入变化，含 4 个既有模块/fixture 内普通实现或测试文件。没有新增 crate、依赖或协议版本；当前编译源码与固定输入摘要一致。

macOS 配置实际 ONNX runtime 后，Worker 构建、回放 example 构建、协议一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。全仓 2,146 项测试 / 56 组全部通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。独立验证逐项核对本检查点实际查询/失效/停止/移动中拒绝的四个标记，并保留既有各阶段与来源故障标记。

证据见[固定源码结果](../tmp/world-memory-live-query-qualification-2026-10-08/qualification.json)、[独立摘要与行为标记验证](../tmp/world-memory-live-query-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/world-memory-live-query-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/world-memory-live-query-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

实际本地开发会话已有 World 来源 Memory 查询及本检查点联合当前复查，但供应商模型工具与通用 Context Memory 组装还未接入。完整三类来源、纠正/冲突/保留压缩与来源回收、生产非阻塞持久发布/交付、token/context 窗口以及真实跨任务模型使用仍需实现和验收。provider=none，没有新的供应商、实机、相机或训练验收。完整愿景仍在实施。
