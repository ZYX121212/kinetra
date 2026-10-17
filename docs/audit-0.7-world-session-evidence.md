# V0.7 World 会话成功证据验收

日期：2026-10-03。承接已认可的视觉进程集成架构；本轮补齐有限私有视觉会话的正常成功路径，完整愿景仍在实施。

## 已实现的行为

`--vision-sim-session` 在真实子进程中完成 Hello、原生视觉准备/退休、持久来源后的发现、实体调用和权限入场。父端持续发送正确会话心跳，私有仿真设备实际到达目标并停止；成功历史通过独立会话证据规则及 World/校准/物理三流回放，归档重开后进程成功退出。标准输出明确为：

```text
visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=unavailable
```

原有取消、会话丢失、外来心跳、watchdog、启动/握手拒绝及接受发布失败路径继续通过，非成功终态仍返回退出码2。成功案例返回0，进程被实际回收；独立 Agent SDK executable 在退出后重开记录，确认 Completed / Verified 和实际 stationary。

## 独立会话验证规则

platform/process 增加 `WorldSessionEvidenceExpectation` 和 `validate_verified_world_session_evidence`，普通 helper 留在既有验证职责内。预期来自可信启动组合：原始有限 Authority、初始心跳/独占期限、100ms至5s续期窗口，以及独立提案、视觉来源、校准、设备、时钟和 permit 限额。worker 在入场之前缓存此范围，不从待验证事件还原授权。

验证器逐项核对原始 Authority 与来源期限的有效交集、入场、短初始 lease、命令安全、permit 使用、动作/ACK、物理反馈及 Stop/Verified receipt。允许 owner 转换边界上的原始 heartbeat，但保留全部事件、序号、身份与时间。每次续期必须属于原会话，原始接收和实际应用时间均在旧 lease 内，接收时间递增，应用时间等于事件时间；新期限严格按原始接收时间加独立窗口并受原始授权上限约束，到期后的心跳不能复活会话。来源、校准、permit 和任务期限不会被心跳续期。

边界仍是4096事件、400控制周期，单次批次至多13项。`WorldEvidenceAccumulator.validate_verified_session` 复用原有原子保留、精确 ACK 和错误毒化规则；失败不接受重试。原固定布局验证器保留原有严格行为，同一短 lease/heartbeat 成功历史仍被旧 profile 拒绝，没有删除心跳或改写时间来伪装旧布局。

这是独立配置下的证据一致性验证，不是身份认证，也不能替代 runtime 三流回放。原始授权上限大于来源上限时，物理事件只能证明有效交集及已发生续期符合预期；不声称事件完整编码了被交集遮蔽的启动策略。

## 停止后的入口生命周期

真实成功用例发现停止后接收端提前释放、父端仍发送心跳的竞态。现已在控制 Stop 完成之后关闭 socket 的读半部，保持有界消费者存活并回收 ingress，再释放队列和归档。提前失败仍由外层完成线程回收；已有 ingress 错误被保留。线程等待和文件 I/O 全部发生在控制之后。

Darwin 在已关闭读半部后，发送最终 Draining 成功但再次 shutdown 可能返回 NotConnected；仅该最终关闭状态按已关闭处理，发送错误及其他关闭错误继续传播。Draining 仍不代表 Verified receipt 或父端 ACK。

控制中没有新增 socket、文件或 AI 等待、动态分配、供应商依赖和设备共享。模型仍在动作之前退休，唯一执行 owner 仍独占仿真设备。

## 行为测试

新增两项原生测试：短初始租约、多次原始心跳、实际到达/Stop、完整事件保留、原子批次/精确 ACK 与三流回放；以及每个不完整前缀、独立授权/初始 lease/窗口替换、外来会话、期限改写、应用时间改写、旧接收时间、无扩展、缺失续期和恰好到期续期拒绝。此两项使用明确注入的控制时钟，不冒充实际 wall-clock 子进程证明。

已有 executable 事务增加第八例正常成功：真正 Monotonic 时钟、真实 Hello/发现/接受响应，父端独立线程每100ms续期、实际运动/停止、成功归档、独立 SDK Completed / Verified 回放和进程回收。测试接收等待为15秒，仅覆盖停止后的归档响应；生产 lease、4秒任务预算、来源 TTL 和 I/O 期限没有放宽。

开发失败日志保留 `/tmp/kinetra-session-evidence-dev-*`。早期失败包括无效的时间反例、测试结构/借用、停止后消费者竞态和 Darwin 重复关闭；最终源经完整两端验收，没有把未通过日志作为最终凭据。

## 冻结源验收

macOS：fmt/check/clippy/test 全部通过，protoc35.1生成一致，12 crate架构元数据通过。Linux：locked/offline构建与全量 check/test、原生进程专项通过。两端测试并发均为2：各 **1659项、37组、零失败、零ignored**，视觉过滤各58项，45个原生标记逐项匹配。Linux另有 Agent26项、ONNX16项和既有普通运动 supervisor 的 Verified/stationary/Clean/reaped；普通运动监督不代表完整视觉监督。

528个实现/schema/模型/资产/模板指纹在两端与当前源一致。相对前次会话入口基线变化11个输入：platform process导出、validation导出、world_validation、world_retention、新 world_session；worker transport、vision_endpoint、vision_execution、vision_motion、vision_session、vision_tests。没有新增 crate、依赖、目录层或改变依赖图。

职责审视：新会话验证 helper304行；原World验证559行仍为固定成功布局与共享字段连接；execution599行仍为单一owner的有限执行/停止/归档；endpoint406行负责启动/线程/退出；集中原生 fixture 属测试例外。必要 helper 处于已认可的 process 验证边界，不机械拆分概念层。

既有本地 Run 的独立回归：

| 平台 | 独立代际 | 物理事件 | World | 校准 | SDK回放 |
|---|---|---:|---:|---:|---|
| macOS | a08c04f994ee10b47e980b54b1da0b09 | 2201 | 3 | 1 | Completed / Verified |
| Linux | c3932f83e7c2b8b2f15eb270f17ffeea | 2336 | 3 | 1 | Completed / Verified |

原始 RGB、完整预处理张量、4096概率文件、Check兼容、入口拒绝与不覆盖全部复核。唯一 owned Linux 容器 `abd5130096f803ec2d3668e59d1eea0d7b1c453665b4f7ed59e80a5f1fce8e4a` 已停止/移除，独立检查确认不存在；所有资格进程终态。

证据位于：

- `/tmp/kinetra-world-session-evidence-qualified-verification.json`
- `/tmp/kinetra-world-session-evidence-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-session-evidence-qualified-final-*.log`
- `/tmp/kinetra-world-session-evidence-qualified-linux-*.log`
- `/tmp/kinetra-world-session-evidence-qualified-mac.py`
- `/tmp/kinetra-world-session-evidence-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-world-session-evidence.py`

## 剩余范围

证据仍留在 worker 记录目录。真实父进程尚未流式接收 World批次/receipt、独立验证并完成 ACK；本轮 accumulator 的 ACK 测试不代表真实会话 ACK。完整视觉 supervisor、WorkerSession组合和联合模型资源/部署历史仍未完成，输出继续明确 evidence_ack=unavailable。

持续视觉、公开 Agent闭环、真实硬件及全部愿景继续推进；独立 CLI→Agent / supervisor→runtime依赖提案状态不变。完整目标 active，整体工程估计仍约63%，不按测试数换算进度。
