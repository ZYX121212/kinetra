# 0.8 Brain 会话的原任务前缀与物理历史接入

日期：2026-10-06。继续落实已认可的 0.8 原任务记录方案，沿用既有 worker / supervisor / 模型适配器边界，没有新 crate、目录架构、依赖或依赖方向。

## 实际改变

前一模型记录阶段保留规范化请求、响应和工具结果，但 Brain worker 会话尚未保存自己的原任务转换与物理子档案。本轮把既有原起点、原转换编码、独立原物理重放接入该实际会话。

`kinetra-supervisor --brain-sim ... --record-directory ABS_NEW_DIR` 保留原模型记录文件的位置，同时在其 `worker` 子目录保存 worker 原证据。worker 启动先声明原身份；supervisor 创建任务绑定的模型记录器，再发出 `record` 初始化指令。worker 独占保存原测量 home 的 `origin.pb`，保存空任务前缀并重放核对后回应准备完成。supervisor 在专用阻塞线程重新打开原起点，独立核对原 task/session、单调时钟、runtime/generation 和原目标，全部通过后才开始模型请求。文件读取最长等待五秒，不位于控制循环；超时不证明阻塞工作线程已退出。

standalone worker 接口为：

```text
kinetra-worker --brain-sim-session [--evidence-directory ABS_NEW_DIR]
```

指定保存目录后，`record` 必须先于查询、预算申请或动作；尚未完成记录初始化时，`stop` 和父进程失联仍能结束无动作会话。新目录和已有前缀不得复用或覆盖。

每次成功的 model 预算申请、状态/进度查询、动作结算和停止回应，在无 active 设备步骤时保存 `session-prefix-N.pb`，完整编码全部 accepted 转换、独占发布、同步关闭重开，并结合独立重开的原物理结果重建历史，逐条重新编码比较完整字节。反馈加入 `task_prefix` 和 `world_source_count`，原模型工具结果因此保留对应任务前缀引用。正常 EOF 另保存原终态前缀，读取或关闭不重取任务时限、不重发许可、不重放设备动作。

已有 World 来源时另存 `world-prefix-N.pb`，完整原事件/计数、runtime/generation、时钟及有效期都保留，同步关闭重开后进行完整字节比较和来源历史校验。零 World 事件不构造虚假的 World 档案，初始准备反馈明确计数零；原协议要求非空 World 档案的验证没有放宽。物理步骤仍保存原 `step-N.pb` 和结算时原 `task-prefix-N.pb`，沿用独立 sealed World/physical outcome 及完整转换逐字节比较。

会话输入仍限 64 条、单条 128 字节、队列容量一；语义检查点最多 66 个，World 来源容量 256，物理储存仍按原最多六次尝试分配。不在 active 控制步骤中写文件、等待模型或刷新来源。默认未保存的接口保留原输出；机械资格入口保留原日志和三个前缀行为。

运动中收到不允许的第二条命令时，先执行原受控停止、观察、验证和任务结算，再保存原停止历史并报告失败；不再直接退出而跳过真实停止/结算。错误解析、过期任务、过时调用上下文和重复初始化在无运动时保留原停止任务前缀后失败。记录冲突使入口失败，不回应预算申请成功、不接纳下一步，原冲突文件保留。

## 行为证据

四项新增实际子进程测试覆盖：零动作的原预算、World 查询及停止记录重新打开；三个真实持续 Sim 动作的三份原物理档案及完整任务终态；运动中异常命令的原停止、静止、结算、失败退出和保留档案；前缀发布冲突保留原文件并阻止后续回应。三步固定刺激任务保存 18 条原转换，最终 EOF 前缀与最后目标满足时的完整原档案字节相同，没有重取目标时间或执行。这里的固定刺激是机制测试，不是真实模型自主选择证据。

新增 supervisor 测试以独立原起点文件验证相同身份/时钟/目标通过，外来 task、时钟或目标不能进入后续模型调用阶段。既有无效启动信息的停止和回收测试继续通过。

