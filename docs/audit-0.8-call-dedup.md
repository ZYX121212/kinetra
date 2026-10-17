# 0.8 原模型调用的有限重复提交处理

日期：2026-10-06。继续落实原 0.8 方案中的 task + response/call ID、不可变参数和 InvocationId 去重。沿用原自主仿真、证据捕获和 supervisor 模块；新 brain_calls.rs 是既有自主仿真模块内的普通实现文件，没有新目录、crate、依赖或依赖方向。

supervisor 的首次提交改为 invoke-once，把独立原任务/会话、原 response/call ID、六项已接受参数及原 worker InvocationId 一并传递。provider ID 只允许原适配器已允许的最多 256 个 ASCII graphic 字节，并编码为小写十六进制，避免空格或引号改变命令字段。原 64 条输入上限不变，单行有限上限由 128 扩至 1536 字节以容纳完整原 ID；这不是生产 socket、认证或新公共协议。

worker 在原任务/会话检查之后，以完整 response/call ID 找到原调用，再比较全部参数和 InvocationId。原调用最多 24 项，容量不续期；相同调用的已保存结果在新鲜度/新步骤/预算检查之前返回原字节，旧反馈时间、任务前缀和回执语义不被改为新观察。异参调用明确报告 call_conflict 和 executed=false，不改写原结果，不产生新动作。首次调用仍独立检查原 skill、revision、context、scene 和 state，再进入原目标/身份/能力/Authority/双 Safety。

记录化首次调用先保留有限内存槽位，再在原证据目录独占写入 call-N-request.txt，记录原 worker 时钟、原接收时间及完整 scope/key/参数，sync、关闭、有限重开并比较全部字节，成功后才进行动作。结算并保存原物理子档案和前缀后，同样保存 call-N-result.txt，才提交内存原结果并回应。记录失败退出且不重试、不覆盖、不重新驱动旧动作。未启用记录时仅为本次进程内有限去重。

执行中的完全相同重发只增加有限的待回复数，不新增物理身份、预算、动作或控制路径 IO；结算之后每条请求获得同一原结果。执行中的不同命令沿用原安全停止/结算/错误退出路径，不生成第二执行。独立 stop 与父进程失联路径仍保留。

新增私有 journal 行为验证完整参数及身份冲突、Pending 不允许重用、24 项上限、provider ID 边界和原结果不变。新增实际记录化子进程行为验证执行中重复、取得新状态后重复、目标完成后重复均返回原字节，只有原三次物理步骤；异参拒绝后仍可完成同一任务。另一实际子进程验证首次 request 文件碰撞保留原字节，动作没有开始。原十项 Brain 会话案例和目标代码严格检查已通过，固定刺激不能证明真实 API 自主任务完成。

冻结 974 个原文件的 macOS 副本完成原 worker/示例构建以及 fmt、全工作区 all-targets check、严格 clippy 和全工作区 all-targets test。macOS 与 Linux 各 1,869 项 / 45 组，零失败、零忽略；原 91 个 native 标识在每个完整日志各出现一次。新增三项去重案例双平台通过，worker 共 189 项，实际 Brain 会话共 10 项。

Linux 原固定镜像、离线 native ONNX 与 613 项选定输入完成全工作区完整测试、原 19 场景进程回归、13 项 receipt 故障、原 SDK/入口/档案回放和独立证据导出。复核确认完整测试、check 和 19 场景日志与首次保留的 SHA-256 完全相同，没有重新运行完整测试；统计修复后的入口导出单独执行。两次专用容器均已移除并独立确认不存在。live 与资格编译输入一致，差异只有文档；依赖图检查仍通过原 13 个 crate。

独立复核为 `/tmp/kinetra-call-dedup-independent-verification.json`，macOS 资格为 `/tmp/kinetra-call-dedup-qualification.json`，Linux 原输入清单为 `/tmp/kinetra-call-dedup-qualified-linux-source-manifest.json`。完整测试日志为 `/tmp/kinetra-call-dedup-test.log` 和 `/tmp/kinetra-call-dedup-qualified-linux-test.log`，SHA-256 分别为 `aedea165d6980ca4c88dd6bca04f4d59c5e02e97ed99f5508bad46895eb1efaf`、`220d07ae51c624deebcf22afb534b07977a2030edb5d509596f395d879ef93fd`。本机路径不构成公共恢复 API。

Linux 的完整测试与原入口检查已通过，之后验收脚本的另一处旧 worker 数量仍为 188，而实际为 189，导致证据导出前退出。原容器已移除，原日志与脚本保留于 /tmp/kinetra-call-dedup-linux-initial-logs；修正统计后沿用原 check、19 场景回归与全量测试日志，只补跑原入口/SDK及证据导出，没有改动 Rust 或重跑原完整测试，恢复资格现已完成。

严格检查最初发现 field 命名、同类型转换和格式拼接问题，均按现有规范修正，原失败日志 /tmp/kinetra-call-dedup-focused-clippy.log 与 -2/-3.log 保留。现有 brain_session.rs 达 502 行，已审视仍为单一有限本地会话编排；将去重状态与原调用解码放在既有模块普通实现文件，不新增架构边界。

这是实际本地 worker 提交阶段的去重。模型适配器收到重复 provider 响应仍沿用原拒绝规则；未实现重新生成 ModelTurn 或 HTTP 自动重试。此处缓存结果是原 worker 反馈，不是公共 Agent Receipt API。完整拒绝/每次 delivery 专用记录、公共组合档案重开、producer 认证、跨进程恢复仍未完成；原纯桥接空尝试及 admission/tick 失败捕获仍需接入。重开文本或模型档案不会恢复许可或动作。真实模型多步任务与可恢复失败、Memory、实机、感知与学习验收仍未完成，完整愿景 goal 保持活动。

后续 [有界命令观察验收](audit-0.8-command-observations.md) 接入已处理拒绝与每次本地响应阶段的公共单项记录。它不构成全部输入/失败覆盖、远端 delivery 确认或完整组合重开。
