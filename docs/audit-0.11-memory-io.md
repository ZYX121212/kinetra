# 0.11 Memory 有界非控制存储服务

日期：2026-10-08。承接已认可的 [0.11 方案](proposal-0.11-context-memory.md)、[单写者原子发布](audit-0.11-memory-publication.md)与[原 Episode 来源核验](audit-0.11-memory-source.md)。本检查点提供有界文件服务及真实仿真停止组合证据，尚未完成 ContextPacket、48 次查询入口、真实跨任务模型使用或阶段 B。

## 线程、容量与时间

platform 在既有 process/recording 内增加普通内部文件，提供 MemoryIoService、MemoryIoTask、MemoryIoBudget 及封闭操作/结果。它仍只依赖 core/protocol 与既有依赖，不承载索引、相关性排序、来源事实投影、认证、模型或设备。core/runtime/Agent 不获得平台或文件依赖，没有新 crate、第三方库或依赖边。

只有一个普通专用线程拥有 MemoryArchiveStore，开仓、文件读写、同步、原子发布及锁清理都在该线程进行。两个既有有界 SPSC lane 各预分配 8 槽；客户端总共也只有 8 个 credit，覆盖排队、正在执行、待交付及客户端保留的完整结果，启动请求亦占一个。客户端不可 clone；try_submit/try_poll 不等待、不做文件 IO，每次 poll 最多处理 8 个消息。客户端释放数据或拒绝请求时仍可能执行普通内存管理；这是非控制任务接口，不宣称无分配的硬实时 API。大型完成消息在工作线程分配，再移动至调用者，不在 poll 内分配完成对象。

MemoryIoBudget 保留原 TaskIdentity、可信入口提供的原任务时钟 requested_at、原 deadline 约束，以及独立本机 Instant 起止。只取原任务剩余时间与 100 ms 的较小值，拒绝零余量、不同 epoch 或早于声明的时间；复制/排队不刷新期限。请求 ID 由一次 OS 熵产生的非零服务身份及严格递增序号组成；拒绝外来/已消费 ID，序号不回绕，没有 PID/时间戳回退。完成回执保留实际工作线程完成和调用者交付的本机单调时刻。Instant 不会被写成旧 simulation/monotonic 源观察，也不被转成当前物体位置。

100 ms 是调用者可观察的等待上限及阶段准入限制，不保证文件系统/内核调用一定在 100 ms 返回。调用者可在到期时立即看到 ReadExpired 或 MutationPending；被阻塞的 IO 仍占原 credit，不能因观察超时释放槽位、重启另一个写者或自动重试。单线程和固定 credit 保证故障不会制造无限线程、请求或结果积压。没有接入 actuator/control/Stop 路径。

## 读、写与晚到结果

开仓与显式创建是第一个可追踪请求，spawn 成功不表示已加载。不存在、损坏、错误作用域/权限或崩溃锁保持明确错误，不变成空仓库；一次失败后该服务的后续请求返回 NotReady，不偷偷重新开仓。Create 只由操作者显式选择，返回真实 publication commit；没有默认用户目录。

每次 Load 重新检查当前文件内容/身份并核对原已发布 generation/digest。到期的读取无论在工作线程完成时还是调用者稍后 poll 时，都不会交付 bytes/snapshot；实际错误仍保留具体原因，回执同时显示是否超预算。它不会刷新原历史字段或把未完成加载伪装成零经验。

Publish 继续使用原 expected_generation、范围、摘要、单写者锁及原子 rename 契约，并在文件同步前、rename 前再次检查原期限/关闭信号。rename 前失效返回明确 Expired/Cancelled，旧完整版本保留；到期之前调用者只看到 MutationPending，不能提前推测 Uncommitted。rename 后仍完成实际同步：若最终成功，晚到回执保留实际 Committed，但 within_budget 为 false，不成为原任务的可用上下文或执行授权；同步失败仍保留原 DurabilityUnknown 与写者毒化。实际 OS IO 错误不会仅因其错误码是 TimedOut/Interrupted 就被误标为本地预算门禁，门禁错误通过内部具名类型区分。

close/Drop 只设置关闭标志，不在调用者线程同步、删锁或 join。工作线程在 IO 能返回后关闭；try_join 仅收集已确认结束的线程。panic 是具名且持续的失败，丢失工作线程而未确认的写入/登记返回 MutationUnknown，不能制造成功或确认未写入。不能强行终止内核阻塞，不能仅因超时自行抢占遗留锁。

## 原来源重取与登记

操作者固定仓库 scope，源路径只在私有平台配置中存在。Source 操作只提交完整原引用，从可信登记中匹配，不接收模型指定的路径/用户/机器人。目录/名字大小有上限，名字拒绝父目录遍历；实际 canonical/private-owner/普通单链接文件检查复用既有路径契约，保持可信祖先和非恶意同用户的前提，不宣称防御全部 TOCTOU 攻击。

每次 Source 重新打开原文件、检查实际 size、分块读取及 SHA-256，核对独立登记的完整摘要与读前/读后路径身份，不缓存“来源仍存在”。单文件最多 16 MiB，唯一工作线程复用 64 KiB 缓冲区；最多 8 个在途数据结果，因此数据/工作有明确上限，原传感器 bulk 仍是 Episode 内的句柄，不扩张一般状态快照。缺失/未登记、摘要变化、超大与不安全文件分别给具名错误。所得 bytes/reference 尚须 Agent/runtime 独立解码、回放和事实投影，摘要不是来源认证，也不证明之后仍可用。

