# 0.11 第十四检查点：World 历史经验提取

本批在已批准既有 Runtime/Agent 模块中加入 World 专用 Memory 来源投影，不新增 crate、依赖、架构边、供应商或协议版本。它是非控制历史提取接口，不持有设备、执行许可或恢复后的任务所有者。

## 原来源与条件

可信调用方独立提供原任务关联、完整原文件摘要、runtime/generation、Episode/execution、原记录时间、设备标识、机体/Skill 条件及物理/World 配置。Agent 完整解码 WorldEpisodeArchive v1 并核对关联，Runtime 联合回放 World 来源和物理执行；单有摘要或模型文字不能成为核验事实。普通 planar 读取器继续拒绝 World 文件，native/model/visual/joint 专用流不得绕过其专用核验。

成功、失败与取消保留各自历史分类，安全停止不能提升为目标成功。有限确定性正文保留 execution、Skill revision、entity/scene 和历史性质；记录不能修改正文或条件来取得 Verified。条件中的机体版本来自显式 Sim 配置，不能从文件推导真实硬件机体版本。来源投影为时点核验，查询方仍需复查当前来源、仓库和保存期限。

## 实际行为验证

六项行为测试使用实际独立 Sim 动作及完整原 World/物理归档：成功经验保存成 MemoryArchive，关闭文件后冷重开，独立任务 B 从历史索引检索任务 A 的经验，同时独立读取 B 当前机器人/World；B 未取得 A 的进度或执行权。失败和取消不提升为成功；错误摘要、版本、设备、Skill/profile 拒绝；模型改写正文及不同机体条件被排除；两个独立合法 World 来源即使重新封装并重新计算摘要，仍不能将外国来源拼接到原物理执行。

Memory 保存期限使用独立现实时间，仿真观察保持原仿真时间，两者不能混用。测试是纯历史索引和公共适配器行为，不是带原任务查询计费的模型工具调用，也不证明模型实际使用经验。

## 工程资格

macOS 固定源码的构建、公共回放入口构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 七阶段全部退出 0；**2,106 项测试 / 56 组，0 失败、0 忽略**。新增六项行为测试；13-crate 架构元数据检查通过。固定完整输入 1100 项；当前 714 项编译输入与固定源码逐 SHA 一致，阶段日志逐 SHA 一致。本批修改 12 项编译输入，含三个既有模块内实现/测试新文件。Cargo、依赖、schema、private frame 1.43 与 WorldEpisodeArchive v1 未变。

见[资格记录](../tmp/world-memory-qualification-repaired-2026-10-08/qualification.json)、[独立核对](../tmp/world-memory-qualification-repaired-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/world-memory-qualification-repaired-2026-10-08/test.log)和[检查点摘要](../tmp/world-memory-qualification-repaired-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`bec67e153d014fb1baa5af40cc1e65646c8d13f3f64714a00d1507373cd67d1d`。此前严格检查发现测试辅助函数过长/大值参数，修正后重新固定源码完成全资格；失败尝试原日志保留，不计为通过。

实际 World Memory 标记确认完整原 World/物理回放、Memory 文件关闭后冷重开、独立任务 B 当前状态读取、历史性质及未恢复执行。此前 Context 删除/损坏/替换、断管、活动控制停止和 Memory IO 故障原标记再次通过。

## 尚未完成

生产机体配置和 World Memory 自动发布、跨任务来源仓库与当前来源/retention 复查、有界非控制 IO、模型查询路由、provider token 预算及必要续接、实际跨任务模型使用仍未验收。本批 provider=none，不能作为硬件、真实相机、训练、跨机体泛化或完整愿景完成证据。