首次实际会话测试发现保存原起点时沿用了机械资格提示，将其写入单行 JSON 会话流；四项新测试失败，原日志 `/tmp/kinetra-session-capture-focused.log` 保留。现在会话使用无控制台提示的原起点保存方法，机械资格入口保留原提示。后续六项 Brain 子进程测试与 supervisor 三项记录测试均通过；严格目标检查通过。初次编译检查日志亦保留，没有用通过日志覆盖失败证据。

## 全工作区资格

冻结副本 `/tmp/kinetra-brain-task-prefix-source` 的 969 个原文件在资格期间保持字节不变。macOS 必需的 fmt、全工作区 all-targets check、clippy -D warnings 和 test 全部通过；Linux locked/offline 全工作区 check/test 通过。两平台各 1,859 项、45 组，零失败、零忽略；原 91 个 native 标识在各完整测试日志中各一次。四项新实际 Brain 子进程案例、六项既有转换编码、九项运行时重放、四项协议存储、八项模型记录以及 supervisor 三项记录检查均通过；设备拥有者原 187 项测试保留。

Linux 原多场景退出回归、视觉 Check/Run/公开监督入口、SDK 完整 4096 项输出位模式检查、档案回放与原事件检查均通过，原 13 类通信回执故障继续通过，档案已经导出。612 个 Rust/proto/模型/训练输入与同一冻结副本匹配。13 crate 架构检查在冻结副本通过；Cargo.lock、依赖版本、features 和依赖边未改变。两套资格一次完成，容器 `c70d89b73650b871660b56fa810055d16d5280cfacbf830385e735582c78e937` 已停止、移除，独立复核确认不存在。

原资格和日志 hash：`/tmp/kinetra-brain-task-prefix-qualification.json`；Linux 原输入 manifest：`/tmp/kinetra-brain-task-prefix-qualified-linux-source-manifest.json`；独立复核：`/tmp/kinetra-brain-task-prefix-independent-verification.json`。macOS 完整 test 日志 SHA-256 为 `a9cc5b0dfbf03e0d411ace822eb7c6b167b9d3cd7f529bfcfdb7be8037ea7261`，Linux 为 `9df11eecf69dc798e5d1d7a01d15f5b325dacddcd8e8a343ab853763c8a089ed`。复核时当前代码与资格输入相同，只增加本轮文档；新审核说明在资格之后形成，没有算作被编译或测试的输入。

supervisor 的 Brain 入口文件 515 行，其中包含记录测试；本次审视仍是同一个开发会话的启动、组成、原根核对和进程收尾，领域目标构造/验证仍使用 core，物理结算在 worker。没有为控制行数拆出新架构边界。

## 尚未完成的范围

本轮把正常 accepted 转换、查询 World 来源、停止、结算和实际子档案放到同一模型记录目录，并让原工具反馈指向保存的前缀。这仍不是完整生产任务 journal：尚需把原模型 admission 与物理 InvocationId 建立不可变直接绑定，保存并验证全部拒绝输入，提供整个模型/任务/World/物理组合档案的独立公共重开入口，以及认证原生产者。原纯桥接拒绝的空物理尝试、发生在物理 admission 或 tick 内部的其他错误仍不能借本轮正常会话案例宣称完全捕获。

独立文件校验/回放不是生产认证。重复模型调用拒绝尚不是跨进程原回执重发协议，记录重开不恢复原权限。源码检查还确认，`AutonomousSim::start_step` 目前检查目标属于原三实体范围和任务阶段，但尚未在物理 admission 前根据已验证 visited facts 拒绝重复目标或提前 home。现有 supervisor 提示模型使用 remaining_targets，不能代替可信 worker 拒绝；这一条 0.8 已认可要求应作为下轮优先补齐。现有通过测试不证明该要求已经满足。

真实 GPT 多步目标及可恢复失败、Memory、实机、真实相机和学习验收继续保持未完成；整个愿景 goal 仍活动。


后续已落实上述优先目标检查，见 [动作前目标约束](audit-0.8-goal-admission.md)。
以原验证事实在实际新物理步骤前拒绝重复目标和提前 home；本文件此前的资格统计
保留其当时冻结范围，不以新的结果倒写旧检查点。
