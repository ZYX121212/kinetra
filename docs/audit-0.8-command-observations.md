# 0.8 有界本地命令观察记录

日期：2026-10-06。沿用批准的既有 protocol / worker 记录边界，增加普通模块文件，没有新目录、crate、依赖或依赖方向。

公共 TaskCommandRecord / TaskCommandScope 提供有限原字节只读重开。每项包含独立 task/session/clock、记录序号、输入序号、原接收与记录时间，以及输入、拒绝、控制接受、原响应、本地写入准备/完成/失败阶段。输入最多 64 项，每项最多 1536 字节；记录最多 384 项，响应最多 16384 字节，封装最多 128 KiB。重开检查独立 scope、时间、版本、摘要、规范编码、重复字段与容量；摘要不构成认证或许可。Unix 发布独占写入、同步、关闭、有限重开并比较原字节，文件碰撞保留原文件。

记录化 worker 在成功建立原任务档案后保存已处理命令输入。畸形、EOF 半行、超长输入保留原有限字节与完整性标记。目标、异参、上下文、身份和容量拒绝保留对应原因。执行中输入先置入有界内存，待原动作停止与物理结果结算后才写记录，控制 tick 不等待磁盘。相同原调用每次输出保留原字节并引用首次输入，没有新执行或新观察时间。

响应先保存原内容与 LocalWritePrepared，实际 stdout 写入并 flush 成功后保存 LocalWriteCompleted；断管则尽力保存 LocalWriteFailed 并返回原 IO 原因。本地完成不代表远端确认或生产网络 delivery。保存失败停止新工作，不覆盖原档案或重新执行动作。

四项公共行为测试验证原数据与时间、独立 scope/损坏/歧义编码拒绝、时间和有限预算、独占发布。三项实际子进程测试验证目标/异参拒绝与重复输出、畸形/半行/超长输入、记录碰撞及真实关闭读取端的断管失败。定向严格 clippy 与 13 项 Brain 会话测试通过；初次 clippy 的过长测试和单字符模式问题已修正，原失败日志保留于 /tmp/kinetra-command-record-focused-clippy.log。

固定 976 项原文件的 macOS 副本完成 fmt、全工作区 all-targets check、严格 clippy、全工作区 all-targets test；macOS 与 Linux 各 1,876 项 / 45 组，零失败、零忽略。新增七项行为案例均通过，13 项 Brain 会话案例均通过，91 个原有 native 标识在各平台完整日志中各出现一次。Linux 使用原固定镜像和离线 native ONNX，614 项编译/资源输入全程一致；原入口、SDK、部署档案、回放和证据导出通过。两次专用容器均已移除并独立确认不存在。Linux 首次全量测试在原有两项公共视觉接口案例发生读取超时与 EOF：`native_visual_public_worker_uses_sdk_full_selection_exact_ack_and_truthful_receipt`、`native_visual_public_supervisor_rejects_delivered_receipt_faults`。首次完整日志与脚本、清单保留于 `/tmp/kinetra-command-record-linux-initial-logs`，其容器已移除。新增命令观察集成测试未在该失败运行到达。macOS 完整检查结束后，用同一固定输入重新构建并单独运行 Linux 全量测试及全部入口/导出；两个失败案例均通过，完整测试现通过。没有改动 Rust、放宽运行时截止时间或复用失败全量日志作为通过证明。构建负载影响时序仅为推断，根因仍未确定；首次失败不得隐藏。

这些是单项公共观察记录，尚无公共组合档案完整重开或 producer 认证。成功 record 初始化之前的失败、尚未处理的排队输入、终端生产者计数、部分查询失败，以及仍活动的 admission / tick 异常并未具备完整覆盖证明。后者不能在动作未独立结算时做档案 IO。纯桥接空尝试捕获与全部失败链仍需推进。重开不会恢复许可或动作。真实模型自主多步与可恢复失败、Memory、实机、感知及学习验收仍未完成，完整愿景 goal 保持活动。

独立复核：`/tmp/kinetra-command-record-independent-verification.json`；macOS 资格：`/tmp/kinetra-command-record-qualification.json`；Linux 输入清单：`/tmp/kinetra-command-record-qualified-linux-source-manifest.json`。完整日志 SHA-256：macOS `b14bc90d0fdaa4f1699af7f9ea00cd77af3919ac303dab1c678e475126110dea`，Linux `54c35332a5169eceeaf15138cb08b0975b751dc5844e6b8aa1379016c1575f09`。复核保留了首次失败日志 SHA-256；最终代码与固定资格编译输入一致，文档补录不改变实现。

既有 brain_session.rs 现为 755 行，已审视其单一有界本地会话生命周期；原调用键和公共格式分别在既有模块普通文件中，未增加目录或架构边界。

后续 [命令历史验收](audit-0.8-command-history.md) 增加独立计数、连续输入/记录、同域原时间、输出阶段及首次原响应的完整字节关联；单项校验有效的替换响应仍会被整段历史拒绝。它仍不构成 producer 认证、未读输入关闭证明或模型/任务/物理的完整组合重开。
