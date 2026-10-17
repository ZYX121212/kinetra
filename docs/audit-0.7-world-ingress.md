# V0.7 World 实体调用入口验收

日期：2026-10-03。承接已认可的视觉 worker 集成提案。
状态：独立 World 入口适配器、原始消息拒绝及真实视觉 owner 组合测试完成；
完整视觉 supervisor/worker 子进程启动和调用闭环仍在实施。

## 实现

既有 transport ingress 抽为一个共同状态机，保留普通 ingress_loop 的调用
接口与坐标/夹爪模式。新增 transport_world.rs 作为该责任内的普通实现文件。
InvocationLane 只有一个生产者：坐标/夹爪通道或 World 通道；不能将两类
请求混入同一模式。World 模式明确拒绝 Move 和 Gripper，普通模式仍在
实际 FrameReader 入口拒绝 kind 33，不会排入坐标动作。

WorldRequest 仅含 correlation、已验证的实体 ID/有限预算与 worker 实际
接收时间。FrameReader 检查原始 header 的版本、runtime、generation、
sequence；World raw body 使用已有独立 32 字节上界及 canonical 解码，
未知坐标、重复字段、截断与超限均不能在 DTO 解码后被静默丢弃。

World 请求须已完成一次发现，未有 pending 或 accepted 调用，且不在
排空状态；成功非阻塞排入独立 lane 后才置 pending。通道满/消费者丢失
保留原有错误，不能覆盖已有请求或把请求当作接受回执。heartbeat、取消、
ACK 继续复用已有 accepted correlation/session/invocation 检查；排空期间
仍可接收已接受调用的 heartbeat/ACK，不可开始新任务。

所有读 socket/原始消息解码发生在 ingress 所有者，控制端仍只读取预创建
有界 lane。没有新增 IPC、认证、设备访问或模型控制路径，没有扩大普通
worker 的能力广告。该适配器并不提供 World 源选择、权限、已接受响应或
成功结果；它们仍由可信 endpoint 和独占 owner 组合。

视觉会话入口尚未调用此适配器；生产构建对这一尚待组合的私有模块保留
有说明的 dead_code 例外。它不是已上线的视觉运行模式，后续组合时移除此
临时例外。现有本地 --vision-sim-run 和普通子进程模式保持原来组合。

## 行为证据

新增三项真实 UnixStream/FrameWriter/FrameReader 入口测试：

- 单次发现后接收原始实体/预算/correlation，接收时间属于实际 worker
  Monotonic clock，不取调用者时钟，也不续期场景来源。
- 十类拒绝：发现前调用、坐标/夹爪模式混用、未知原始坐标字段、重复字段、
  截断、独立 body 上界、重复 single-flight、满 lane、丢失消费者。
  拒绝类型逐项明确，满/重复拒绝保留原有排队实体。
- 六类控制交易：正确接受范围、接受前 heartbeat、外来 correlation、外来
  session、外来取消 invocation、排空后新调用。正确范围下取消/shutdown
  进入 critical lane，原始 ACK 在排空前后均进入 credit lane。测试接受状态
  由夹具注入，明确不是生产 egress/认证或已应用取消的证明。

原始字段拒绝测试使用正确的发现后 sequence=2，以免只证明 header 拒绝。
重复样本只重复 duration，仍在 32 字节上限内，确保测到 canonical 拒绝；
未知 fixed64 坐标字段也在上限内。超限样本另行测试。

新增一项实际 native 视觉测试：完成冻结 RGB 采集/推理/持久化和原生卸载后，
由实际 Unix socket 原始消息收到实体请求，以原始 received_at 形成 typed
World proposal。可信本地权限保持原有固定范围，经真实私有 Sim owner 执行，
实际 Stop/receipt、平台 World 证据与完整三流保存重开/因果回放均通过。
场景选择与原发布完全相同，没有转换为坐标 Move。控制决策时钟在原始来源
纪元内注入推进，明确不称真实经过时长；它也不冒称 supervisor 子进程验收。

transport_world.rs 超过 500 行时已检查职责：生产部分仅为约 90 行的类型化
路由适配，其余为集中 socket 交易 fixture；没有增加业务层或机械拆文件。
原大 vision_tests.rs 同属测试夹具例外。

## 最终资格检查

macOS 的 fmt/check/clippy/tests 全 workspace/all-targets 均通过，固定
protoc 35.1 生成一致性和十二个 crate 的依赖元数据检查通过。Linux 固定
镜像、只读源码/cache/native、无网络、私有 IPC，locked/offline 全 workspace
check/tests/build 与实际运行验收通过。

两端各 **1,644 项 / 37 组 / 零 ignored**；视觉过滤各 47 项、36 组原生
标记逐项一致，无原生跳过。Linux Agent26、ONNX16 及普通运动监督仍为
Verified/stationary/Clean/reaped；这些旧监督证据未当作视觉监督成功。

实际本地 Run 重新验证，独立 Agent example 三流回放结果：

| 平台 | 独立代际 | 物理事件 | World | 校准 | 回放 |
|---|---|---:|---:|---:|---|
| macOS | 7e0d7095f4566853206bc81ecba7fcd6 | 2246 | 3 | 1 | Completed / Verified |
| Linux | c36c7e0c0909633a4e47840822758478 | 2318 | 3 | 1 | Completed / Verified |

两个代际不同且均不复用模板。RGB、原始张量、全部 4,096 项概率文件检查
通过。原 Check 与 Run 的已有目录、错误 RGB、错误模型、缺失配置和错误
参数拒绝再次验证，无成功输出或覆盖。独立 example 仍只评估 World/校准/
物理三流；不声称完成模型部署/资源历史或原生重新推理。

525 个编译源/schema/模型/资产/模板指纹在两端和当前源完全一致。相对
World parent evidence 基线只改 transport.rs、vision_tests.rs 和新增
transport_world.rs 三项，没有 crate、依赖、schema、供应商或目录边界变化。
首轮验收完成后增强了限长内重复字段反例，最终再次完整验收；首轮日志
保留为历史，不作为当前源证据。最终资格任务已终态，容器
869065e6bbb34ccea9f4fabb67425b61284a94ba4feb20bebdcb86d7c2f41b3b
已停止/移除，独立检查再次确认不存在。最终证据：

- /tmp/kinetra-world-ingress-canonical-qualified-mac-source-manifest.json
- /tmp/kinetra-world-ingress-canonical-qualified-linux-source-manifest.json
- /tmp/kinetra-world-ingress-canonical-qualified-verification.json
- /tmp/kinetra-world-ingress-canonical-qualified-final-*.log
- /tmp/kinetra-world-ingress-canonical-qualified-linux-*.log
- /tmp/kinetra-world-ingress-canonical-qualified-mac-run-recording-path
- /tmp/kinetra-world-ingress-canonical-qualified-linux-run-recording

## 继续实施

将 World lane 绑定视觉 worker 的实际 endpoint、能力广告及独占控制 owner；
由可信会话配置建立权限，不能沿用本地固定 session 冒称外部认证。取消、
heartbeat、父进程断开及退出必须真正作用到 owner 并结算 Stop/终态，随后
接通 WorkerSession/parent monitor 的实体调用、独立来源期望和三流转交。
来源变更和 heartbeat 等新增轮廓需明确扩展 World 证据验证，不能删改事件。

公开 Agent 接入、持续视觉、资源/部署历史、硬件及全愿景仍待实施；依赖
提案状态不变。原始目标 active，整体估计仍约 63%。
