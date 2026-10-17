# V0.7 模型资源占用与授权过期分离

日期：2026-10-03。上一轮已完成显式仿真文件检查入口，是实际进展。本轮
检查资源生命周期，修复注册表把“授权过期”自动视为“占用已释放”的缺口。
完整愿景保持 active，整体工程覆盖仍估计约 62%。独立视觉驻留预算、视觉
资源 owner、独占仿真动作与三流监督进程闭环继续实施。

## 实际改变

已有 runtime/resource.rs 增加私有 LeaseRetention（Expiring /
UntilOwnerRelease），每个注册资源的有限 lease slot 在注册阶段预分配相应
状态；不增加通道、等待、全局状态、依赖或 crate。现有普通 acquire 的
自动过期行为不变。

公开 retain_model_resources(leases, owner, at) 只保留已经实际登记、仍在
原始授权窗口内的精确租约。检查固定 CPU/memory/execution 三角色：资源
不能重复，所有者必须相等，完整租约必须存在，时间可比且未过期。全套验证
通过后才修改保留状态；任一拒绝不会部分保留。没有新租约、新有效期、容量
扩充、重试、网络或动态工作队列。

保留的租约到达原始 deadline 后仍占容量；显式 expire 和新 acquire 的过期
清理都不能释放它。原始 ResourceLease::is_live_at 仍返回 false，模型租约
资格仍按原始窗口检查，晚结果不会获得授权。精确 owner 的 release /
release_bundle / release_model_resources 清除租约和保留状态；新普通租约
不会继承旧 slot 的保留状态。shared pool 只保留对应 holder 的单位，其他
已实际可回收的普通 slot 可以过期并复用。

acquire_model_deployment_resource 已默认保留它实际登记的独占协调租约。
已有 ModelDeploymentManager 的 load/upgrade/rollback/unload 通过此 API
调用，在同步 native 操作返回且观察/清理完成后按既有规则显式释放。时钟
观察失败导致尚待恢复的操作不会仅因 deadline 到达就被另一个执行重新
占用；原生调用不返回时也不能由 expiry 声称释放。此变化适用于既有普通
原生运动部署链路，视觉启动仍需组合独立资源预算与实际驻留 owner。

这是 reservation metadata 的保留，不是 CPU affinity、进程 RSS/cgroup
限额、原生终止能力或真实物理 RAM 的分配/释放证明。调用者必须在 native
进入前保留，只有确认实际工作或驻留已退役后才释放；无法确认的 native
清理仍需要包含进程的终止/回收。把租约字段交给模型不等于给它设备句柄。

## 行为证据

四项新增公开行为测试：

1. 保留的独占工作到独占 expiry 时授权失效但容量不回收；重新保留过期/
   异时钟租约拒绝，错误 owner 不能释放，精确释放后下一普通租约正常过期。
2. shared memory pool 的保留 holder 留存，另一个普通 slot 过期返回单位；
   总容量仍限制第三申请，实际 owner 释放后才能继续复用。
3. CPU/memory/execution bundle 的错误 owner、重复角色和缺失第二角色都
   在 mutation 前拒绝，其余角色仍能正常过期，证明没有部分保留。
4. 实际模型部署协调资源 API 默认保留；到 deadline 后 expire 不清除、
   新部署仍 Busy，只有显式原 owner release 后才接受下一次生命周期调用。

三个既有时钟恢复/错误 owner 故障测试此前用自动 expiry 来模拟协调资源被
抢占，现已明确：先验证 expiry 无法释放，再在同步 stand-in 已返回之后
显式移除原精确租约以注入丢失，再授予另一个 owner。它们原有的完整恢复
拒绝、backend 调用次数、其他 owner 不被释放和后续 retry 断言均保留。
故障注入不是生产中建议提前释放未清理的 Session。

四项新增是领域行为测试，不冒称新的真实 native 挂起实验。原有 native
worker/Agent/文件检查与普通监督进程已用最终源重新验证。

## 最终资格

macOS 完成 workspace/all-targets fmt --check、check、Clippy -D warnings、
tests、固定 protoc DTO 与架构元数据检查、worker/Agent example 构建。
Linux 在源码、缓存和固定 native 库只读、无网络/私有 IPC 的独占容器中完成
locked/offline workspace/all-targets check/tests/build，实际启动检查、
仿真文件检查、原生 worker、Agent26、ONNX 视觉和普通运动监督进程验收。

两端各 1,612 项独立测试 / 37 组 / 零 ignored；四项新增保留测试在两端
完整测试日志中逐项确认。worker 原视觉过滤仍为 26 项、20 组原生/录制/
交接/输入/入口标记；ONNX 视觉仍为原来的 12 项 native + 4 项输入行为
测试，Agent 仍为既有 26 项场景。普通原生运动监督进程仍报告
Verified / stationary=true / Clean / reaped=true。

独立验证 518 个源码/schema/模型/资产/配置 SHA 两端一致且与最终当前源
一致。本轮恰有四个编译源改变：resource.rs 与上述三个故障测试文件。
实际视觉文件成功/失败命令、旧记录不覆盖和完整输入/输出回读再次验证；
新入口仍 execution=unavailable，没有视觉物理 Receipt 或完整三流归档。

唯一 Linux 容器
 a8c48ebd0449d1b6fad966e4aa6ed3188721386402486a3d5fed4a0487779d7a
已停止、删除，最终独立 inspect 确认不存在。证据：

- /tmp/kinetra-resource-retention-qualified-mac-source-manifest.json
- /tmp/kinetra-resource-retention-qualified-linux-source-manifest.json
- /tmp/kinetra-resource-retention-qualified-verification.json
- /tmp/kinetra-resource-retention-qualified-final-*.log
- /tmp/kinetra-resource-retention-qualified-linux-*.log

不增加或认可原来仍待审核的 CLI→Agent / supervisor→runtime 依赖，不把
已实现的保留机制当作资源预算/模型驻留 owner 或整个愿景完成的证明。
