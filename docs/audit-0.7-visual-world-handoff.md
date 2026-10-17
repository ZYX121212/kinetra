# V0.7 原始视觉响应到 World 来源的有界交接

日期：2026-10-03。完整原始愿景继续 active，工程覆盖仍估计约 62%。上一轮实际
完成持久化前置与双平台验证，属于进展。本轮继续已认可的视觉 worker 集成，
修复原生任务响应到 World 发布之间的实际时间和原始请求绑定缺口。

## 缺口和实际变更

既有 WorldEntityCatalog.publish_visual_frame_with_full_recording 需要原始
BoundModelStateOutput.completed_at；它同时校验输入、投影、来源、校准、
有效期、原始角色及冻结配置，并记录来源帧。此前 VisionResponse 只带
observed_at、候选和输出摘要，原生完成时刻只在模型线程 journal 内，因此
正在服务的接收端无法构造保留原始完成时刻的领域输出。不能把 observed_at
当成完成时刻，也不能为此同步等待任务退出或读取记录文件。

VisionResponse 现在带有固定大小的原始 ModelStateTransportInput、原始完整
资源租约集合、可选捕获时刻和原生完成时刻。它们从正在执行的原始请求、成功
捕获证据和实际 backend 返回处取得；失败时缺席的信息不会凭空补齐。完整
概率仍在模型线程和记录文件内；响应不携带 RGB、张量、概率数据、Session、
设备或 actuator handle。当前响应 2,848 字节，请求 2,064 字节，均为固定 Copy
元数据，仍走启动时预分配的单飞队列。该尺寸不是公共网络帧上限或硬实时保证。

新增内部 bind_world_result 校验入口，在消费者实际决策时刻按原始信息构造
领域 BoundModelStateOutput。它只执行有界元数据验证，不打开文件、不调用
原生模型、不取 actuator handle、不等待任何其他线程：

- 必须为 Confirmed；MemoryOnly 和 Failed 都不能形成可交给 World 的输出。
- 原始 transport envelope 与配对请求逐字段相同，租约集合也必须保持原样；
  inference/execution 身份必须非零。原始期限、时间、字段 lineage 不能续期或换绑。
- 必须存在真实捕获、backend 完成和完整输出摘要，时间满足请求→捕获→完成→
  处理→响应观察→消费决策；时钟不可比和阶段矛盾得到具名拒绝。
- 在决策时再次检查取消、请求期限、状态/校准、准备张量和候选的独占有效期。
- 模型/版本、实际角色、原始校准、候选的准备信息/校准、任务实体、模型来源、
  相机来源和准备来源必须匹配独立 profile。
- 再按冻结模型要求核验原始角色租约，构造领域输出时使用实际完成时刻。

模型线程在发出 Confirmed 候选前也调用该校验，避免生产方交付缺失/矛盾的
成功信息。消费者仍必须在自己的决策时刻调用，不能把生产方检查等同于后来
的有效性。bind_world_result 不发布 World、不授予 authority，也不证明
Physical Receipt；SHA 摘要与 Confirmed 标志不代替实际执行和认证。

本轮只修改 vision_task、vision_recording、vision_tests；没有新增 crate、
模块目录、依赖、外部消息种类或协议版本。现有 --vision-check 仍为非动作检查，
不生成来源帧或开放视觉调用。

## 实际原生接收端验证

新增一项使用已审阅实际 native ONNX 的跨线程集成测试：

1. 启动真实 VisionTask 和显式持久化目录；在提交前创建固定容量 World 目录、
   三事件来源 recorder，以及已有 WorldMotionExecutionOrchestrator。
2. 独立绑定可信校准 owner/source，记录原始 Accepted 校准；这不授予动作权限。
3. 提交实际请求，从 single_flight 取得其原始配对响应，在当前控制时钟决策时
   重新绑定输出。响应真实完成时刻严格早于交付观察时刻，二者不混用。
4. 用既有 World 发布 API 实际记录 WorldVisualPublicationBound、WorldFrameEntity
   和 WorldFrameCommitted 三个来源事件，目录得到相同原始实体。
5. 将实际发布证据绑定到独立校准已接受的既有 World motion owner。owner 仍为
   Ready，物理事件数量为零；没有制造 PermitIssued、DeviceDispatch 或成功 Receipt。
6. 退出模型任务并确认原生卸载；检查 journal 原始捕获/完成与队列响应一致，
   只有原来四次 bulk 读取，不因 World 交接增加读取或重跑。

同一真实响应的拒绝矩阵覆盖 MemoryOnly/Failed、缺少捕获/完成/完整摘要、
不同原始请求、不同可信实体、取消、原始期限边界、响应观察早于处理以及捕获
晚于完成的矛盾信息。拒绝阶段不修改目录或记录器。完整输入/输出关闭重开和
所有既有持久化故障、原生迟到、容量及退出矩阵一并重新执行。

这证明模型线程结果可以通过有界控制端点进入既有 World 来源与准备好的
orchestrator；它没有把该测试组合宣称为已开放的生产视觉执行路径。World
来源和独立校准 recorder 在该接收端验证中仍为有限内存记录，尚未取得三流
文件同步确认，不用于物理动作。阶段一的原始数据同步确认不能替代这个门槛。

## 最终资格

macOS 完成 workspace/all-targets fmt/check/Clippy -D warnings/tests，固定 protoc
DTO 检查、依赖架构元数据检查和 worker/Agent example 实际构建。Linux 在源码/
缓存/native 库只读、无网络、独占容器中完成 locked/offline 全 targets check/
tests/build。两平台各 1,599 项独立测试 / 37 组 / 零 ignored；另行执行 21 项视觉
过滤测试，逐条独立核验全部 16 组原生/持久化/World 交接标记。原生库缺失后的
提前返回没有充当资格证据。

旧 --vision-check 在两平台实际执行成功。macOS 独立核验错误 artifact/缺 trust
均 code 2 且无成功输出。Linux 重新运行既有 Agent26 视觉原生矩阵、ONNX vision12
测试及普通运动 bootstrap 的 Verified/stationary/Clean/reaped。这些既有路径
不等于新的视觉子进程已经完成。

独立比较并核验 516 个最终源码/协议/模型/资产/配置指纹，两平台完全一致且
当前源不变。唯一最终 Linux 容器
7337bf8a92d8941f3dade6a912b31a05a1915987c9839237f08dff1ace09d268
已停止、删除，最终独立 inspect 确认不存在。证据：

- /tmp/kinetra-visual-world-handoff-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-world-handoff-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-world-handoff-qualified-verification.json
- /tmp/kinetra-visual-world-handoff-qualified-final-*.log
- /tmp/kinetra-visual-world-handoff-qualified-linux-*.log

## 后续仍在已认可范围内

新交接入口已在实际生产模型任务中校验，实际 World 接收和来源发布/owner 绑定
已在真实 native 跨线程验收中执行。尚需将准备好的本地 owner 与独占仿真设备、
实际资源 owner 和有限文件输入入口组合，并添加显式实体调用、持续命令/反馈/
安全停止、父进程退出，以及来源/校准/物理三流持久化门槛与监督进程归档。
随后按原方案重开联合回放和原生重跑。原始完整愿景、真实相机/现场校准/
物理设备资格及尚未关闭的可靠性工作不因本检查点缩小或被视为完成。
