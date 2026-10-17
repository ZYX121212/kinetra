# 视觉监督连接中断的诊断保留

2026-10-04。继续调查上一轮macOS两个测试线程下的UnexpectedEof，
原始失败日志/tmp/kinetra-deployed-replay-concurrent-failed-final-test.log保持不变。
上一轮的串行完整资格不能证明并发根因已修复。

## 改变与证据边界

只修改既有vision_tests.rs测试职责，不增加生产API、模块、依赖或控制逻辑。
成功场景等待失败时，断言展开前先调用已有WorkerSession.shutdown，取得
实际WorkerLossReceipt并打印有界stdout/stderr尾部、退出/回收状态、原事件与
最终ACK序号、原始diagnostic_counts_complete和读取错误。没有用零截断计数
或没有读取错误来推断完整捕获，也不把诊断升级为物理安全证明。

同一私有测试助手在失败前保留五个固定原始文件：visual-episode.pb、
world-source.pb、calibration-source.pb、simulation.pb、world-session-preparation.pb。
目录独占创建，每文件最多16MiB；缺失/过大文件跳过，复制错误保留为诊断。
这是尽力保留原材料，不代表文件完整、可信或已通过因果回放；原fixture销毁
前另存，绝不从错误重建事件、候选或停止反馈。目录已存在时不覆盖。

既有case6的真实100ms任务到期/实际Stop/终态回执用于验证同一保留助手。
子进程真实退出二并回收，五份副本逐字节等于原始文件，计数报告完整；
第二次保留被拒绝，检查后只删除测试独占副本。原有非成功、物理停止、
严格最终ACK、SDK Terminal和原始期限断言仍然保留。开发定向测试通过。

第一次调查性双平台完整作业通过，macOS使用两个测试线程，Linux使用一个；
本次未复现原UnexpectedEof，没有触发成功场景意外失败的保留分支，不能称为
原故障回归已覆盖。其源记录/log在/tmp/kinetra-session-investigation-*。
随后完善真实超时失败对保留助手的验证及原计数完整性字段，最终资格另行执行。

## 最终资格

诊断版本最终双平台各1685项/37组、零失败和ignored；Worker142项中75项视觉
测试通过，80个原生场景标记各一次，Agent原生26/ONNX原生16均通过。
macOS两个测试线程，Linux一个测试线程；macOS fmt/check/严格Clippy/test
全部workspace/all-targets通过，Linuxcheck及同范围全部测试通过。固定protoc35.1
生成与12crate元数据校验通过。两端作业前后538项源指纹一致，仅既有测试
文件相对前一部署回放资格改变；这是诊断版本的证据，不包括后续时间采样修复。

两端实际FileCheck/local Run/supervisor和默认/显式部署SDK兼容检查通过。
独立核验器/tmp/kinetra-verify-session-diagnostics.py返回0，报告
/tmp/kinetra-session-diagnostics-qualified-verification.json。全部原始日志保留于
/tmp/kinetra-session-diagnostics-qualified-{final,linux}-*.log；专属Linux容器
e7ce8679dc05ba83b1cc0592f74befac9d69661eefc2663e574013bfe15cfdde
已停止、删除并独立确认不存在。调查性初版容器
122ddcbfe65a7cd6711285a25c40dc1e81659ba685837fd305c98213b4cc4eac
也已回收。

后续发现并确定性验证独立的接收/决策时间采样竞态，见
[入口决策时间验收](audit-0.7-visual-ingress-clock.md)。原UnexpectedEof根因仍未证明。

## 仍开放

并发UnexpectedEof根因未定位，不能称为修复。下次复现时，实际退出报告、
原始错误输出和归档副本可用于区分停止/归档/交付/父端拒绝；当前没有证据
把故障归因于其中任一阶段。全局愿景仍active，工程估计约63%，真实相机/
硬件和现场安全资格继续开放。

## 公开 Agent 边界审查期间的并发复查（2026-10-04）

在准备公开 Agent 与实际视觉进程的[架构方案](proposal-0.7-public-visual-agent-process.md)
时，再次调查已有偶发 EOF。没有改变 Rust 实现或依赖。采用离线原生重放最终
全量验收日志中实际运行的测试程序，每轮并发运行两个独立测试进程，分别为
原生产 WorkerSession 七场景与真实 supervisor 入口场景；共三轮、六次测试。
所有进程明确退出零，均实际执行恰好一个测试、无跳过或失败。期限失败、完整
终止监督、原文件诊断复制和原 Terminal 原生重跑标记在各轮均恰好一次。

开始/结束及独立核对仍匹配原已资格的539个源码/资源指纹；本次记录实际测试
程序路径和SHA256，核对它与最终all-targets原日志使用的程序相同。这是针对
已有问题的诊断复查，不是一般并发负载或生产实时资格。六次未复现原EOF，
不能据此宣称其因果归属已经确定或修复。

初次调查误用了较早的开发子集测试程序。独立检查发现它没有最终版本的
Terminal重跑断言，故不计入当前源码资格；该组原日志与说明保留于
`/tmp/kinetra-agent-boundary-eof-unqualified-binary-*`。未用那组成功结果推断
新实现。改用最终程序后重新完成上述三轮，并验证实际测试数/标记/原日志摘要。

最终证据为 `/tmp/kinetra-agent-boundary-eof-investigation.json`、
`/tmp/kinetra-agent-boundary-eof-investigation-verification.log` 和各轮原日志。
新公共Agent依赖边界仍待单独明确认可，已有视觉方案和完整目标保持原状态。
