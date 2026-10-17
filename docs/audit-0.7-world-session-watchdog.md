# V0.7 World 会话心跳与 watchdog 领域接口验收

日期：2026-10-03。状态：World 领域接口和停止/终态回放完成；
视觉 worker 对监督会话信号的实际组合继续实施。

## 缺口和实现

WorldMotionExecutionOrchestrator 已有 begin/dispatch/observe/verify/cancel，
却未暴露普通 MotionExecutionOrchestrator 的 heartbeat/watchdog 能力。
因此独立 World lane 的心跳和会话丢失还不能经 World owner 驱动该路径。

在现有 World façade 添加四个有文档的 API：heartbeat、heartbeat_observed、
check_watchdog、check_watchdog_observed，委托已有领域实现，不新增调度、
认证、网络、模型访问、设备实现或依赖。只有可信 owner 持有设备并传入调用；
公开 Agent/模型不获得设备句柄。heartbeat 元数据仍须由可信会话组合提供。

心跳只续约 session lease，不改变 World selection、任务期限、Authority 或
permit。来源接收时间与实际应用时间分别记录，不能改写不同 clock 的时刻或
假设偏移。错误、外来 session、迟到、旧 heartbeat 和不延长的期限不能留下
部分更新。正常 watchdog 检查无物理动作、不消耗 journal/permit。

World 心跳必须保留既有 10 条 Stop 结算空间，另有一条 heartbeat 空间才可
进入更新；拒绝容量不足不会先记录心跳或造成 loss。到期才检查 Stop 保留
容量，健康检查不因这一区域已保留而失败。到期边界为 exclusive：精确
valid_until 已过期，经已有许可、Command Safety、HAL、观测和 Verification
结算 Stop。停止不依赖当前实体仍有效或等待新感知数据，结果为会话结束的
非成功终态，不能变成到达成功。

所有新 API 仅执行已有有界域内工作，不做 I/O、推理、等待或分配。
WorldMotion 模块现为 1,798 行，已审视本次职责：新增内容均为同一独占执行
façade 的会话安全接口，没有新增变化层或依赖方向；保留既有结构，未机械
拆分。3,189 行既有 tests 模块仍为集中领域夹具例外。

## 四项新增行为测试

- heartbeat 续约后，外来 session、精确到期、旧接收时间、不延长期限均
  拒绝，事件不变且无 loss；健康检查无动作，随后过期 World 仍触发 Stop。
- 先记录移动命令及领域设备夹具反馈，在 deadline 前一刻不停止，精确
  deadline 执行 Stop，实际夹具停止反馈/验证形成 SessionEnded 终态；
  原始 World journal 因果回放为 Terminal，无成功 receipt。
- 两个独立 Monotonic clock：heartbeat 的 source received_at/applied_at 和
  expiry detected_at/handled_at 原样保存；Stop/终态回放不伪造跨域排序。
- 32 条容量内持续 heartbeat，直到拒绝再更新，保留前缀且不标 loss；健康
  检查仍通过，已保留空间完成 Stop/观测/终态回放。

这些为真实领域执行器与 TestDevice 行为测试，使用显式纳秒级测试时间；
它们不声称原生视觉 worker 会话、真实硬件、真实经过时长或父进程失联已
完整接通。已有 native 视觉验证另行回归，没有新增 native watchdog 标记。

## 最终资格与运行条件

macOS 必需 fmt/check/clippy/tests 全 workspace/all-targets 通过，固定
protoc 35.1 生成一致性及十二个 crate 的依赖元数据检查通过。Linux 固定
镜像、只读源码/cache/native、无网络、私有 IPC，locked/offline 全 workspace
check/tests/build 与实际入口验收通过。

**运行条件须保留：** Linux 首轮默认测试并发中，两项原有 native 视觉
正例被原始 Candidate Deadline 拒绝；错误发生在准备阶段，本轮四项领域
测试均通过。首次容器已回收，原始失败日志保留为 preload。随后仅将 Linux
Rust 测试 harness 并发限制为 RUST_TEST_THREADS=2，重新执行完整检查，
没有改变生产期限、输入、源有效期或测试数量，也未跳过测试。macOS 使用
原默认并发并完整通过；没有重复其已通过的检查。此次结果不能证明默认
高并发原生验收或生产并发性能通过。

最终两端各 **1,648 项 / 37 组 / 零 ignored**，视觉过滤各 47 项、既有
36 组原生标记逐项一致无跳过。Linux Agent26、ONNX16 与普通运动监督仍
Verified/stationary/Clean/reaped；既有监督不冒称视觉子进程监督证明。

本地 Run 与独立 Agent example 三流回放重新通过：

| 平台 | 代际 | 物理事件 | World | 校准 | 回放 |
|---|---|---:|---:|---:|---|
| macOS | b1d957ce9178ef9b89e492ee33a20655 | 2372 | 3 | 1 | Completed / Verified |
| Linux | c9f6698907db330506e9f0a7a1ba63a0 | 2543 | 3 | 1 | Completed / Verified |

原始 RGB、预处理张量、全部 4,096 项概率文件及 Check/Run 拒绝/不覆盖行为
保持。代际分别独立且不复用模板。独立 example 范围仍为 World/校准/物理，
没有声称它完成模型部署/资源历史或 native rerun。

525 个编译源/schema/模型/资产/模板指纹在 macOS、最终 Linux 与当前源一致；
相对实体 ingress 基线，仅改 runtime/orchestration/world_motion.rs 和
已有 tests.rs 两项。无新 crate、schema、依赖或目录边界。资格任务均已
终态，最终容器
1674c8f8710b4ff72f83c47f6e59026a0fe749e2d08ebcfae5aa9f1e9e8dbda6
已停止/移除，独立检查再次确认不存在。初轮失败容器亦已回收。证据：

- /tmp/kinetra-world-watchdog-qualified-mac-source-manifest.json
- /tmp/kinetra-world-watchdog-qualified-linux-source-manifest.json
- /tmp/kinetra-world-watchdog-qualified-verification.json
- /tmp/kinetra-world-watchdog-qualified-final-*.log
- /tmp/kinetra-world-watchdog-qualified-linux-*.log
- /tmp/kinetra-world-watchdog-preload-qualified-linux-test.log
- /tmp/kinetra-world-watchdog-preload-linux-driver.log
- /tmp/kinetra-world-watchdog-qualified-linux-bounded.py

## 继续实施

视觉 owner 仍只授权固定本地会话，尚未消费真实 endpoint 的 heartbeat/
取消/父进程丢失信号。这次补齐领域阻塞点，未冒称它们已接通。下一步建立
独立可信启动 scope，保留原始接收时间，用有界控制信号驱动这些 API，覆盖
真实 owner 的 Stop/终态，再组合 WorkerSession、独立来源与视觉子进程监督。
平台现有有限成功 World profile 仍拒绝未知 heartbeat/终态布局；未来需明确
扩展，不能删掉事件或改写时钟来通过。

公开 Agent、持续视觉、模型资源/部署联合历史、真实硬件及原始愿景继续实施；
独立依赖提案状态不变。完整目标 active，整体工程估计仍约 63%。
