# 0.11 第十九检查点：独立 World 经验来源登记

已有显式导出/共享追加同时保存原 World 文件、独立 TaskOriginArchive 和来源绑定元数据。文件名只由可信原完整 digest 构造固定有限名字，不持久化模型路径。来源登记在仓库唯一写者锁内，完整原字节和独立原任务 metadata 经有限冷重读核对、文件 sync 与目录 sync 后，才发布含这些引用的新 Memory snapshot。原来源不会因为操作者清理会话 evidence 目录而自动丢失。

绑定使用既有 MemoryArchive v1 的单条 metadata 编码，保留原 scope/task/Episode/execution/digest/time/conditions/retention，正文是固定关联标记，evidence 固定 UnknownRecording；不复制可删除的经验正文，也不作为物理结果证明。TaskOriginArchive 保留原测量/设备标识/runtime/generation/声明；实际结果仍需独立配置和完整 World/物理联合回放。已有领域/协议版本与依赖边不变。

新仓库先在显式目录建立空初始化版本并持有原写者，再登记源并按原 generation 原子发布经验；初始化不等于经验提交。已有仓库严格打开，无任何损坏→空仓库回退。来源准备失败保持已发布 snapshot，可能留下有限未引用准备文件，不能计为已发布经验；后 rename 同步不确定性仍保留平台原 DurabilityUnknown，不伪造回滚。原物理源/元数据与 Memory 删除策略分开；墓碑不复活，源元数据中没有第二份经验正文。

登记为只创建/同原字节验证，不覆盖不匹配文件。拒绝非规范/非私有目录、符号链接、多硬链接、不同 owner、不安全权限、长度变化、文件身份替换或不同内容。目录扫描最多 6,147 entries（上限+sentinel），本登记操作保持总 entries 上限 6,146（有限来源槽对应三文件和仓库 bookkeeping）；压力或遗留未引用文件计入容量并拒绝，不无限增长。归档提交时平台的单个私有临时文件另受其原生命周期约束；上述数值是来源登记阶段界限，不把临时文件归为额外来源槽。每个 World 来源使用既有完整归档上限、origin/binding 使用既有编码上限；最多本任务原 motion children 的 finite 临时数据。

## 实际行为证据

新增四项实际 Worker 进程测试：会话自动登记后移除整个原 evidence 目录，共享源/独立 root/绑定仍冷重开，按独立固定 Sim 验证配置走公开 Agent World reader 联合回放并核对原事实；原绑定 UnknownRecording 且不含经验正文。人为制造原新来源 digest 名字冲突、不安全链接/权限，Worker 拒绝且旧 Memory 原字节不变。实际目录压力达到有限边界后拒绝，旧已发布归档仍不变。

保存的绑定只是可信入口的独立原关联，不认证生产者或证明当前来源可用性；文件内容 checksum 不是身份认证，恶意同用户写者不在该本地私有目录保证内。固定 Sim body/profile commissioning 不能作为硬件机体配置声明。

## 工程资格

macOS 固定源码七阶段构建、公共回放构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 全部退出 0。**2,127 项测试 / 56 组，0 失败、0 忽略**，新增四项行为测试；13-crate 架构元数据检查通过。固定完整输入 1107 项，当前 716 项编译输入与固定源码逐 SHA 一致，七阶段原日志逐 SHA 一致。本批修改三项编译输入，含一个既有 World 经验导出模块内普通来源保存实现文件；未增加 crate、依赖、架构边或协议版本。

[资格记录](../tmp/world-memory-source-registration-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/world-memory-source-registration-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/world-memory-source-registration-qualification-2026-10-08/test.log)、[检查点摘要](../tmp/world-memory-source-registration-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`9c690696266bf5dd2eee9918346d9b2c1768c321c038a5350f33aaa2ee01aea8`。原 world_memory_source_registration 标记证明实际 Worker 登记、原 evidence 目录移除、来源/独立关联冷重开、World/物理联合回放和未复制 Memory 正文。冲突、链接/权限与容量分别为实际进程拒绝测试；共享两个任务、自动导出分类/失败、查询期限、来源重读与 Context/Memory 故障原标记再次通过。

## 尚未完成

这是原来源登记/保存与实际冷回放，不是完整生产查询路由、有界查询事实投影线程、联合最新仓库/source/retention 交付复查、模型实际跨任务使用、源保留/准备文件回收或跨机体学习。仍在会话结束后的普通同步记录阶段，没有 100ms 发布或硬实时声明；provider=none，完整愿景继续实施。
