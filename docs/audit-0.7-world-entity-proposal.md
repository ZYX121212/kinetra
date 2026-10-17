# V0.7 实体请求接入本地 World Skill 提议

日期：2026-10-03。原始完整目标 active，整体工程覆盖仍估计约 62%。本轮
把上一轮实体-only 请求接到已准备的 owner 和 World Skill，不声称已经
完成监督调用、authority、物理动作或三流监督闭环。

## 实际实现与范围

VisionWorldOwner 启动时预分配一项 CapabilityRegistry，登记自己独占的
SimMobileBase 作用域，创建独立的 WorldMoveToSkill 和静态 descriptor。
这份注册表仅用于本地可信 Skill 桥接，尚未通过外部 discovery 广告新能力。
没有新增 crate、模块树、依赖、schema、传输或 public Agent 依赖。

propose_request 接收经过验证的 WorldMoveToInvocationRequest 和调用者
建立的因果身份/实际决策时间。它拒绝配置以外的实体，从已经保存、回读、
独立重建且仍有效的本地目录取得原始完整选择。请求不携带坐标，方法不
允许用调用参数替换 geometry、source、version 或 scene revision。

实际 owner 仿真设备 Health 参与 CapabilityEvidence，生命周期和模式来自
本地仿真组合。Capability 期限取原始实体与校准期限的较早值，不延长任何
原始时间；任务绝对 deadline 严格等于本次 invoked_at 加请求有限预算。
WorldMoveToSkill 再检查选择/能力期限并形成 typed WorldMotionIntent，
WorldMotionSkillBridge 根据登记 scope 派生 device identity，保留原始
Invocation/Execution/Intent/Principal/Session 身份、选择和请求时间。

调用 context 只是调用者已建立的元数据，不是 credentials、认证或 authority
decision。返回值是 WorldMotionSkillRequest，不是 permit、命令或设备句柄。
此方法当前供启动/应用阶段使用，沿用具名启动错误包装；不声称它已经是
无分配硬实时 API。模型线程没有取得 owner、Skill 注册表或仿真设备。

现有 --vision-sim-file-check 在成功重开来源后，用配置实体、100 毫秒固定
预算和本次实际时间走上述真实生产提议路径；其固定身份是内部有限仿真
检查作用域，不冒称外部 Agent/session 的授权。生产代码核对返回实体。
提议未转入 authority/执行器，没有调用 device command。来源文件仍是
两份启动前缀，物理事件保持零；入口仍输出 execution=unavailable。

## 验证

新增两项实际原生测试：

- 实际 native 输入/输出及 World 发布后，保存确认之前提议拒绝；完成保存/
  回读/独立重建后提议成功，逐项核对原始 selection、五类因果身份、invoked/
  requested 时间、精确原始任务预算以及由 registry 派生的设备 identity。
- 外来实体拒绝；短请求可以提议。在原始来源独占到期前一秒注入决策时间，
  五秒请求因延长期限拒绝，同一时刻短请求仍可提议；到期后拒绝并锁定准备
  状态，时间回退不能恢复。此为确定性决策时间注入，不声称真实经过该时长。

初次预检查错误地假设旧 native fixture 的来源为五秒；实际独立 descriptor
是二十秒，因此五秒预算在当时合法。依据真实来源原始期限修正故障注入，
没有缩短来源、修改生产约束或把初次失败计作最终通过。

macOS 全 workspace/all-targets fmt --check、check、Clippy -D warnings、tests，
固定 protoc DTO/架构元数据检查和 worker/Agent example 构建通过。Linux
在只读源码/cache/native、无网络/私有 IPC 容器中完成 locked/offline 全
workspace/all-targets check/tests/build，真实模型检查、有限文件入口、native
worker、原 Agent26、ONNX 视觉及普通运动监督进程均通过。

两端各 1,632 项独立测试 / 37 组 / 零 ignored；另行视觉过滤各 38 项，
29 组原生/记录/来源/提议标记逐项一致且无原生跳过。Agent 仍为既有 26 项，
ONNX 视觉仍为 16 项；普通运动 Verified / stationary=true / Clean /
reaped=true。它们不证明本次文件提议已经驱动视觉运动。

521 个编译源/schema/模型/资产/配置指纹在两平台与最终当前源一致，相对
上一轮恰改变 vision_motion、vision_file、vision_tests 三项。旧协议五项
边界测试、全部来源重建/时效/持久化/驻留矩阵重新验证。真实成功/失败命令、
完整文件回读及旧目录不覆盖再次核对。

所有资格任务均已终态；本轮 Linux 容器
45d0e6c02dee9d5fd183b1da365a58d7b723793db46f174d57b33b19f800e6cb
已停止、移除，并经独立 inspect 确认不存在。证据：

- /tmp/kinetra-world-entity-proposal-qualified-mac-source-manifest.json
- /tmp/kinetra-world-entity-proposal-qualified-linux-source-manifest.json
- /tmp/kinetra-world-entity-proposal-qualified-verification.json
- /tmp/kinetra-world-entity-proposal-qualified-final-*.log
- /tmp/kinetra-world-entity-proposal-qualified-linux-*.log
- /tmp/kinetra-world-entity-proposal-qualified-mac-recording-path
- /tmp/kinetra-world-entity-proposal-qualified-linux-recording

## 下一步的实际缺口

当前 Supervisor 入口与 EvidenceBatchAccumulator 仍只处理 Move/Gripper。
其成功验证要求坐标 MotionIntent 的事件形状，保留器要求执行事件为
Simulation clock；视觉来源当前使用真实 Monotonic clock。后续组合必须
显式保留 World 提议/检查/命令见证与原始时钟语义，不能删去 World 事件、
把坐标补造为普通 Move 或改写历史视觉时间来获得既有成功结果。

继续在已认可的 platform/worker 边界实现独立 World 调用与证据状态，再
走 authority、intent safety、policy、command safety、device、实际停止
verification/receipt 与完整来源/校准/物理/资源归档。原始目标保持完整。
