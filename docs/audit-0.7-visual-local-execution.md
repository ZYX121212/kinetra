# V0.7 本地视觉仿真执行与三流回放

日期：2026-10-03。原始完整目标保持 active，整体工程覆盖估计约 63%。
这是按完整愿景范围作出的工程估算，不是测试通过率。已认可架构内的有限
本地运行模式实际接通视觉到仿真设备；监督会话和外部实体调用仍未接通。

## 实际行为

新增 --vision-sim-run，参数顺序与旧文件检查相同：五个绝对路径分别为
独立信任模板、冻结原生库、冻结 ONNX 模型、受支持 RGB 输入、新记录目录。
--vision-check 与 --vision-sim-file-check 保持非执行语义和原有成功输出。
运行模式只支持冻结 validation_00 输入及明确的仿真几何，不声称是真实相机
校准、硬件动作、外部 Agent 认证或硬实时控制。

启动先验证模板和资源要求，再使用既有 platform 系统身份来源为运行生成
独立 generation 与 Monotonic clock identity。原模板完整保存为 template.pb；
simulation.pb 保存新运行代际及明确的仿真校准版本/纪元，mode 只声明运行
类型，不冒充成功结果。零身份、身份来源错误及模板代际复用均拒绝。
身份采样发生在创建记录文件、模型线程或控制 owner 之前，无时间/PID替代。
非执行 Check 模式仍保留原历史代际，不需要身份采样。

实际图像采集、预处理、原生推理、完整输出记录和卸载均先于执行。原始
输入/全部 4096 项输出回读核验完成后，World/校准来源文件被保存、同步、
关闭、重新打开并独立重建。来源仍使用采集时开始的五秒有效期，不能用
文件完成时间或新的执行预算续期。任一准备步骤失败均不能进入执行。

World Skill 与 registry bridge 保留原实体选择、版本、场景修订、校准和
因果身份。Run 使用四秒任务预算。应用 authority 只授予约定的本地仿真
principal/session、World Skill/capability 及私有设备作用域；它不是由模型
产生的权限，也不是 socket/Agent 身份验证。外来身份在 authority/action
事件之前拒绝。准入另检查至少 100ms 原始来源剩余窗口供故障停止使用。

可信执行经过 authority、intent safety、有限 permit、policy、command safety、
私有 SimMobileBase、实际 observation、verification/receipt。每次决策使用
带时间、版本、来源和 50ms TTL 的设备反馈；原 World/校准选择在执行和
最终验证时再次检查。模型和调用者均没有取得设备句柄。

控制使用启动预分配的 4096 事件容量、最多 400 次 dispatch、最多 806 次
控制阶段转换和有限 permit 使用次数；现有运行时独立 Stop 保留容量不被
普通周期耗尽。周期戳来自实际本地 Monotonic 采样，仿真适配器在该逻辑时刻
应用命令；不把这些戳当作真实驱动分段延迟测量。10ms OS sleep 是普通线程
节奏，不是硬实时保证。循环不调用 AI、网络、文件或遥测；故障错误保留为
内联具名数据，先尝试实际 Stop/观测/终态结算，之后才分配报告包装。

成功要求实际到达、stationary 反馈与无 mismatch 的完成 receipt。任务过期
只会形成停止和非成功终态；冻结时钟不能导致无限循环。其他控制错误保留
原因，尝试受限取消并结算实际停止；停止结算失败保留双重错误，不声称
已经安全停止或记录完整。此入口只拥有进程内仿真器，没有物理设备。

## 归档

停止之后、控制之外，将实际物理事件与原 world-source.pb、calibration-source.pb
组合为 visual-episode.pb。文件 create_new、同步、关闭和目录同步之后再次
打开，逐条核对三流事件；CausalReplay 按外部配置重建并检查物理/World/
校准因果语义，回放阶段必须与 owner 实际终态一致。原始来源时间、时钟与
World 事件不被删去或改成普通坐标 Move。

失败终态也可保存完整归档，仍返回失败；无事件、证据丢失或非完整物理
记录不能成为完整归档。已有文件不覆盖。成功输出只在实际 Verified、停止
和归档回放全部通过后发出；部分文件和模式声明都不代表成功。

