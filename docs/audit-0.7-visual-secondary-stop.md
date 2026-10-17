# 视觉任务超时停止期间的后续生命周期请求

任务期限已经触发 reserved Stop 后，控制 owner 可在真实反馈之前或之后收到
取消、关闭或 critical producer 失联。原 runtime 会记录 AlreadyStopping，保持
原 Failed/DeadlineExceeded，不派发新命令或消耗新许可。此前完整终止 profile
却把这条真实原事件判为 Shape，导致原失败回执不能完整交付。

## 原始事件与有限证明

本轮只扩展既有 platform 的完整终止证明。仍先检查整个原始流的序号、身份、
causal scope、clock 和时间关系。只有原 TaskDeadlineExceeded profile 可以在
reserved Stop ACK 后、Observed 前，或 Observed 后、FallbackVerified 前保留
至多一个 AlreadyStopping。两个实际轮询边界分别最多保留一个合法心跳或
AlreadyStopping：允许两个心跳，或反馈前心跳加反馈后取消；反馈前已取消则
不能再出现反馈后轮询。只允许 CallerRequested、Shutdown、SessionEnded；
Superseded、其他 disposition、重复取消、错位或额外事件都不能进入这个证明。
心跳直接复用原 Lease::heartbeat 的独立 session、原 window、严格递增 received、
原 live lease、精确 valid_until、grant clamp 和 applied/recorded 关系检查。原超时
原因先在原 lease 上证明，后续心跳不能倒推救活已失效的原 cause，不能延长任务。

八项 reserved Stop 证据仍直接引用原始事件，没有复制、删除、重排、重编号
或合成反馈。原任务期限、live lease、实际 Policy/Supervisor 失败阶段和时间、
原 admission/World/Visual/heartbeat、完整运动历史、permit 消耗、Stop 目标/
action/dispatch/ACK、真实静止反馈和最后原 Failed receipt 全部仍须通过原规则。
后续请求不改变 primary cause 或冻结的父端策略，不续期 grant/source/permit。

后续请求时间必须等于其原记录时间，晚于或等于 Stop ACK，早于或等于实际
FallbackVerified；反馈前请求要求真实 observation 采样也晚于或等于请求；
反馈后请求必须晚于或等于实际采样。记录较晚不能掩盖采样较早。其他原
cancellation adoption、watchdog、普通 Stop/任务期限 profile 保持原义。

## 行为覆盖和范围

既有任务期限矩阵五扩十三例：原五例保留，再加入 caller 在 reserved Stop 真实
反馈前/后到达、Shutdown 在反馈前到达、实际 critical producer drop 在反馈前
导致 SessionEnded，再加入反馈前/后心跳、两个边界各一次心跳、前心跳后取消
四例。八例使用真实一槽 Inbox、原生来源和实际仿真 owner，明确
注入边界控制时间；不冒称生产进程已经注入同等精确竞态。

新增八例检查原 Policy/DeadlineExceeded、只有两次真实命令/许可（原运动和唯一
reserved Stop）、没有 watchdog 替换，原三流 save/reopen/replay、sender eligible、
真实 socket 最终精确 ACK、四种父端独立策略的最终原子/poison/seal 矩阵，
以及所有不完整前缀和错误 primary cause 拒绝。

原任务期限九类替换反例同样作用于新增八例：任务期限、检测、stage、receipt
category/reason、lease、fallback trigger、目标和 moving feedback。每个含取消的新增案例还有
六类后续证据反例：ControlledStop、外来 adopted action、Superseded、替换时间、
第二条 lifecycle 替换静止反馈、采样与请求的前后关系颠倒。
反馈前反例保留原记录时间但把实际采样回拨到请求之前，由完整 profile 拒绝；
反馈后向未来采样的替换已违反原记录时间，直接验证 typed event 构造拒绝。

既有实际 WorkerSession 七例和公开 supervisor 入口完整回归，包含真实单调
时钟100ms任务超时、取消/关闭、原始回执/归档、ACK、非成功回收和独立 SDK。
精确 secondary boundary 资格仅以上述原生仿真 Inbox 注入矩阵为限。

## 架构和开发记录

仅既有 world_terminal.rs 和 vision_tests.rs 改动，无新 crate、模块树、依赖、
schema、模型、RGB、配置或模板变更。控制路径不等待验证或 ACK，不给 Agent/
模型设备句柄。world_terminal 为574行，仍是单一有限原始终态证据职责；
超过500行已复核，无新外部依赖或职责边界。大型 fixture 继续集中测试例外。
公开验证器的既有文档补充此有限行为，正反例覆盖其实际语义。

