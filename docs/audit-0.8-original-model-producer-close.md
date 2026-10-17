# 0.8 原模型记录生产端结束声明

日期：2026-10-06。新增 BrainCallJournal.close、BrainJournalClose、BrainJournalEnd 与 BrainJournalTail，在既有模型模块内实现；无新目录、crate、依赖、Cargo 目标或依赖方向。沿用协议模块已审查的 SHA-256 内容标识函数，计算规范化原 Frame 完整 UTF-8 字节的摘要，不新增密码学依赖。

生产端在每个对象完成独占创建、flush、文件/目录 sync 与独立重开字节核对后，才将它加入原顺序清单。清单容量为 Root 加至多 24 次尝试、每次至多 6 个对象，合计 145；不复制无限记录。进入实际写入前设置 publication_uncertain，只有完整发布成功才清除；异步取消、超时或失败留下的不确定写入不能被后来关闭包装为完整记录。请求已消耗但未保留、阶段缺失和总数不符也不能得到闭合声明。

close.json 是独占、不可覆盖的原 Frame，携带 caller 原结束分类、原 attempts、完整有序对象种类/attempt/时间/摘要清单。close 本身不计入被绑定对象，原 clock、scope、时间和记录格式沿用，不建立新预算、时钟或执行权限。关闭成功或关闭 IO 失败后都不允许继续；重复 close 保留第一次原文件。

只读验证要求独立选择原 close 和全部原对象，检查精确总数、完整字节摘要、顺序、scope、clock、时间、尝试连续性以及阶段状态机。正常回合可有动作绑定和原反馈；provider failure、调用前 abort、local rejection 必须终止历史。即使替换对象后重算对应摘要，非法阶段顺序也会被拒绝。

生产端结束与结果已知是不同事实。没有 Response、没有 Decision、待工具结果、已绑定但待反馈和反馈待确认分别保留 PendingProvider/PendingDecision/PendingTool/PendingBoundTool/PendingFeedback；不凭 close 推断 provider 未进入、执行未发生或任务成功。Root 后零次尝试亦能保留真实 producer end；缺失 close 的旧记录保持未验证，不补造结束声明。

Supervisor 在原 drive 结束后先请求 Worker 停止（错误时）、断开输入、检查 wait 或执行原有超时收尾，再写模型 close；模型 IO 不延迟原停止请求。初始化未返回 journal、Worker 收尾未知或写入不确定等路径不声称正常闭合。CallerReturned/CallerFailed 是 caller 报告，不是生产者认证或物理成功证明。

本接口证明已保留原对象的生产端范围和阶段状态，尚不独立证明每个原模型判断正确、消息续接、预算、状态来源、原 allowlist、取消来源、真实 provider 身份或物理反馈；这些必须联合各自验证器和原来源核对。被拒绝或不可记录的原内容不能由已保存对象推断出来。整个愿景仍需阶段 A–D 与自主学习验收，不能以记录闭合代替真实模型和硬件闭环。

验收：固定源码 /tmp/kinetra-journal-close-source 共 999 个文件；当前工作区 639 个编译/资源输入与该副本一致。macOS 单次 workspace/all-targets 完整测试 1,908 项、45 组，零失败、零跳过；Worker/Supervisor 与验收示例构建、fmt、check 和严格 Clippy 全部通过，原有 91 项原生运行标记各出现一次。

六项新增行为测试均在 Mac 与 Linux 通过，覆盖完整已反馈回合、缺失/额外/重排/替换对象、false closure、跨 clock、早于原对象的结束时间、替换后重算摘要仍拒绝非法阶段、关闭后禁止继续/重复关闭、实际 dropped pending invocation、待工具/待动作反馈/未确认结果、取消后的 local rejection、provider failure、原 pre-provider abort、零次尝试及独占关闭文件冲突。最后一组声明是原生产端已保留对象的精确范围，不是原私有内容或物理世界完整性证明。

同一固定源码、锁定 Linux 镜像 sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950、网络关闭：构建 Worker/Supervisor 后，protocol 全目标 207 项/11 组、模型模块全目标 51 项/1 组、真实 Worker brain_session 21 项/1 组，共 279 项/13 组，无失败或跳过。此处只声称所列范围，未验证 Linux 全工作区或 Linux Clippy。所属容器已停止、移除，并由独立查询确认不存在。

macOS 完整日志 /tmp/kinetra-journal-close-test.log 的 SHA-256 为 d574587973012bf2c9ed39c080ad17ca1ba74569b6d44f6775ff3a088f7039a5。独立验证报告 /tmp/kinetra-journal-close-independent-verification.json 的 SHA-256 为 03657b9e6f75db4f4744a333a4a3d784e54ab77fc0e1512fdf9ae796c3384554；报告核对六项 Mac 结果、所有原关键用例与标记、六项新 producer-close 用例、Linux 四项结果及源码哈希、当前编译输入和容器不存在。

初步编译因测试模块先声明而文件尚未创建失败，原 /tmp/kinetra-journal-close-focused.log 保留；第五项测试 102/100 行导致严格检查失败，原 focused-3.log 保留。创建测试文件并将关闭冲突测试归入同一写入不确定性测试后，最终 focused-4.log 严格检查通过，focused-tests-2.log 51 项通过；初步失败/初步四项新增用例结果没有替代本次完整固定源码资格。当前环境未配置 OpenAI/DeepSeek API key，未宣称真实模型调用、真实硬件或整个愿景已完成。
