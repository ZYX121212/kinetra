# 公开视觉 Agent 真实传输故障检查点

日期：2026-10-04。状态：双平台串行整仓库、真实传输矩阵与独立新公开入口资格通过。
沿用已明确认可的公开进程方案及其原记录、故障、回执篡改验收范围。
完整愿景仍 active，本检查点不替代真实 GPT 多步闭环或真实硬件验收。

## 实现与责任

在既有公开视觉 supervisor 测试职责内增加私有故障 fixture；没有生产诊断
开关、新可执行目标、crate、目录、依赖或协议版本。生产关联规则和控制路径
不变；原事件 ID 读取改用借用接口，测试不获得设备、Policy、Authority、permit 或 Stop 执行器。

故障拓扑为实际生产父端监控器 ↔ 测试 relay ↔ 实际公开 Worker。
父端仍独立准备来源/校准并核对握手、公开能力及原 World 响应，用原 SDK
完整选择请求，经 Worker 原可信执行链运动、停止、封存原记录和最终 ACK。
relay 严格读取原有界头/体与原连续序号，非目标帧原样转发。单帧体不超过
既有64 KiB上限，连接、读写、等待和真实 Worker 回收均有限时。

父端 Supervisor 在此 fixture 中直接拥有并回收 relay 子进程，测试根进程
独立拥有真实 actuator Worker 并保证回收；不把这一拓扑描述成父端直接
创建真实 Worker。上一检查点的实际正向 API/CLI 测试继续证明直接创建路径。

fixture 使用已有 Rust 测试可执行文件及私有临时 shell 包装，不新增生产
二进制。`public_proxy_fixture` 仅在专用子进程环境中执行 relay；普通整仓库
测试调用它时直接返回。这一辅助 harness 本身不代表另一次独立物理试验，
真正行为资格由 aggregate 测试中的逐场景真实 Worker 和关闭重开的原记录证明。

## 场景与断言

一个透明传输控制场景先验证真实链路能够返回联合成功。随后十三个场景
均在收到实际成功物理最终批、向 Worker 转发精确最终 ACK、收到 Worker
原公共 Succeeded receipt 后，才修改或丢弃目标帧：

| 故障 | 父端必须拒绝的结果 |
| --- | --- |
| session / invocation / execution 替换 | AgentReceiptMismatch |
| outcome / terminal time / clock / completed count 替换 | AgentReceiptMismatch |
| 原头 correlation 替换 | AgentReceiptMismatch |
| 非当前 generation / 将 sequence 回退一帧 | 原 Protocol 错误 |
| 无效 outcome 99 | AgentProtocol，保留原原因链 |
| 宣告完整长度而只发送半个 receipt body | 原 Protocol 错误 |
| 丢弃原 receipt 并关闭传输 | 原 Protocol 错误 |

generation 故障用当前值异或1得到非当前值；sequence 故障回退一位。这是
实际原帧的头字段注入，不是重播某个已保存的历史 generation 或旧帧 body。

测试逐场景要求调用不能返回联合成功，父端保留的最终物理 sequence 与最终
ACK 完全一致，relay 和真实 Worker 均回收。relay 在交付故障帧前关闭并同步
独立 trace，记录实际最终 sequence/ACK 和原成功 outcome；不会把日志输出
或某个公共字段当作物理停止证明。

测试独立关闭重开未修改的规范公共 receipt，核对原 session/invocation 与
物理 execution，并运行独立 Agent SDK 重开原 World/Calibration/Physical
记录。所有十四个场景必须通过完整原 profile 并得到 `visual_replay=Completed`。
因此测试承认真实已完成的物理结果，同时拒绝被破坏的联合调用结果。

本矩阵专门测试最终 ACK 后公共回执交付，尚不代表提前 receipt、公共准备
阶段失联/篡改、网络认证、任意负载压力、长期运行或真实 GPT 决策资格。
既有 missing final ACK、非成功停稳、原 scope/来源替换测试保持独立范围。

## 验证记录

首轮 Mac 原生 ONNX 真实矩阵通过：一个透明控制加十三个故障，独立重放与
所有子进程回收均通过。开发期编译和风格问题已修正。

随后整仓库原生并行资格中，Mac 旧实际视觉 CLI 与 Linux 旧离线重放前置
实际 CLI 分别出现 `WorldTimeout`。保留原失败日志与终止后的运行日志，
不把不完整运行计为通过。Mac 运行采样显示两个完整 terminal 矩阵长期在
`decode_batch` 的重复 ID 扫描中复制整份大 ExecutionEvent。

据此在既有 core Event 内新增有文档的 `event_id_ref(&self) -> &EventId`；
保留原按值 API，增强原事件 metadata 行为测试，验证借用签名、原 ID 和
原时间/种类不变。先把 World batch 与完整 stream 校验中的 ID 访问改为借用。
唯一性、序号、原时钟、最终完整 profile、atomic retention 和 ACK 规则不变，
没有延长任何 task/source/lease/transport deadline，也没有跳过故障或减少测试。
Event 的集中领域声明与原测试文件职责不变，不作无关拆分。