可信记录入口可显式 RegisterSource/ForgetSource，固定最多 256×8 = 2,048 个不同原引用，覆盖仓库最大引用数量。重复登记、外来 scope 与满表拒绝；移除登记可回收槽位，但不删除/改写独立原物理文件，也不纠正原事实。登记只是操作者关联，不能当作来源核验或已学习。模型只读查询尚未接入，模型不能调用登记/保存接口。

## 行为证据

新增 13 项平台服务测试，用真实私有目录/文件、真实线程和冷重开验证：

- 已发布 snapshot 的开仓、因果 ID/原任务/时间绑定、新 generation 保存、重载与实际关闭后冷重开；显式创建拒绝已有文件。
- 8 个 credit 包含启动；特定工作线程 gate 被确认阻塞后，第 9 次提交拒绝并返回原操作。超时后 8 个 credit 仍占用，原线程未结束；释放该 gate 后才逐项完成/回收。
- rename 前受控延迟导致到期，旧字节保持完整，pending 槽清理；rename 后受控延迟保留锁，禁止第二写者，最终返回实际晚到 durable commit，旧 expected revision 拒绝。
- 读取早完成但调用者晚 poll 时，数据仍拒绝；被消费/外来 ID 拒绝，原短任务余量与跨 epoch 时间核对。
- 损坏/不存在的开仓文件明确失败，后续不重开/不覆盖为健康空仓库；关闭和 Drop 不 join 被 gate 阻塞的线程、不删除它的锁。
- 受控真实线程 panic 分别导致 Closed/MutationUnknown，join 失败不会下一次变成正常成功。
- 使用此前实际保存来源的同字节私有副本，重新取得完整原 bytes/reference；实际覆盖、删除与符号链接被拒绝，外部目标字节不改写。
- 显式登记、重复拒绝、实际稀疏超大文件拒绝，以及恰好 2,048 个登记/第 2,049 个拒绝、显式移除回收、独立原文件不删除。

工作线程 gate/受控 panic 仅在私有实现测试使用，公共配置不接受 hook。受控阻塞不是实际卡死的内核文件 IO，不能据此声称证明了全部文件系统故障或断电持久性。

新增一个 Worker 组合测试，实际运行原 host-clock 仿真进程及独立 Memory 文件线程，在动作期间分别破坏 Memory.archive 与将权限改为 0644。读取分别返回 Archive/UnsafePath；随后走原 stop 命令，实际结果 stationary/stopped 为 true，verified/task_completed 为 false，进程正常退出。独立重开原 World 物理子记录，以原生产者 world_source_count、原 Task 身份推导的已委托 frame/profile 和原 0.01 验收参数完成 World/停止因果核对，终止为 Cancelled；原 task root 字节未变化。故障文件未被覆盖为健康空仓库。

组合测试是固定刺激的真实进程/仿真与真实文件故障，模型/provider 为 none，不是实机、真实供应商调用或已部署的 brain-sim Memory 集成。它证明原停止行为可与存储服务独立组合，不替代 ContextPacket 的 memory_unavailable、自动决策策略或 B7/B9 全部门槛。该测试最初用普通 replay，因缺少独立 World 配置被拒绝；随后补全独立 World 源/生产者数量及委托验收配置后通过，没有缩减为只检查响应字符串。

## 工程资格

13 项服务专项和一项实际 Worker 组合专项通过；platform/Worker 全目标严格 Clippy 通过，13-crate 元数据检查通过。最终固定源码在 macOS 完成格式、全仓全目标 check、严格 Clippy 与全仓全目标 test，四项均退出 0；Worker/supervisor、公共回放入口构建及固定协议生成检查也均退出 0。**1,993 项测试 / 49 组，0 失败、0 忽略**。配置实际 ONNX Runtime 与公共回放入口，未以缺少原生库或忽略项替代验收。

独立核对当前 671 个 crate 源码/资源、Cargo 输入和架构检查工具，与受测固定源码完全一致；七阶段日志摘要一致，固定根目录 1,047 个清单文件在测试期间未变化。见[资格记录](../tmp/memory-io-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/memory-io-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/memory-io-qualification-2026-10-08/test.log)与[实际存储/停止组合摘要](../tmp/memory-io-qualification-2026-10-08/storage-stop-combination.json)。组合摘要只是精确日志/源码核对，不替代测试中原文件、生产者数量和独立配置的断言；测试临时文件在结束时清理，未声称长期保存原物理子记录。

上一个 1,979 项来源检查点的完整固定源码另行保留，随后更新测试副本，本轮测试期间未改写源码。此为 macOS portable workspace 资格，不增加 Linux、最低 Rust 版本或 excluded native workspaces 的执行资格。局部最初尚未创建测试文件时编译拒绝，随后修正测试 getter；静态检查修正完成消息/返回原请求的大对象布局、文档与函数职责。最后完整资格仅使用修正后的固定源码，未将这些局部失败计为通过。

职责审视：普通客户端/lifecycle 与有界队列、封闭 IO 数据类型、单线程文件执行各一个普通内部文件；平台测试约 794 行共享一个私有文件夹具，只有该服务的行为职责；Worker 组合夹具在既有 tests/fixtures 单独文件，旧入口只增加 module 声明。没有将控制、业务查询或模型塞进文件服务。

## 下一步

组合 Agent 只读 Memory 查询、原任务 48 次查询额度与有界 ContextPacket，把来源不可用/过期和当前观察冲突显式传递给决策；可信写入与模型只读路径分开。保存/查询/Context 引用还需版本化因果记录，再完成实际独立任务 A→B 模型使用、新观察纠错及供应商连续预算验收。当前服务回执未作为 Episode/模型请求 DTO 保存，不宣称完成这些门槛。整体愿景保持未完成。
