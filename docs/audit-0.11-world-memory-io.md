# 0.11 第十五检查点：World Memory 来源的普通线程重读

本批沿用已批准平台文件服务，增加操作者显式 World 来源登记。来源格式是平台内部封闭类型，普通 Episode 保持原上限；World 使用完整来源+物理归档的独立上限。原任务身份、独立原摘要、来源作用域和文件位置仍来自可信配置，不接受模型路径。Task-only 引用和未知 World 版本拒绝登记。

文件打开、权限检查、分块读取、当前完整摘要与文件身份复查均在原普通文件线程，保留八个总信用、原任务剩余期限与独立 100ms 非续期等待。每次来源请求都重新读取文件，删除/篡改不能由旧缓存掩盖。系统调用不能强行中断，超时不释放未完成信用、不重启写者；晚完成读取不投递。平台只提供字节，World 事实核验仍在独立 Agent/Runtime 投影。

新增实际 Sim 测试：独立查询任务通过普通线程重读任务 A 完整 World 文件，核对原字节后联合回放并得到原历史成功；改变文件返回 SourceChanged，删除文件返回 SourceMissing，实际关闭并回收原线程，全部信用回收。另两项平台行为测试检查未知版本/Task-only 拒绝、普通 Episode 上限不扩大及 World 独立上限拒绝。稀疏超限文件仅证明 IO 边界，不是物理证据。

## 工程资格

macOS 固定源码七阶段构建、公共回放构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 全部退出 0。**2,109 项测试 / 56 组，0 失败、0 忽略**，新增三项行为测试；13-crate 架构元数据检查通过。固定完整输入 1101 项，当前 714 项编译输入与固定源码逐 SHA 一致，七阶段原日志逐 SHA 一致。本批仅修改四项既有编译文件，不新增 crate、实现文件、依赖、架构边或协议版本。

[资格记录](../tmp/world-memory-io-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/world-memory-io-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/world-memory-io-qualification-2026-10-08/test.log)、[检查点摘要](../tmp/world-memory-io-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`d0aff9ba2da413c769fc075fd37c1787cda9b144c040de62f3e8b07e3bb06d0c`。实际 world_memory_io 标记证明普通线程完整原字节重读及独立 World/物理回放、异任务读取、篡改/删除明确不可用、原线程关闭与信用回收；此前 Context/Memory 实际故障及独立任务历史 Memory 标记再次通过。

## 尚未完成

这是 World 完整原来源进入已有有界普通 IO 服务的接通。自动经验发布、实际跨任务查询编排、最新仓库与保存期限复查、完整查询总期限、模型工具、实际模型使用仍未验收；不能把源码字节服务当成完整查询链或硬件/相机/训练证据。本批 provider=none。
