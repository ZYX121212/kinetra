# 0.11 第十三检查点：Context 最近回执的实际 World 来源核验

本批将第十二检查点中的缺失回执窗口接入实际独立 World/物理来源，不新增 crate、依赖或依赖边。完整愿景仍在推进；这里验收的是 Worker 本地仿真最近回执来源，不能替代跨任务 Memory 索引或模型使用验收。

## 原关联与完整字节

Worker 的既有 EvidenceCapture 在实际 child 结束、控制已闲置后发布完整 WorldEpisodeArchive。来源经过独占写入、同步、关闭、冷重开，完整 canonical 字节比较，以及独立 WorldSourceHistory + WorldChildSettlementAdapter 回放；回放结果必须等于原实际 sealed WorldChildOutcome，runtime/generation 也必须等于独立原 TaskOriginArchive。只有这些检查全部成功，才保留原文件 digest、完整字节数、Episode/Execution、原记录时间、原 commissioned World profile 和原结果的关联。它不是从查询结果或模型摘要恢复的关联。

启动时的操作员逻辑 RobotId 在录制阶段、任何物理 child 出版之前固定到来源记录器；principal 必须属于原任务。不能重复绑定、在已有 child 后补绑或用后续查询的不同机器人代替原作用域。没有启用录制时仍明确计入缺源，不假装有独立来源。

协议增加三个不改变 schema/版本的完整 World bundle 工具：严格原字节 decode + digest、有限 reader decode + digest、固定 8 KiB scratch 的完整原字节流式 digest。最后一个只计算字节摘要，明确不解码、不认证、不独自证明物理结果。只有匹配 independently retained、已严格解码并完成独立因果回放的原 digest，且配置保持原值，才能复用该不可变原回放结果。

## 每次查询重新核对

每份原 Context 请求先消耗原任务查询预算、固定原因果 ID 和 100 ms 双期限，再检查至多四个最近 settled child 来源。路径由原可信录制目录和槽位生成，模型不能指定路径或来源；回执的分类、settled_at 和 adopted_at 从原 task journal 读取。原 source reference 包含 scope、完整原 TaskIdentity、Episode/Execution、World bundle v1、完整原文件摘要及原记录时间。

每次独立读取当前文件并核对 regular file、非符号链接、0600 权限、完整原长度、原 profile 与整份原字节摘要。匹配时，原独立回放的事实仍适用于这些逐字节未变的历史来源；缺失返回 Missing，损坏、不同合法归档、改变 profile、非普通文件或不安全权限返回 Corrupt。ContextAssembler 的非 IO callback 只接受完整原引用相等的捕获检查，其他引用为 Unchecked。这个结果仅代表捕获时刻，不能监测随后删除或保证未来交付时源仍在。

成功、失败、取消及未知分类保持原 task settlement/receipt 语义。安全停止不能把原目标失败改成 Success，取消不能完成目标。缺源/损坏时 Context 排除该历史回执并计数，但保持原 task journal 的实际已访问进度、原目标、原预算和当前新观察。任务完成/关闭时原查询 admission 拒绝，不因历史来源存在而重新打开任务。

完整归档重复解码在实际 host-clock 调试构建中超过原 100 ms，原查询正确返回 Expired。因此当前路径重新读取所有字节核对 immutable 原事实关联，没有扩大期限、把 IO 放在 admission 之前、只相信文件名/旧投影或把缺失源默认成成功。最终 Agent completion 仍检查原 task-clock 和本地单调期限。流式文件检查的字节/内存容量有限，但仍使用闲置同步文件入口；异步有界 Context IO、系统调用阻塞时的生产交付保障和原子文件身份防竞态仍未验收。

## 验证

新增两个协议行为测试：完整原字节 SHA-256/严格解码与流式核对、损坏/截断/原 IO 错误及完整 bound + sentinel。synthetic envelope 只证明格式，物理结果由下面的实际 Sim/Worker 测试证明。

新增五个实际 Sim 行为测试：捕获后文件删除需要新查询复查而旧 finite view 不能监测；实际失败后 safe stop 与恢复仍分别保留 Failure/Success；原机器人绑定、改变 profile、权限/符号链接拒绝；五个实际 child 只检查四个最近来源且完成任务拒绝新查询；实际取消保留 Cancelled 并拒绝重新打开任务。

新增两个真实 host-clock Worker 测试：来源删除→损坏→完整原恢复，每次独立查询且原查询计费保持；两个独立合法任务的 World child 替换必须被原 Context 排除，并被原 session close 拒绝。第十二检查点的实际 Context 冷文件测试升级为包含一个已核验原回执，原 query 文件、digest 与源文件完整字节逐一核对。文件冲突、断管、活动控制停止及既有 Memory 故障测试保持。

测试夹具修复了并行临时路径缺少线程标识和断言展开时删除仍在写入的目录/锁中断言引发二次失败的问题；清理先回收自己的 Worker，再删除自己的目录，保留原断言及原生产拒绝。没有放宽生产期限、来源核验或验收条件。

macOS 项目内固定源码执行 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy、全目标 test 七阶段，全部退出 0。**2,100 项测试 / 56 组，0 失败、0 忽略**；新增九项行为测试，并升级原实际 Context 回执测试。实际 ONNX Runtime 与公共回放入口配置保持；13-crate 架构元数据检查单独通过。

固定源码共 1,096 项完整输入，资格期间逐 SHA 保持不变；当前与固定源码的 711 项编译输入集合逐 SHA 一致，七份阶段日志摘要一致。本批修改十项编译输入，含两个既有模块内的普通实现/测试新文件；Cargo、依赖声明、schema 和 private frame 1.43 未变，WorldEpisodeArchive v1 未变。最终说明补入后再次核对所有编译输入。见[资格记录](../tmp/context-receipt-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/context-receipt-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/context-receipt-qualification-2026-10-08/test.log)、[架构检查](../tmp/context-receipt-qualification-2026-10-08/architecture.log)和[检查点摘要](../tmp/context-receipt-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`abe53487f0e53dfdf41dbf6a9d115c633af7767b171d2f3e756654fdb7c5af17`。

原日志的 `context_receipt_current` 确认实际 child、删除/损坏/原恢复及五次原查询计费；`context_receipt_foreign` 确认两个独立合法 child、异任务文件被排除且原 close 拒绝；`context_capture_live` 确认当前实际回执来源 verified=1、missing=0、两个查询文件冷重开。文件冲突、活动动作受控停止、断管及 Memory 损坏/权限失败的实际 Worker 原标记再次通过。全部为 provider=none 的固定刺激，不是实际模型使用证明。

## 尚未完成

这是最近 Context 历史回执窗口。通用 World MemoryRecord/conditions 提取、跨任务来源仓库与索引、最新仓库/retention 复查、生产有界非控制 IO、模型工具接入、provider token 预算与必要续接、实际跨任务模型使用仍未验收。source checksum 不等于认证，当前仿真数据不等于硬件/真实相机/训练/跨机体证据。此前检查点中的结果保留为其固定源码历史验收，本批新增状态以本记录为准。
