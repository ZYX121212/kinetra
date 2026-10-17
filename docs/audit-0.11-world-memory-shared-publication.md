# 0.11 第十八检查点：独立实际任务追加同一显式经验仓库

在已有 Worker 结束阶段导出增加 `--memory-repository ABS_CANONICAL_PRIVATE_DIR`。必须同时指定原 `--export-sim-experience`、机器人作用域和独立新 evidence 目录。共享目录由操作者创建为私有 0700、指定规范绝对路径；不创建默认目录。示例：

```text
kinetra-worker --brain-sim-session --context-robot 0000000000000000000000000000004d --evidence-directory ABS_NEW_EVIDENCE --export-sim-experience --memory-repository ABS_CANONICAL_PRIVATE_DIR
```

保留原 session-close/原来源重读及独立 World/物理重放前提。只有 archive 确实不存在才在显式目标创建新仓库；已有归档严格打开、核对作用域/格式/权限并取得唯一写者。MemoryIndex 从完整当前 snapshot 重建，保留旧 records/revision、原来源/时间/retention/corrections 和 tombstones，仅追加本次原 execution identity 的经验。新 snapshot 使用原已发布 generation 做 compare-and-set，并完成同步、原子发布与冷重读；无新 child 时已有仓库不增加 generation。原 keeper lock 保持到完整结束，不能以超时/重试抢占。

缺源/损坏、容量或 ID 冲突、旧版本、作用域不符和活跃写者均保持具名错误，不把损坏旧仓库默认为空，不覆盖已有条目或清除墓碑。错误导致 Memory 发布非成功，原物理结果仍独立存在。归档检查使用 symlink_metadata，符号链接不作为 absent 路径；平台已有私有路径规则仍有效。参数总量使用上限加 sentinel 检查，超长输入整体拒绝，避免新增选项后尾部静默丢弃。

## 实际行为证据

五项新公开实际进程测试：两个独立 Worker/Task 的实际 World child 自动追加同一仓库，旧条目完整相等、generation 递增、两任务身份不同、两份原 source digest 各自存在；可信写者先发布删除墓碑，随后实际新任务追加仍保留墓碑且不复活旧条目；实际损坏与不同机器人仓库保持完整原字节并拒绝；原 writer lock 活跃时新任务拒绝、原 writer 和归档有效；相对路径/缺少 export/超长配置在启动前拒绝。

原 source 文件保留在独立 evidence 目录，本批不会隐式搬迁/删除；共享归档包含受限来源引用而非任意模型路径。source checksum 不是认证，旧来源当前可用性和事实投影仍须在查询时独立复查。

## 工程资格

macOS 固定源码七阶段构建、公共回放构建、协议生成、fmt、全目标 check、严格 Clippy、全目标 test 全部退出 0。**2,123 项测试 / 56 组，0 失败、0 忽略**，新增五项行为测试；13-crate 架构元数据检查通过。固定完整输入 1105 项，当前 715 项编译输入与固定源码逐 SHA 一致，七阶段原日志逐 SHA 一致。本批修改三个既有编译文件，未增加 crate、普通实现文件、依赖、架构边或协议版本。

[资格记录](../tmp/world-memory-shared-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/world-memory-shared-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/world-memory-shared-qualification-2026-10-08/test.log)、[检查点摘要](../tmp/world-memory-shared-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`ce848fe1fb6dd7fe6b3c72080472b33fb457d250da9623d00df35df51dd4afcd`。原 world_memory_shared 标记证明两个实际 Worker/原 child/独立 Task、旧 records 原样保留、generation 前进与完整原来源；墓碑保留、损坏/外国 scope 保留、唯一写者拒绝和参数拒绝分别为实际进程测试。此前导出成功/失败/取消、查询期限、来源重读及 Context/Memory 故障原标记再次通过。

## 尚未完成

这是会话结束后显式共享经验追加，仍使用非控制结束阶段的普通同步记录；不是在线生产有界发布、完整来源仓库登记、实际模型查询/跨任务模型使用。模型工具、当前仓库/来源/retention 的联合重读、源关联可信持久目录和 provider 预算/续接继续实施。provider=none，物理仿真 child 成功不等于父任务完成或完整愿景完成。
