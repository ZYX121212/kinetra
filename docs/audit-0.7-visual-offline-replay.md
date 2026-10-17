# 实际视觉录制的离线原生重放验收

日期：2026-10-04。范围是已认可视觉方案第三阶段的有限、离线原生重跑；
整体愿景保持进行中。真实相机、现场校准、硬件动作、通用 CLI→Agent 和
supervisor→runtime 依赖方案不是本次完成范围。

## 实现与证据顺序

既有 worker 增加 `--vision-sim-replay`。bootstrap 内的私有
`vision_replay.rs` 承担只读重现，符合已认可职责内必要私有文件拆分；
没有新 crate、依赖、schema、设备接口或传输。固定已知答案的构造由 bootstrap
共享，现场启动和离线重现使用同一独立门槛。

1. 恰好四个绝对路径，先读取并核对独立配置；不从待检归档推导预期。
2. 独立配置限定 owner/runtime/generation、视觉模型/解释与运动约束。
   原三流使用已有 CausalReplay 完整核对，必须有且仅有一次视觉发布。
   大的物理归档在原生加载前释放。
3. 原 `request.pb` 必须与原 `input.pb` 的采集前阶段完全一致；input/result
   的请求、准备、校准、字段、租约、尝试与采集时间保持原值。result 必须是
   原成功视觉候选且与原发布完整一致，不能用 pending/rejected 替换。
4. 已有原始读取器从摘要命名的 RGB/张量重建原请求，检查完整字节摘要、
   长度、确定性准备关系及原引用；读取全部输出概率并核对完整摘要。
5. 新的任务级独立资源预留使用实际单调时钟；固定 artifact 摘要和已知答案
   在本次模型加载、验证时重新核对。重放使用原逻辑时间上下文，比较全部
   4096 个概率值的各 32 位及完整投影，不以近似相等替代。
6. 本次原生卸载与对象释放先于资源释放；主失败和清理失败共同保留。
   缺失/空/非文件原生库路径在调用已有加载器前拒绝。

入口不创建设备、World publisher、socket 或动作授权，不写录制目录。
`archived_physical_phase=Terminal` 不会改变原任务失败。原部署历史的联合
时间区间验证仍由独立 Agent SDK 显式 `--deployment/--attempt` 完成；离线
重现单独报告 `model_deployment=not_evaluated`。

## 新增行为覆盖

新增参数/配置前置检查和实际监督子进程录制两项测试；原生产 WorkerSession
期限失败矩阵增加原始 Terminal 录制的实际离线重跑。

- 实际 supervisor 执行、关文件与回收后，独立离线 worker 使用原文件重跑，
  核对 4096 个概率和完整投影，保留全部原文件的逐字节一致性。
- 十二类测试副本覆盖缺失/损坏 RGB、张量、输出，缺失 result/input/request/
  archive，以及合法但尚未完成的 result。副本拒绝前后也没有录制写入。
- 特别构造有限有效概率、重算输出摘要并重写合法 result；摘要校验可以通过，
  原生逐位比较仍必须返回具体输出不同的拒绝。
- 缺失独立配置、库、模型和外来历史 template generation 均无成功输出。
- 原实际 100ms 期限失败记录仍按 Terminal 重放，即使原视觉输出全部复现，
  原 Failed/DeadlineExceeded、原事件和真实停止证明也不会变成任务成功。

## 开发失败与范围限制

开发初次测试误用拒绝文本的大小写；下一次把完成输出字段带入 Pending
fixture，原档案构造按预期拒绝。这些断言/fixture 修正没有放宽重放条件。
随后缺失库反例实际退出 101，暴露底层动态加载器在该路径的异常；已在本入口
调用加载器前增加文件前置检查。相关原日志保留于 `/tmp/kinetra-offline-replay-development-*.log`，
最终针对性测试两项全部通过。不是任意动态库、ABI 或并发路径变更的资格；
原生库仍须独立审阅，缺失路径检查不能消除文件系统替换竞争。

固定 Linux 镜像首次新增格式检查时明确报告缺少 cargo-fmt，停止并回收容器。
原日志和容器标识保留于 `/tmp/kinetra-offline-replay-linux-tooling-unavailable-*`。
本次格式/Clippy资格来自 macOS；Linux实际资格是固定原生库的编译与全部测试，
不能声称 Linux 运行过这两个工具。另在同一固定镜像中只读核对已安装
组件，确实只有 cargo/rustc/rust-std；原输出为
`/tmp/kinetra-offline-replay-linux-installed-components.log`。

原并发 Protocol/Io/UnexpectedEof 的根因仍开放；本次重现通过不能证明该根因
已修复。实际驻留预留是有界声明准入，不是 RSS 限额；重放时间是原历史逻辑
元数据，不是本次模型健康、新鲜度、实际推理耗时或新的执行权限。两平台分别
重放各自原录制，不以此声称跨平台浮点结果逐位相同。

## 最终资格

最终 macOS（并发 2）与固定 Linux arm64 镜像（并发 1）分别完成 1688 项/
37 组测试，零失败、零忽略。Worker 145 项，其中视觉 78 项；83 个原生行为
标记均恰好一次，Agent 原生 26 项和 ONNX 原生 16 项全部通过。
Worker 全量组实际耗时为 macOS 190.82s、Linux 356.41s；标记从各自全量
原日志提取，不能单独替代测试成功证明。

macOS 的 fmt/check/Clippy（-D warnings）/test 全 workspace/all-targets 全部
退出零。Linux check/test 全 workspace/all-targets、locked/offline 退出零；
Linux 格式工具缺失的限制见上文。固定 libprotoc 35.1 核对全部已提交 DTO
逐字节一致，12 个 crate 架构元数据检查通过。

两端真实新录制后的 supervisor、普通三流 SDK、显式部署 SDK 和离线原生
重放分别退出零；普通 SDK 不评价部署，显式 SDK 报告原区间已验证，离线
worker 报告全部输出/投影重现，三者的证据范围不同。实际新执行：

| 平台 | generation | 原物理事件 |
|---|---|---:|
| macOS | 9a6f50dfd285b2e981599cdefc0c08fd | 2557 |
| Linux | ad3c00f07aa93ded6d963cd0cfb6a68f | 2620 |

两次实际执行均 Verified、stationary、Clean、reaped、完整流与最终精确 ACK。
两平台 539 个源码/模型/输入/配置指纹相同，资格开始与结束及独立最终验证一致。
相对入口时钟已资格基线，仅 main/bootstrap/tests 三个既有源文件变化，并新增
bootstrap 职责内的私有 vision_replay.rs。新 crate/依赖/schema/artifact 数为零。

独立验证器 `/tmp/kinetra-verify-offline-replay.py` 退出零，证据：

- `/tmp/kinetra-offline-replay-qualified-verification.json` 及 `.log`
- `/tmp/kinetra-offline-replay-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-offline-replay-qualified-{final,linux}-test.log`
- `/tmp/kinetra-offline-replay-qualified-{final,linux}-offline-replay.log`
- `/tmp/kinetra-offline-replay-qualified-{final,linux}-deployed-sdk.log`

专属 Linux 容器
`8ca895b0db60581fd99eb3b8df447e2b0bc7fba508ae4f57a88c968c7c58837b`
已停止、移除，并由独立 inspect 确认不存在。完整愿景仍 active，整体工程估计
仍约 63%；此有限重现不能代替真实传感器、硬件、公开 Agent 整合或其他尚未
证明的失败组合。
