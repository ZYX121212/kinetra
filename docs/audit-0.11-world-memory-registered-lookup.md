# 0.11 第二十检查点：登记来源的独立当前读取与结果核验

新增既有 World 经验导出模块内的普通登记读取器。入口仅接受可信目录、逻辑 scope 和原 typed reference，路径由完整原 digest 生成，模型不传任意路径。首先拒绝外国 scope、非 Episode 或已经到期的原 wall deadline；目录必须规范、0700。

每次分别读取当前 binding/origin/World 文件，按原独立归档上限加 sentinel 读取；检查私有 owner、600 权限、普通文件、单链接、打开前后文件身份/大小及目录身份，不复用旧来源可用性。缺失、不安全、关联错误、超限、到期、原 IO 与解码错误分别保留为 LookupError，不能视为健康空记录。

binding 必须是原格式单条 metadata：scope/generation/revision、原 execution-derived MemoryId、来源引用、时间、固定 SourceBinding 标记、UnknownRecording 和已委任 Sim body version=1 均逐项核对。root 必须是完整原 TaskOriginArchive 且身份与 reference 相同。固定 Sim 独立配置由原声明重建纯 replay_context，不创建设备；原设备标识来自独立测量 metadata，profile frame 必须与原测量 frame 一致。公开 Agent World reader 再核对原 digest/version/runtime/generation/设备/Skill，并联合回放 World/物理来源。

读前、各文件读后和联合回放后检查原 wall deadline，不生成新等待期限。None 只供非查询的冷发布/回放；生产查询须传原预约期限，最终仍由 Agent 核对任务 owner、task-clock deadline、计费和交付。原 IO 不能强行取消；这是普通同步读取器，必须在非控制文件/事实工作线程组合，不能放到控制或 async executor 上。事实投影是时点数据，不监测后续文件删除。

已接入现有自动发布：来源保存后、经验 snapshot 提交前，从持久三文件独立重读/重新关联/重放，并核对产生的事实与将提交的原 Memory Record。未通过不会提交新经验；独立保存的 marker 不被直接提升为 Verified。

## 实际行为证据

新增三个实际 Sim 测试，使用独立 Task/session 的原 World child 和实际来源登记，调用生产读取器：正向联合回放并核对事实，外国 robot scope 与过期读取拒绝；binding/origin/World 各文件逐一删除/损坏/完整恢复，每次独立重读；超限 root 拒绝。两个独立合法任务的 binding、origin、World 分别替换均拒绝；不安全权限与符号链接拒绝。此处 fixed Sim 不是模型或硬件验收。

## 工程资格

固定源码共 1,110 个输入，其中 718 个编译/架构输入；相对第十九检查点只有 4 个编译输入变化，含 2 个既有模块内普通辅助文件。固定源码运行及当前编译输入摘要一致，未新增 crate、依赖边或协议版本。

macOS 配置实际 ONNX runtime 后，Worker 构建、回放 example 构建、协议一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。全仓 2,130 项测试 / 56 组全部通过，0 失败、0 忽略；13 crate 架构 metadata 独立检查通过。

完整结果见[固定源码运行](../tmp/world-memory-lookup-qualification-2026-10-08/qualification.json)、[独立摘要与行为标记核对](../tmp/world-memory-lookup-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/world-memory-lookup-qualification-2026-10-08/checkpoint-summary.json)和[完整测试日志](../tmp/world-memory-lookup-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

这是来源独立读取/核验能力及实际发布集成，尚未接入有界后台查询事实线程、完整最新仓库/source/retention 复查和交付、模型工具与实际跨任务模型使用。没有 100ms IO 可抢占、当前观察、执行权限或来源认证保证。provider=none，完整愿景仍在实施。
