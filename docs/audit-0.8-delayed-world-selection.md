# 延迟 World 选择的 SDK 检查点

日期：2026-10-04。状态：现有模块内实现及双平台串行资格通过。
完整愿景仍 active；真实 GPT、多步持续任务、Memory 和实机均未由本检查点验收。

## 实现与责任

AgentStateResponse 增加公开、有文档的 `select_world_entity_at`，导出具名
AgentWorldSelectionError。调用者提供所持上下文的 session、scene revision、
entity、state version 和真正决策时刻。接口依次核对身份与 World family，
在同一时钟中拒绝早于原 read 的决策，并按原 entity 的 exclusive expiry
拒绝过期选择。结果保留原 record 全部字段和原 scene revision；不会刷新
观察时间、有效期、source、坐标、confidence、state version 或校准。

这只是不可变读响应的选择检查，不是认证、当前 catalog 一致性、lease、
Authority、Intent Safety 或 Command Safety。原可信 invocation/owner 仍
必须按自己的实际当前时钟复核来源与校准；模型不能凭 helper 获得设备权限。

两个新的行为测试覆盖：新鲜延迟选择和 expiry 前一刻；expiry 当刻与之后；
会话、场景、实体和版本替换；早于 read 的决策；异时钟；错误状态 family；
原响应不变及原 TimeError 原因链。单位测试的模拟时间不冒充实际 GPT 等待。

原 World/native visual 集成测试及实际 supervisor 请求构建复用该 helper。
当前有限 supervisor 模式使用原 response.at，尚未包含模型等待；其通过只能
证明 SDK 组合兼容。真正延迟范围由上述新测试证明，真实模型延迟与当前
owner 的二次检查须在阶段 A 另行端到端验收。

没有新增 crate、模块树、依赖、schema 或协议版本。六处源文件变化：

- crates/kinetra-agent/src/state.rs
- crates/kinetra-agent/src/lib.rs
- crates/kinetra-agent/tests/world_motion.rs
- crates/kinetra-agent/tests/native_visual_motion.rs
- crates/kinetra-supervisor/src/main.rs
- crates/kinetra-worker/src/vision_agent_supervisor_tests.rs

state.rs 当前1643行，进行了职责审视：仍是有限状态投影、相关类型/错误、
state source 及集中行为测试；此次选择属于原不可变投影职责，没有 HTTP、
动态计划或持久化 IO。无需仅因行数改变已批准模块树；新的自主任务、上下文
和供应商适配在独立方案中隔离，不继续塞入本文件。

## 完整验证

Mac 执行并通过：

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

完整测试设置 `RUST_TEST_THREADS=1`，启用固定 ONNX Runtime 1.23.2，并预先
构建实际 Worker、Supervisor、独立 Agent SDK archive 示例。Mac/Linux 各
1711项、37组、0失败、0忽略；Agent unit 为58项，Worker为150项，其中83个
视觉测试及89条原生验收矩阵标识均在各自同一次整仓库运行中出现一次。
Agent native visual 27项、ONNX native vision 16项保持通过，无原生跳过。

