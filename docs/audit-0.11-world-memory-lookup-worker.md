# 0.11 第二十一检查点：有界普通来源核验线程

登记来源的完整文件读取、原 Task 关联和 World/物理联合回放由一个普通线程执行。既有 World 经验导出在实际原会话关闭后创建一个来源服务，保存每个原来源后通过服务重读核验，再提交经验 snapshot。原经验仍由既有独占 MemoryArchiveStore 发布；新线程不持有存储写者、Device、actuator、permit 或任务执行权限。既有 crate 和依赖方向不变。

## 有界查询组合

输入和输出各为容量八的同步有界通道，但排队、活动及未消费结果共用八个名额，不能分别累计为十六或更多。普通 task 端 submit/poll 只做有限数据和消息操作，不做文件 IO、历史回放、等待或活动线程 join；poll 最多排空八条消息。源码引用路径仍由独立原 digest 确定，scope 在入队前核对。

查询提交 Some(MemoryIoBudget) 必须来自原 Agent 预约的 within_query 组合。原 deadline 直接传入读取器，线程不能刷新等待期限。跨任务旧来源保留自己的原身份，不能被改为当前任务；当前任务/owner/task-clock/计费/最终交付仍由 Agent 保持和核对，文件线程不认证调用者。线程的 id 由原服务的局部 Arc 身份和单调 sequence 组成；没有可重用全局计数器，外国服务/已消费 id 拒绝。

到期活动请求返回 Expired 并继续占用名额，直到普通线程实际报告完成或实际终止。每个结果交付时再次检查原 wall deadline，即便线程早已完成、结果留在队列，也不能迟到交付。关闭拒绝新请求，未交付成功结果也拒绝；阻塞 IO 不会被强行取消、也不会触发替代线程。try_join 只收集已经实际结束的线程；实际 panic 持续报告 Worker，原读取只能报告 Closed，不能编造成功回执。Drop 请求关闭并脱离仍活动线程，没有等待或设备清理权限。

None 只用于已结束实际仿真会话的普通冷发布验证。该 cold_read 允许普通发布端等待，并非查询超时豁免或控制 API；不能由此声称持久发布已具有生产非阻塞期限。新服务不缓存旧来源可用性，每次重读完整当前三个原文件。

## 行为证据

新增六个行为测试使用独立实际 Sim 来源登记：普通线程正向回放、当前 World 删除/原样恢复；八个名额的活动阻塞、到期保持容量、实际结束后释放；真实 Agent 原查询预约和不同历史 Task，继承原 deadline，迟到拒绝且 query charge=1 / motions=0；外国服务 id/外国 robot scope/关闭中实际活动线程；已完成未交付结果到期/关闭拒绝；实际普通线程 panic 持续失败报告。阻塞/故障注入发生在普通读取回调，不伪装为物理设备。

## 工程资格

固定源码共 1,112 个输入，其中 719 个编译/架构输入；相对第二十检查点只有 4 个编译输入变化，含 1 个既有模块内普通实现文件。没有新增 crate、依赖或协议版本；固定输入和当前编译源码摘要一致。

macOS 配置实际 ONNX runtime 后，Worker 构建、回放 example 构建、协议一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。全仓 2,136 项测试 / 56 组全部通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。实际 panic 是专用普通线程故障行为测试，未导致测试失败，失败状态按原证据持续保留。

证据见[固定源码结果](../tmp/world-memory-lookup-worker-qualification-2026-10-08/qualification.json)、[独立摘要/行为标记验证](../tmp/world-memory-lookup-worker-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/world-memory-lookup-worker-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/world-memory-lookup-worker-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

这是普通来源事实线程及冷发布生产接入。完整最新 Memory 仓库/source/retention 联合复查、模型查询工具路由和最终交付、生产非阻塞持久发布、token/context 预算及真实跨任务模型验收仍未完成。没有文件 IO 可抢占、硬实时、实际模型、硬件或相机验收声明。provider=none，完整愿景仍在实施。