完整输出/raw 文件已在控制前独立核验。此轮独立 Agent example 回放评估
范围为 World/校准/物理三流，未把 result.pb 的 attempt 格式冒称成 SDK
output-metadata 格式，也不声称该命令完成 native rerun 或部署/资源历史回放。

## 最终验证

新增四项实际原生行为测试：

- 实际 Monotonic 节奏到达/停止，保留原选择，三流保存重开并因果回放，拒绝覆盖。
- 在原生来源纪元内注入任务到期，实际仿真 Stop、非成功终态、原始来源不续期。
- 冻结决策时钟，有限周期耗尽后保留取消/实际 Stop 的终态和完整回放。
- 外来 principal/session 被拒绝，未产生权限、动作或完整物理归档。

另有两项身份行为测试验证 Run 的独立 clock/generation、Check 历史兼容及
零/模板身份拒绝。故障注入不冒称真实经过其注入时长。

最终 macOS fmt --all -- --check、check --workspace --all-targets、
clippy --workspace --all-targets -- -D warnings、test --workspace --all-targets
全部通过；固定 protoc 35.1 DTO 与十二个 crate 的依赖元数据检查通过。
Linux 使用固定镜像、只读源码/cache/native、无网络、私有 IPC，完成
locked/offline 全 workspace/all-targets check/tests/build 和实际运行验收。

两端各 1,638 项独立测试 / 37 组 / 零 ignored；视觉过滤各 44 项，原有
29 组及新增四组原生标记逐项出现且无原生跳过。Linux 既有 Agent26、
ONNX 视觉16与普通运动监督进程继续通过；普通运动仍 Verified、stationary、
Clean/reaped。这些既有监督结果不被当作视觉监督验收。

两个实际 --vision-sim-run 进程均正常成功，独立 Agent example 分别回放：

| 平台 | 运行代际 | 物理事件 | World | 校准 | 回放 |
|---|---|---:|---:|---:|---|
| macOS | ab61b0099f268ca0ca5228f3c413fcb9 | 2219 | 3 | 1 | Completed / Verified |
| Linux | d577d740b22d975411d4f11ef0e6823f | 2318 | 3 | 1 | Completed / Verified |

两次代际不同且均不复用模板代际。真实 Run/Check 入口的已有目录、错误 RGB、
错误模型、缺失模板及错误参数均以失败码拒绝且没有成功输出；完整成功记录
再次核对字节指纹未被覆盖。RGB、张量预处理和全部输出长度逐项验证。

522 个编译源/schema/模型/资产/模板指纹在两平台与最终当前源一致。相对
实体提议基线仅改变 main、vision_bootstrap、vision_file、vision_motion、
vision_tests 与新增 vision_execution 六项。普通执行文件位于已认可的
vision_motion 职责内；没有新 crate、依赖、schema、供应商、相机或网络边界。

初次双平台验收后，身份审查发现 Run 复用检查模板的固定身份；补入系统
身份采样后重新完成全部最终验收。前一次产物留作历史，不计作最终证据。
最终资格任务均已终态。容器
cd00cfb22b80b17bcbc76ebdb87dc0bd37ee22f74b49b789ad728f57cd8513df
已停止、移除，并由独立检查再次确认不存在。最终证据：

- /tmp/kinetra-visual-local-execution-fresh-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-local-execution-fresh-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-local-execution-fresh-qualified-verification.json
- /tmp/kinetra-visual-local-execution-fresh-qualified-final-*.log
- /tmp/kinetra-visual-local-execution-fresh-qualified-linux-*.log
- /tmp/kinetra-visual-local-execution-fresh-qualified-mac-run-recording-path
- /tmp/kinetra-visual-local-execution-fresh-qualified-linux-run-recording

## 仍需实施

Supervisor/WorkerSession 尚未有实际 World 调用分支、视觉能力广告、视觉模式
启动/退出监督及完整三流转交。普通 EvidenceBatchAccumulator 仍按坐标
MotionIntent 和 Simulation clock 验证；后续必须显式接纳 World 事件及真实
源时钟，不能删改历史来获得原验证器的成功。公开 Agent 到该 worker 的
会话绑定、持续视觉/多实体更新、模型部署/资源历史联合归档、真实硬件与
其他愿景项仍继续推进。独立 CLI→Agent、Supervisor→runtime 依赖提案保持
原状态；此次没有改变这些依赖方向。原始目标不缩减为本地仿真里程碑。
