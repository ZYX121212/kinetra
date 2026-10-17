# 0.11 第二十六检查点：实际 Worker Context 与当前 Memory 联合捕获

沿用已认可的 Agent/Worker 仿真上下文和 Memory IO 边界，在既有模块内增加两个普通实现/fixture 文件；不新增 crate、依赖、协议版本或 Kinetra 依赖边。

## 原查询与当前捕获

配置显式 Memory 仓库的开发会话，只有 Memory response 在实际本地响应写入成功后才保存为最近可用原查询。单独准备归档、超时交付或拒绝结果不替代该原查询；保存量最多一份。随后 `context` 接入第二十五检查点的 AgentContextMemoryRecord，以完整原任务声明和独立操作者 scope 重新解析完整原归档，保持原引用摘要、查询词、条件、完成时间、generation、筛选结果与计费序号。没有原已交付查询时，既有未请求 Memory 的 Context 行为保留；本检查点不是自动新增 Memory 读取工具。

Context 先预约原任务的共享查询额度和 task/wall 双期限，再在同一个八名额普通 MemoryLookupService 提交独立当前仓库与完整来源重读。它不重复预约原 Memory 查询，不恢复历史 owner，也不从旧查询 snapshot 构造当前仓库。服务重新读取完整 memory.archive、当前 World/origin/binding 原字节并执行既有来源关联/物理回放，发布前再次核对来源与完整仓库；Context owner 的轮询只消费有限非 IO 数据。

完成后由原 Context facade 和组装器在同一原预约下重新捕获当前 Sim feedback、World 和 capability，保留所有原 source/time/version/frame/validity，commissioned Sim body/skill 使用现有 Memory 查询配置。当前 MemoryIndex 与独立来源证明交给原组装器复查。墓碑和记录变化排除，当前来源 Missing/Corrupt/Unchecked 不复制历史正文；当前存储丢失显式 Storage unavailable，队列满显式 Capacity unavailable，原查询自身的 Source/Storage/Capacity 不可用原因继续保留。

这个路径最多一个 pending Context，复用既有八个 IO credits；过期工作继续占原 credit，直至同一普通线程真实完成。轮询和关闭不 join 或等待文件核验。待捕获时重复 Context 或新 invoke 关闭原任务；Stop 路径保持停稳和原已计费 Context 关闭记录。完整 response 及独立 context-query 文件在既有有限记录/响应路径中保存；准备/同步完成后再次核对原 wall deadline，过期正常 response 不发送。

原最近回执来源捕获与独立归档发布仍是开发会话 idle 普通工作中的同步步骤。本检查点新增 Memory 重读不等待控制路径，不能升级为全部生产持久化或所有 Context IO 已异步。

## 实际与受控证据

三个实际 Worker 行为测试：

- Task A 实际动作/会话关闭、经验自动导出和独立原来源登记；删掉 A 目录后，独立 B 的已交付原 Memory 查询进入 Context。B 当前机器人状态、World、capability 实际捕获，Memory 明确 Historical；原 Context 文件冷重开与实际返回相符，引用摘要与原查询完整归档一致。随后实际删除、损坏、恢复登记 World 来源，同一原查询依次被排除、恢复，原完成时间和摘要不变，原 Memory 查询累计两次，B motions=0。
- B 原查询后由可信唯一写者实际持久发布墓碑，再请求 Context，原命中被排除；实际移除当前仓库返回 Storage unavailable，原查询时间/引用和计费仍保留，不能回退成健康空历史。
- 原查询后独立 C 登记新冷来源，B 连续发送 context/stop，实际停止并停稳，没有动作；已计费原 Context 文件冷重开。测试允许真实完成与 Stop 的竞争：已完成 response 保留原 ordinal，待捕获或过期结果保留 Closed/Expired。它不冒称每次停止都发生在尚未完成的 IO 内。

三个确定性普通线程/实际 Sim 组合测试另通过同一确实阻塞的来源线程证明：暂停 simulation clock 不能挽救原 wall deadline，Stop 不等 IO 即关闭原 charged reservation，满八名额返回明确 Capacity。超时/取消不提前释放仍在进行的原 credit；释放测试 gate 后回收同一线程。原 Memory admission/delivery 在这些测试中是受控 fixture，不称实际 Worker 交付或供应商执行。全部 provider=none。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、原回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,168 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。没有新增 Linux、供应商 API 或实机验收。

固定源码 1,128 个输入，其中 731 个编译/架构输入；相对第二十五检查点七个编译输入变化，包括两个既有模块内普通实现/fixture 文件。Cargo.lock、依赖图和协议版本不变。独立验证核对完整固定源码清单、七阶段日志摘要、全部既有查询/停止/模型联合回放标记、三项本检查点实际进程标记及三项确定性阻塞/期限/容量行为。当前编译源码摘要一致，最终文档更新后再次核对。

证据见[固定源码资格](../tmp/worker-context-memory-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/worker-context-memory-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/worker-context-memory-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/worker-context-memory-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

已经推进实际开发会话的原已交付查询 → 当前仓库/来源重新捕获 → 当前 Robot/World/capability 与历史联合 Context；不能升级为 B9 真实模型跨任务使用。模型 Context 工具和决策引用联合记录、当前冲突纠错、其他完整来源类别、纠错/保留/回收、生产非阻塞持久化、供应商窗口/压缩、实机和相机继续实施。完整愿景 goal 保持 active。
