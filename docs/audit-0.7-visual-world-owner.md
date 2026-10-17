# V0.7 视觉 World 所有者与独立来源记录

日期：2026-10-03。完整原始愿景保持 active，整体工程覆盖估计仍约 62%。
本轮完成已认可的 World 所有者启动准备与两份来源记录；尚未完成视觉驱动
运动、显式外部 World 调用或来源/校准/物理三流监督闭环。

## 实际实现

在已认可的 worker 模块树中实现 vision_motion.rs。VisionWorldOwner 独占
WorldEntityCatalog<1>、WorldMotionExecutionOrchestrator、独立校准接受历史、
有界来源记录和停止状态的 SimMobileBase。它只暴露启动准备、候选交接、
持久化及有效实体选择，不暴露设备句柄、intent、permit 或动作调用。

现有 --vision-sim-file-check 在实际模型任务启动前创建该所有者，以原
独立配置创建校准来源，接受时刻取该次实际单调时钟；校准自身的原始版本、
来源、观察时间和独占有效期保持不变。显式 simulation.pb 的新仿真配置仍
在 prepare_configuration 中生成并保存，历史 template.pb 保持原样；不把
这一配置称为现场或摄像头校准。

接收实际原生响应后，所有者重新验证原始配对请求、租约、已持久化输入/
输出状态、来源角色、真实完成时刻、时序和有效性。未录制或不匹配响应
保留具名 WorldCandidate 原因，当前准备失败后不能通过重试恢复。使用
既有完整帧发布接口原子记录三项 World 来源事件，再绑定独立校准 owner。
此时仅处于 AwaitingPersistence，不能取得目标选择。

模型线程取消并成功卸载，完整原始输入与全部 4,096 个输出位值完成既有
回读校验后，启动应用层独占创建 world-source.pb、calibration-source.pb，
分别写入、flush、sync、关闭并同步目录。随后独立重开完整三项 World
来源事件和一项校准来源事件，比对完整原始事件及 runtime/generation。
回读结束使用实际当前时间再次验证原始来源有效性、校准接受历史和校准
有效期，确认执行器仍为 Ready、物理事件数为零，并读取仿真反馈确认静止，
才转为准备成功。后续选择也再次复查，失败锁定当前准备状态。

任何写入、同步、回读或有效性失败均不能产生准备成功；部分文件保留供
核对，create_new 拒绝覆盖旧记录。Ready 状态不表示动作已执行；这里的
静止反馈是尚未移动的仿真启动观察，不是运动后停止的物理 Receipt。
所有文件访问、归档 Vec 转换和同步均发生在启动应用层，尚无活动控制循环；
控制元数据发布使用现有预分配有界目录和事件存储，不等待文件或模型。

## 协议和边界

为现有 WorldSourceArchive<E> 增加独立 encode/decode/read_from/write_to。
复用现有 World DTO 和 sealed checksum 格式，没有新增 schema、crate 或
依赖。遵循既有事件/总字节上限，读入最多上限加一个拒绝探针；解码要求
canonical sealed/body/nested events、checksum、合法版本、来源身份、顺序、
时间和完整帧提交。写入/flush/读取保留原始 I/O 错误。checksum 不是认证，
来源记录的成功解码也不代表完成与物理执行的因果联合验证。

两份文件是启动来源前缀，没有伪造物理事件或完整 VisualEpisodeArchive。
执行器的物理记录保持零事件，因此不能声称这次入口已有三流动作归档。
现有 mode 及成功输出仍明确 execution=unavailable；没有新增外部视觉
请求、控制线程、相机权限、网络或物理硬件。MuJoCo shared 模式仍不组合
此模块。所有既有依赖方向、元数据和公共 Agent 边界保持不变。

## 新增行为验证

共新增七项测试，已有实际文件入口测试也增加来源文件回读断言：

- World 独立格式完整往返保持历史、runtime、generation、Episode/Execution
  与 canonical 字节；拒绝校验破坏、截断、未知字段和容量不足。
- World 独立 I/O 限制无尽输入，零容量先拒绝，读取/写入/flush 错误保留
  原始原因。
- 实际原生响应必须先完成来源文件同步/关闭/重开才可返回实体选择；保留
  原始 native 完成时间，来源原始独占到期后拒绝，时间回退也不能恢复。
- 校准文件已存在时实际持久化失败，旧内容保留，部分 World 文件保留，
  当前准备永远不能返回目标或重新持久化。
- 已录制的真实响应被改为 MemoryOnly 时保留 Persistence 拒绝原因；随后
  使用原响应重试也不能恢复，未生成 World 来源文件。
- 在持久化结束的时间回调注入原始独占到期点，即使两份文件已存在仍拒绝
  选择。这是确定性的时间边界注入，不冒称真实经过五秒或新增挂起实验。

原 native 任务、取消/延迟/容量/失联、资源驻留、World 交接、完整原始字节
与概率留存矩阵均重新运行。模拟设备静止检查由生产 owner 每次准备/选择
执行；没有调用运动命令，不把测试中的实体选择当作动作验收。

## 最终资格与证据

macOS 完成 workspace/all-targets fmt --check、check、Clippy -D warnings、
tests、固定 protoc DTO 检查、架构元数据检查和 worker/Agent example 构建。
Linux 在只读源码/cache/native、无网络、私有 IPC 容器中完成 locked/offline
全 workspace/all-targets check/tests/build，以及真实 --vision-check、文件
入口、native worker、原 Agent26、ONNX 视觉和普通运动监督进程。

两端各 1,623 项独立测试 / 37 组 / 零 ignored；另行视觉过滤各 34 项，
25 组原生/记录/World/输入/驻留/所有者标记逐项一致且无原生跳过。
Agent 仍是原有 26 项，ONNX 视觉仍是原 12 项 native 加 4 项输入捕获；
普通运动结果仍为 Verified / stationary=true / Clean / reaped=true。
这些旧运动验收不是本次视觉文件入口已经驱动动作的证明。

520 个编译源/schema/模型/资产/配置指纹两端与当前源码完全相等。相对上一轮
改变 bootstrap/task/recording/file/tests/main，新增 vision_motion，并改变
protocol episode_archive 实现与测试，共九项输入。真实成功/失败命令、
原目录结果不覆盖、完整文件回读以及两份来源文件存在均再次核对。

所有资格任务已终态；本轮拥有的 Linux 容器
72727dea1e4f1a1e4642b544582e394375430fbbfd4886f8d8270315df4970b4
已停止、移除，并经独立 inspect 确认不存在。未把观察超时当作测试终态。

证据位置：

- /tmp/kinetra-visual-world-owner-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-world-owner-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-world-owner-qualified-verification.json
- /tmp/kinetra-visual-world-owner-qualified-final-*.log
- /tmp/kinetra-visual-world-owner-qualified-linux-*.log
- /tmp/kinetra-visual-world-owner-qualified-mac-recording-path
- /tmp/kinetra-visual-world-owner-qualified-linux-recording

后续按已认可方案接入显式实体调用、完整可信执行/停止反馈、资源历史和
三流持久化，再完成真实监督子进程闭环；原始完整目标不以这一启动子步骤
缩减或标记完成。
