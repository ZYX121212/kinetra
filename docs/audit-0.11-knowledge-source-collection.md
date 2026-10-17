# 0.11 第五十五检查点：有界 Knowledge 来源回收

完整愿景未完成。本轮在已认可的可信 Memory 管理模块中增加显式 Knowledge 来源回收，不改变模型工具、实时控制、crate、第三方依赖或 Kinetra 依赖边。先清除到期正文和发布墓碑，再由操作者明确请求回收其过期来源；此操作不是自动删除原 Episode。

```text
--memory-collect-expired-knowledge-sources ABS_REPOSITORY PRINCIPAL32 ROBOT32 EXPECTED_GENERATION
```

## 删除条件与边界

只识别独立 KNOWSRC1 Knowledge archive，检查完整 canonical 结构、whole-file digest 与准确来源文件名、原 user/robot scope、原有限 realtime retention，以及对应持久墓碑的 ID/更高 revision 和可比较删除时间。任何当前记录的同 ID 或任一 source digest 引用都阻止回收，未验证/已过期的当前引用也不被忽略。未到期来源、无墓碑的孤立来源、TaskDeclaration、TaskProgress、World、Episode 与未知格式均不删除。时间不确定时不删除相关候选；对墓碑候选的异时钟或回拨明确拒绝整次预检。

目录扫描沿用既有最大来源目录条目数 6,146，上限外拒绝；未知 Task 格式只读八字节 magic，Knowledge 每份最多 64 KiB。每份完整内容检查后只保留有界元数据，不将全部来源正文堆入内存。全部候选先校验，再按完整文件名顺序每次最多 unlink 一份；调用者可再次显式请求下一份。不是多文件原子删除，也不回收墓碑身份名额。同一 generation 是 Memory snapshot 的版本，不是来源目录版本；新的显式调用可以回收下一份候选，只有零候选返回零变更。此管理入口没有网络自动重试或每次调用的幂等令牌，不能把重复命令当作重放同一请求。

## 一致性、崩溃与证据

仅 open 既有 canonical/private 仓库，核对显式 scope、expected generation、sole-writer lock 和当前 snapshot。源文件须 owner-only 0600、单链接、同 owner；打开前后核对设备/inode/长度/mtime/ctime、完整 bytes 与 digest，发布前复查全部 Knowledge 候选。时钟再次检查，当前 Memory archive 不改 generation、正文、墓碑或 bytes。沿用 std-only 仓库的可信目录假设，不声称能防御恶意同用户并发改名。

unlink 前独占写入固定 `.memory.knowledge-gc.pending`，保存原检查时间/causal ID、原 archive SHA/generation、候选 source digest/ID/revision/长度，sync 文件与目录。此时 removed_sources=0，只是意图，不是完成。确认源、意图文件身份、时钟、墓碑/引用和仓库仍相同后，unlink 一份并同步目录；确认源已不存在、仓库未变，再清理意图并同步。完成回执才报告 removed_sources=1 和实际长度。

失败时不将已 unlink 的文件假称回滚；后 unlink 同步失败明确报告 durability unknown，保留待完成记录。残留 GC intent 或原 `.memory.pending` 一律拒绝新回收，不覆盖或自动接管；进程崩溃还可能留下既有 writer lock。须按原仓库契约先确认写者已退出，再由操作者审阅待完成意图和实际文件状态。未实现自动恢复，不能将 orphan 当作成功。无待完成操作且无候选时返回零回收，不改 archive。

## 验收范围

六项实际管理进程测试覆盖：活跃引用保护、准确墓碑/原 expiry、逐次单文件回收与清空后零变更、current archive 字节不变、原 Task 来源与非 Knowledge 文件后缀保护、同 ID 不复活；任意当前条目引用保护、未到期已删除来源与无墓碑孤立文件保留；后续候选损坏、0644 权限、硬链接、pending intent/archive、旧 generation、异 scope、活跃写者、不可比较时钟与过大目录均在删除前拒绝。物理格式哨兵是明确合成的后缀保护样本，不冒充真实物理 Episode。

另一个真实子进程测试直接验证生产 Intent helper 的持久机制：在准备后和合成 unlink 后分别 kill/reap 子进程，确认固定意图留存、重新创建/重试拒绝且原内容不覆盖。这是实际 helper 崩溃证据，不冒充完整生产 collector 的全部 IO 失败注入或自动恢复验收。

初次子进程测试的全名错误包含 crate 前缀，未进入 helper；初次未到期删除 fixture 使用非 canonical Task root，原入口准确拒绝。修正测试调用，未放宽生产检查。所有来源和陈述均为合成 fixture，provider=none，无运动或新 API。

第二轮完整固定源码七阶段全部通过：Worker/Supervisor 构建、archive example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings、workspace 全目标测试。2,282 tests / 58 groups，零失败/ignored；13 crate 架构检查通过。777 编译输入、1,205 个全冻结输入，相对第五十四检查点修改七个既有编译文件、增加两个既有模块内普通文件，无 Cargo 依赖或协议边变化。第一轮失败与三次同限制单项复核单独留存，Root Cause 未确认，不以第二轮通过改写首次失败。

17 个独立重放/核验脚本全部通过。新增来源回收独立检查 73 份原文件：两个完整 Knowledge archive 原 TaskDeclaration、完整初次前缀、原 retention、墓碑 revision 3、两次单文件回收回执的准确 whole-file digest/长度/修订、原 archive generation 4/SHA 不变、非 Knowledge Task 来源和合成物理格式哨兵保留。原 first/second/reader 的三个完整 Worker 记录分别只读重放成功，均 physical_children=0、goal=false；没有把无运动或停止当作目标完成。实际管理入口的清空后零回收和同 ID Duplicate 拒绝通过，全部原证据文件 SHA 不变。

既有两个真实 DeepSeek Knowledge 任务的四条原模型/Memory/Context/planning/physical 重放及六项原查询故障拒绝，以第二轮构建再次通过。原进度真实任务、旧容量失败、旧格式/窗口与到期清除证据也通过串行复核。所有重放零 API、无新执行；本轮没有新增真实模型任务。

最终验收目录：`tmp/knowledge-source-collection-qualification-2026-10-15-r2/`，以 `qualification.json`、`collection-verification.json`、`independent-verification.json` 和 `checkpoint-summary.json` 为准。原失败目录及单项复核日志保留，编译输入和三个核验二进制 SHA 在最终文档更新后再次检查一致。长期身份容量、World/Task/物理来源保留回收、孤立来源处置、自动崩溃恢复、学习、真实感知与实机仍待完成。


首轮完整资格中，一个既有视觉反篡改 fixture 的原生发布返回 WorldCandidate(Deadline)，其原两秒期限未放宽。原失败完整日志保存在 `tmp/knowledge-source-collection-qualification-2026-10-15/`；同一固定源码与限制下三次单项复核通过，但根因未确认。第二轮完整资格使用新目录重新冻结并执行全部七阶段，不把单项通过替代全仓验收。