采样证明了校验热点中的重复大对象复制；它不单独证明此前每次
`WorldTimeout` 的完整因果链。修复后的全套成功也不能追认这些失败为成功。
父端两处扫描修复后，旧实际入口在 Mac/Linux 原全套中均通过；但 Mac
公共 raw-parent 第一物理批出现 WouldBlock，新增 relay 的透明控制出现
UnexpectedEof。该运行完整报告148 passed/2 failed，不能计为通过。Linux
该轮因外层测试任务600秒上限中断，原日志及容器回收记录另保留，不计通过。
这些原错误的完整因果链仍未由采样单独证明。

继续审视找到 protocol Episode/World/stream 归档和 runtime World/plan 重放
的相同重复 ID 扫描。四个既有文件仅把这些比较改用同一借用接口，仍逐项
拒绝重复 ID，保留原 canonical artifact、完整 replay 和 bounded/atomic 规则。
没有新架构层、依赖或物理权限。集中声明/归档/重放文件仍保留原职责，
不借修复进行结构重组。

最终资格使用两平台 `RUST_TEST_THREADS=1`，外层整仓库等待改为1200秒；
这是测试编排等待额度，不改任何生产任务、control watchdog、语义有效期或
原传输截止。完整 native 环境、all-targets、原 matrices 和独立入口全部保留。
串行成功不能追认为并发故障已完成因果定位，也不代表 hard real-time 资格。

最终资格如下；使用本轮全量证据，不沿用上一轮1707项结论。


## 本轮最终资格

| 检查 | Mac | 固定 Linux 镜像 |
| --- | --- | --- |
| 整仓库 all-targets 测试 | 1709 passed / 37组 / 0 failed / 0 ignored | 同左 |
| 真实 native Worker 同一全套日志 | 150项，视觉83项，89个原矩阵标记各一次 | 同左 |
| Agent native / ONNX native | 27 / 16项 | 同左 |
| 原始源码/协议/冻结输入指纹 | 547项，资格前后不变 | 与Mac逐项一致且前后不变 |
| 格式 / 编译 / Clippy -D warnings | 全部通过 | 编译通过；镜像未提供rustfmt/Clippy |
| 独立新公开入口及SDK/部署记录/原生重放/全部原事件 | 全部通过 | 全部通过 |

两平台均启用真实原生 ONNX 及独立 SDK 示例，`RUST_TEST_THREADS=1`。
所有 native 证据抽取自各平台同一次原 all-targets 日志，没有另跑子集拼接。
辅助 fixture 的普通 no-op 不作另一项物理证明，十四个真实 relay 场景均在
同一 aggregate 中实际执行并逐次完成独立重放。生产默认并发、并发资格、
尾延迟或硬实时未由本串行检查点证明；保留前述并发失败的未完整定位边界。

Protoc 35.1 与全部 committed DTO 逐字节一致；12个 crate 的机器可读依赖图
通过。相对上一 supervisor 检查点恰有9个 Rust 输入变化：core Event、
platform 两处 World 校验、protocol 两处归档/stream、runtime 两处重放、
Worker 原 supervisor 测试声明及新增私有故障 fixture。无 Cargo/锁文件、
协议 schema、训练依赖、模型权重或原冻结输入变化。

独立新公开运行由实际 production supervisor 直接创建实际 Worker，保留
原规范公共调用/Accepted/receipt 文件；SDK完整重放、原部署区间关联、
4096个原输出概率位及完整投影重现、每条原事件检查全部通过。

Mac：generation `511c58e65b758163ff79f58e37d4e2a2`；物理2278条、含来源/校准共2282条。原请求时间90727709ns、原deadline4090727709ns；原物理及公共终态时间3302081209ns，逐字段一致。各自原Monotonic clock保留，平台事件数不同不被归一化。

Linux：generation `6484d87e261ead599cae2d368cf2e275`；物理2413条、含来源/校准共2417条。原请求时间37793792ns、原deadline4037793792ns；原物理及公共终态时间3246977877ns，逐字段一致。各自原Monotonic clock保留，平台事件数不同不被归一化。

固定 Linux 容器已停止、移除并独立确认不存在；每个实际测试 Worker/relay
回收由测试断言。两个最终驱动和独立验收器均返回0。

原验收证据：
- `/tmp/kinetra-public-agent-fault-qualified-{mac,linux}.py`
- `/tmp/kinetra-public-agent-fault-qualified-{mac,linux}-driver.log`
- `/tmp/kinetra-public-agent-fault-qualified-{final,linux}-test.log`
- `/tmp/kinetra-public-agent-fault-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-verify-public-agent-fault.py`
- `/tmp/kinetra-public-agent-fault-qualified-verification.{log,json}`

保留的不合格运行与诊断：
- `/tmp/kinetra-public-agent-fault-before-borrowed-id-*-test.log`
- `/tmp/kinetra-public-agent-fault-initial-stopped-final-test.log`
- `/tmp/kinetra-public-agent-fault-mac-stalled-stack.txt`
- `/tmp/kinetra-public-agent-fault-parent-only-final-test.log`
- `/tmp/kinetra-public-agent-fault-linux-600s-{driver,test}.log`

## 后续边界

继续公开准备/调用阶段的真实失联与篡改、提前回执、原错误诊断和并发异常
定位。最终回执故障矩阵只代表已声明的有限场景。真实 GPT 多步自主任务、
来源明确的上下文/Memory 和选定真实机器人联合验收仍按完整愿景推进。
本检查点不关闭原目标，不用受控传输故障或硬编码有限技能代替真实大脑验收。
