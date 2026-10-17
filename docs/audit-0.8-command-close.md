# 0.8 有限命令 producer 的关闭记录

日期：2026-10-06。沿用既有 protocol/worker 记录边界，增加普通协议实现文件，没有新目录、crate、依赖或依赖方向。

接收线程使用独立容量 1 的非阻塞报告通道，保留原输入 producer 数量、原单调结束时间及 EOF / InputLimit / RejectedInput / ReadFailure。最后一项拒绝或上限帧先报告原数量再投递，未被消费者保存的帧仍计入 producer 数量；EOF 报告先于原输入 sender 退出。输入通道仍容量 1，最多 64 项 / 每项 1536 字节，预算不续期。达到输入上限不代表观察到了底层 stdin EOF。

本地会话退出后，仅在原动作不再活动且所有已知物理子步骤已捕获时，独占保存 command-close.pb。关闭记录保存原 root scope、已分配的命令记录数量/输入数量、原关闭时间及可选 ingress 报告。只做 try_recv，绝不等待仍停在 stdin 的读线程；未见报告时明确记录 None。原错误优先保留，关闭保存的次要错误不替换原执行/IO 原因；原结果为 Ok 时，关闭保存失败使本地退出失败。活动或未捕获动作不会获得关闭记录。

公共 TaskCommandCloseRecord 独立校验原 scope、版本、规范编码、摘要、2048 字节上限、时钟/时间和有限数量；Unix 发布独占写入、同步、关闭、重开比较原字节。require_closed_history 必须观察到 ingress 终止，且 producer 输入数量等于原记录输入数量，全部记录满足原历史规则，没有结束之后的接收、关闭之后的记录、尚无处置的输入或尚未结束的本地输出。缺少、超额、未投递帧和开放状态拒绝。失败写入、拒绝或上限终止仍可形成完整的有限 producer 历史，绝不改写为任务/物理成功或远端送达。

四项公共行为测试验证原数量、原因/时间重开、未知/未记录/开放/晚到输入与输出、畸形/损坏/外域/重复字段、有限数量、独占碰撞。两项新增实际子进程测试验证 EOF、解析拒绝、64 输入上限、无动作及关闭文件冲突保留原文件并退出失败；原 14 项会话回归保留，现 16 项通过。上限测试最初使用 63 次 state，超过原 48 查询预算，原失败日志保留 /tmp/kinetra-command-close-session-tests.log；修正为原预算内 48 查询 + 15 模型预留，未改任何运行时预算。测试不是云端模型请求。定向严格检查通过；新增负向夹具超过 100 行曾导致 clippy 拒绝，已按关闭状态/编码容量自然拆分，原 /tmp/kinetra-command-close-clippy-4.log 保留。

固定 980 项原文件的副本完成 macOS fmt、全工作区 all-targets check、严格 clippy；全工作区 all-targets 测试范围分阶段完成，共 1,888 项 / 45 组，零失败、零忽略，原 91 个 native 标识在组合完整日志中各出现一次。首次 cargo test 运行完成 42 组 / 1,837 项后，资格驱动脚本的 1200 秒总时限杀死 Cargo 并退出；确认没有测试进程存活后，保留原日志与摘要，在同一固定输入上只补跑未到达的 joint_native_owner、learning_session、supervised_sim 三个 Cargo 测试目标（7+5+39 项），全部通过。原 Cargo 命令的总时限退出不称为单次全量成功；其他五项构建/检查日志沿用真实原成功结果，完整覆盖为原 42 组加后三组，未重跑已完成组。Cargo 清单与 Rust 集成测试目标集合和前次资格一致，已核对完整目标顺序。brain_session.rs 现 816 行，审视仍为原有限本地会话生命周期；新关闭格式约 540 行含测试，单一有界对象读写验证职责。旧单项和历史格式未改变。

此处是有限命令 producer 关闭及原数量来源，尚不认证生产者或证明所有底层 stdin 字节都被读取。输入上限、解析失败、不可观察结束及未投递帧有明确区别。模型/任务转换/原物理子档案的完整公共组合重开、认证、全部 admission/tick 异常捕获、真实模型自主恢复、Memory、实机、感知和学习仍待完成，愿景 goal 保持活动。

Linux 在 macOS 全范围完成后，使用同一固定源码与原固定镜像及离线依赖，完整 protocol all-targets 207 项 / 11 组、实际 Brain 会话 16 项 / 1 组通过；四项新增公共关闭行为及两项新增退出行为双平台通过。此范围不称为 Linux 新全工作区资格。628 项 crate/Cargo/资源输入与当前工作区一致，冻结原文件全程一致，专用容器已停止、移除并独立确认不存在。

独立复核为 `/tmp/kinetra-command-close-independent-verification.json`，macOS 分阶段资格为 `/tmp/kinetra-command-close-qualification.json`，Linux 定向资格为 `/tmp/kinetra-command-close-linux-qualification.json`。原 macOS 42 组日志 `/tmp/kinetra-command-close-test.log` 及复制、驱动脚本与各检查日志保留于 `/tmp/kinetra-command-close-mac-initial-logs`；剩余目标日志 `/tmp/kinetra-command-close-resumed-targets.log`，明确标记分阶段的完整日志 `/tmp/kinetra-command-close-test-complete.log`。完整组合日志 SHA-256 为 `c7c0d540aff843e1c8be52c6e95c434f14d205d410d5ab5a205bc783ee296b5d`；Linux protocol 为 `795117dfe50faa10464d39a094e200d74e181b028e88f8a82cd5731d510c146f`，Linux 会话为 `c7fc32fd8bd84cf26ee27bf02b145e7041d3492c3cdd3be50efd9b7db06a323f`。原 42 组、补跑日志及定向错误夹具的原摘要均独立核对。

后续[最终会话组件关联](audit-0.8-session-component-binding.md)增加原命令关闭、起点、最终任务/世界前缀和按序物理子档案的逐字节关联；完整公共因果重开仍待完成。