原失败 `/tmp/kinetra-secondary-stop-dev-original.log` 稳定复现 sender
Contract(Shape)，前五例通过后第六例失败，71.93秒。基础修复后九例通过，
72.58秒，日志 `/tmp/kinetra-secondary-stop-dev-fixed.log`。随后增加上述全部
替换反例和独立行为标记核验。首轮严格 lint 发现 API 文档 AlreadyStopping 缺少
代码标记；随后 case 范围判断触发 manual_range_contains，再触发 if_not_else。
已按原有限范围改写为正向条件，未放宽 lint、期限或断言。原失败日志保留在
`/tmp/kinetra-secondary-stop-dev-{doc,range,if}-lint-*.log`。最终冻结树重新执行
完整资格。完整回归随后发现未来时间反例先被 typed event 构造拒绝；
改为明确检验该结构拒绝，并使用结构合法的回拨请求和重复事件反例进入
终态校验。原失败完整回归日志保留在
`/tmp/kinetra-secondary-stop-dev-structural-counterexample-*.log`。修正后全部
九例及反例专项通过，73.12秒；日志
`/tmp/kinetra-secondary-stop-dev-counterexamples.log`。辅助反例函数的预加行数
lint expectation 未触发而被严格拒绝，已直接移除；最终 lint 保持零警告。

随后 macOS 并发2完整回归中的既有19例实际子进程矩阵在成功专用 receiver
返回 Evidence(Completion)，而新增任务期限/secondary 矩阵和实际 WorkerSession
七例均通过。原日志保留在
`/tmp/kinetra-secondary-stop-dev-parallel-completion-*.log`；当时缺少具体 case 和
实际 terminal 诊断，不能宣称已确定并发压力为根因。测试失败路径补充原归档
terminal/case，生产校验、期限和断言不变。最终 macOS/Linux 都使用
RUST_TEST_THREADS=1 串行资格，不声称已修复历史偶发失败或并发负载资格。

串行全工作区1676项通过后，原生 Worker 复核实际100ms任务失败保留了完整
95项原事件，但 sender 拒绝交付：seq84 Policy/DeadlineExceeded，seq85..90为
reserved Stop 到真实ACK，seq91为合法 heartbeat，seq92/93为真实静止反馈/
验证，seq94为原Failed receipt。记录保留在
`/tmp/kinetra-secondary-stop-dev-tail-heartbeat-*.log`。这明确复现的是实际
deadline Stop反馈边界心跳缺口；不能因此宣称解释了先前所有并发失败。

同一有限profile补齐两个真实轮询槽、原Lease规则和原始事件引用。十三例及
全部替换反例专项通过，72.91秒；心跳反例覆盖foreign session、回拨received、
多延长一纳秒、applied/recorded不一致，以及取消后仍有后续实际轮询的非法序列。
完整原deadline与moving反馈反例继续作用于这些新增案例。日志
`/tmp/kinetra-secondary-stop-dev-tail-heartbeat-fixed.log`，严格clippy零警告；
最终增加独立心跳行为标记，冻结树重新执行整个双平台资格，目标72条标记。

完整愿景 goal 保持 active，总体工程估计仍约63%。真实 camera/hardware、其他
未证明 failure、认证及独立 CLI/host-replay 依赖提案仍待后续实施。

## 最终冻结验收（2026-10-04）

macOS fmt/check/clippy/test、protoc35.1生成一致性及12-crate架构元数据检查全部
通过。macOS/Linux 全工作区各 **1,676项/37组，零失败、零ignored**；原生 Worker
各 **69项**，独立验证器确认 **72条行为标记各出现一次**、无跳过。
Linux 原生 Agent26项、ONNX16项和普通原生模型监督入口回归通过。
两端均 RUST_TEST_THREADS=1，本次资格为串行运行；不宣称硬实时、并发负载
资格或已定位先前所有偶发拒绝。最终原生矩阵 macOS330.88秒、Linux336.61秒。

两端与当前 **537个源码SHA-256一致**。相对任务期限完整基线只变更两个既有
源文件 world_terminal.rs、vision_tests.rs；模型、RGB、proto、Cargo图和模板未变。
独立验证器退出零，报告 `/tmp/kinetra-secondary-stop-qualified-verification.json`；
脚本、source manifest和 `/tmp/kinetra-secondary-stop-qualified-{final,linux}-*.log`
及全部原失败/开发日志保留。十三例及后续取消/心跳全部正反矩阵在最终冻结树
两端完整通过，不完整前缀、错误原因和四策略最终原子矩阵继续拒绝。

独立的正常 supervisor 入口回归：macOS generation
`2f50840e469ec67b15fb47410dc2c562`、物理2305项；Linux generation
`39ef428d87c4f0d60dd6591ccf44aaef`、物理2413项。均 World3/校准1、
Completed/Verified、stationary、完整最终ACK、Clean/reaped；这些是正常入口
回归，不是精确心跳/取消注入案例。回放仍为 world-calibration-physical，
model_deployment=not_evaluated。

专用 Linux 容器
`b92228dd299ee0368ed9558af84cfa92b7482f63782a9aa395d71f0cb4c6eb92`
已停止、移除并独立确认不存在。失败case6的已退出owner48747遗留空目录
`/tmp/kvsm-48747-6` 经确认空且owner不存在后单独移除；没有删除失败日志或
历史录制。最终没有剩余kvsm根目录或本轮运行/验收进程。
完整愿景goal保持active；真实传感器/硬件、其他失败组合与并发问题继续推进。
