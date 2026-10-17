# 0.11 第十七检查点：实际会话结束后的自动 World 经验导出

新增显式本地 Worker 选项 `--export-sim-experience`，要求操作者同时指定 `--context-robot` 和不存在的绝对 `--evidence-directory`。缺省不创建 Memory。用法：

```text
kinetra-worker --brain-sim-session --context-robot 0000000000000000000000000000004d --evidence-directory ABS_NEW_DIR --export-sim-experience
```

按原协议发送 record、state、invoke、stop。原会话结束并成功保存/核验 session-close 后自动导出原有限子执行经验到同目录 memory.archive。导出发生在原动作循环结束后的普通记录阶段，不是控制 tick 或模型查询；采用已有平台单写者、独占新仓库、sync 与原子发布，并冷重读完整发布验证。没有动作时只发布显式空经验仓库，不宣称已有经验。

可信机器人作用域在原子执行前绑定，reference 从独立保留的原 Episode/execution/digest/time 生成。导出每个原 child（最多原 motion 上限），重新核对当前完整字节、独立 Sim profile、runtime/generation，联合重放 World/物理来源，确定性生成 Experience Record；MemoryId 取原 execution identity，创建时间保留原观察域；正文明确 Historical，不恢复旧 owner、进度或许可。使用显式固定本地 Sim body revision=1 和原 Skill revision，不能作为硬件机体版本声明。保存期限来自本机 civil clock（realtime domain 1），有限一天，不用仿真时间续期。

本批是会话自己的只创建导出，不迁移/覆盖共享仓库。已有仓库、损坏来源或未核验关闭均拒绝。发布失败保持具名原错误并使 Worker 非成功退出，物理事实与 Memory 保存结果分开。sync/内核阻塞不能强行取消；此结束阶段没有 100ms 生产查询服务或硬实时声称，后续生产自动发布应接入既有有界非控制服务。

## 行为证据

实际 host-clock Worker 选项运行、原 World child、停止、原 session-close、自动 Memory 文件关闭后冷重读，原来源完整 digest 一致。实际场景变化失败仍为 VerifiedFailure；活动动作被 stop 取消后导出 Cancelled。已有 memory.archive 保持原字节并非成功退出；实际源文件破坏后原 close/导出拒绝、无 Memory 成功文件；缺少机器人/目录配置在运行前拒绝。额外实际 Sim 测试核对没有原 close 时不得导出。

## 工程资格

macOS 固定源码七阶段构建、公共回放构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 全部退出 0。**2,118 项测试 / 56 组，0 失败、0 忽略**，新增六项行为测试；13-crate 架构元数据检查通过。固定完整输入 1104 项，当前 715 项编译输入与固定源码逐 SHA 一致，七阶段原日志逐 SHA 一致。本批修改六项编译输入，含一个既有 Evidence 模块内普通实现新文件；未增加 crate、依赖、架构边或协议版本。

[资格记录](../tmp/world-memory-export-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/world-memory-export-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/world-memory-export-qualification-2026-10-08/test.log)、[检查点摘要](../tmp/world-memory-export-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`80194d7422a45aba67d700344bd8db6cdd86c34859487137d5788835b5ecddfc`。原 world_memory_auto_export 标记证明实际 Worker 自动导出与冷重读、原 World child/session-close/digest 关联和历史性质。失败/取消、拒绝覆盖、源破坏关闭拒绝及配置拒绝分别为实际进程测试；无原关闭拒绝为实际 Sim 测试。此前查询期限、来源重读、历史跨任务索引及 Context/Memory 实际故障标记再次通过。

## 尚未完成

这是显式仿真会话结束后的自动经验导出，不是共享跨任务仓库自动更新、在线查询、模型实际检索/使用、生产有界发布、来源认证、硬件或相机证明。原 Experience 分类是各子执行结果，不代表父任务目标成功。整体愿景继续实施，provider=none。