Linux 固定镜像为
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`，
只读源、离线网络、私有IPC；运行 locked/offline check/test。镜像没有
rustfmt/clippy，不宣称这两项在 Linux 运行。自有容器
`f26a684a4d1af6e5018a41dc61304448dd251a5545d3f72cfba7429da48831ed`
已 stop、rm 并独立 inspect 证实不存在。

两平台各547个 source/schema/model/frozen input SHA-256完全相同，运行前后
保持不变；相对上一回执故障资格恰好改变上列六个现有文件。Cargo.toml、
Cargo.lock、所有模型/输入及生成 DTO 未变。Protoc35.1验证全部已提交DTO
逐字节相同；12个 portable/excluded native crate 的架构元数据检查通过。

两端还完成实际 Check、Run、旧监督入口和新公开 Agent 入口、原SDK重开、
模型生命周期/部署联合验证、原生4096概率逐位重现及所有原事件独立核对。
新公开入口原始证据：

| 平台 | Generation | 原请求 / deadline ns | 公共 terminal ns | 物理 / 全部事件 |
| --- | --- | --- | --- | --- |
| Mac | 316f26b3b5c1efb7e770b70b815f75df | 95719000 / 4095719000 | 3302848917 | 2260 / 2264 |
| Linux | 9349afb29bf37a53d416ab3cfd958a03 | 37307166 / 4037307166 | 3243933085 | 2395 / 2399 |

真实最终ACK后十三类回执交付故障仍全部拒绝联合成功，原成功物理档案保持
Completed，实际 actuator Worker 与 relay 均回收。其所有权和故障覆盖限制
继续遵循[上一检查点](audit-0.7-public-visual-wire-faults.md)，没有扩大声明。

## 开发期与资格限制

最初Clippy发现两个集成测试函数102/103行超过100行规则，完整资格未通过。
随后把原响应选择提取为既有测试文件内的私有 helper，而非豁免检查。Linux
并行资格人为中止并回收后，在冻结最终源码上重新运行完整资格；被中止运行
不计为通过。开发日志与首次失败摘录保留于 `/tmp/kinetra-world-selection-*`。

最终两平台串行成功不构成历史并行视觉超时原因的完整证明，该事项继续待定位。
本轮不是实时性能验收、现场相机、持续任务或真实云端大脑验收。

## 可核查材料与下一阶段

- `/tmp/kinetra-world-selection-qualified-mac.py`
- `/tmp/kinetra-world-selection-qualified-linux.py`
- `/tmp/kinetra-verify-world-selection.py`
- `/tmp/kinetra-world-selection-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-selection-qualified-{final,linux}-test.log`
- `/tmp/kinetra-world-selection-qualified-verification.json`
- `/tmp/kinetra-world-selection-qualified-verification.log`

资格脚本及校验结果保存原日志hash、输入hash、命名场景、实际入口原档案和
源码不变证明；上面的花括号表示两份独立文件，不是一个真实文件名。
临时材料是当前本机可核查证据，不宣称已发布长期CI工件。

下一阶段详见[真实GPT自主仿真架构方案](proposal-0.8-real-gpt-autonomous-simulation.md)。
这是待认可的新增边界；本轮已完成的SDK补齐不自动批准新crate或依赖。
API key当前未配置、无真实请求成功证据；真实机器人仍待选型。


## 后续四线程并发复核

2026-10-04，新增GPT结构方案待认可期间，在同一547输入的最终已资格源码
上，独立运行Mac/Linux完整Worker target的150项测试，显式四个harness线程。
实际Worker、Supervisor及原SDK示例均预先构建；固定原生ONNX启用，所有
生产任务、socket、来源、lease与Stop期限保持不变。没有修改Rust、模型、
schema、依赖或测试fixture，也未通过全局锁/延长期限来规避并发。

| 平台 | 测试 / 失败 / 忽略 | 原生矩阵标识 | Worker harness耗时 |
| --- | --- | --- | --- |
| Mac | 150 / 0 / 0 | 89，各一次 | 145.38秒 |
| Linux | 150 / 0 / 0 | 89，各一次 | 156.02秒 |

独立校验器确认150个不同case均有原始通过行，89条矩阵各一次、无native
跳过、无WorldTimeout、无FAILED。此前失败涉及的旧监督实际入口、离线
重放前置实际入口、公开原SDK调用和透明relay/13类回执故障case在两端
均通过。注入panic属于原有具名恢复测试，不被误计为harness失败。

Linux仍使用相同固定镜像、只读源码/registry/native库、无网络和私有IPC。
容器 `5a26e78fcbd6129ea7f37e7585968e7b6fcf5c54abdaafc80498792a0cbdea24`
在实际测试结束后停止、移除并独立inspect确认不存在。测试前后547源码
hash与完整双平台串行资格完全一致；原始并发log另保存SHA-256。

材料：

- `/tmp/kinetra-world-selection-parallel-worker-mac.log`
- `/tmp/kinetra-world-selection-parallel-linux.py`
- `/tmp/kinetra-world-selection-parallel-linux-worker.log`
- `/tmp/kinetra-world-selection-parallel-linux-progress.log`
- `/tmp/kinetra-verify-parallel-world-selection.py`
- `/tmp/kinetra-world-selection-parallel-verification.json`
- `/tmp/kinetra-world-selection-parallel-verification.log`

这证明当前源码在本次四线程、完整Worker target及对应实际进程条件下通过，
不能推广为整仓库全部target并发通过、任意压力SLA或hard real-time保证。
前次WorldTimeout/WouldBlock/UnexpectedEOF的历史完整因果链仍未由本次
成功反推出；原失败证据不删除，不追认成功。真实GPT、持续多步任务与
现场硬件也未由本次测试完成。下一阶段新边界仍需本方案认可。
