# 有限视觉仿真监督入口

已认可的视觉进程方案提供 `kinetra-supervisor --vision-sim`，独立启动并监督
`kinetra-worker`。这是冻结合成 RGB 的仿真路径；没有真实相机或硬件资格。
模型只在 worker 中加载，监督入口不接收设备句柄。

## 运行

先构建既有 worker、supervisor 和独立 Agent SDK 回放示例：

```sh
cargo build -p kinetra-worker -p kinetra-supervisor
cargo build -p kinetra-agent --example episode_archive
```

所有六个参数都必须是绝对路径，顺序如下：

```text
kinetra-supervisor --vision-sim WORKER TRUST NATIVE_LIBRARY ONNX FROZEN_RGB NEW_RECORDING_DIRECTORY [--entity 32_HEX_DIGITS] [--duration-ms INTEGER]
```

记录目录的父目录必须已存在，记录目录必须尚不存在；不得复用、覆盖或从旧
Episode 生成可信启动配置。独立配置限定 runtime、模型/资源、视觉解释、校准、
实体和运动约束。未提供可选参数时，监督入口选择配置中的 EntityId，任务期限
为四秒。`--entity` 接受恰好 32 位的非零十六进制标识（不带 `0x`）；
`--duration-ms` 接受 100–5000 的整数毫秒，两个参数可以独立提供、顺序不限。
标识只是选择请求；当前单地标 owner 仍只接受可信配置中实际存在的实体。
修改任务期限不会延长来源、校准、授权或租约。当前冻结文件来源有效五秒，
还需要独立停止余量，因此五秒请求虽符合协议格式，仍可能在动作前被拒绝。
短期限可能产生经过实际停止
验证的失败结果，不能因此宣称任务成功。重复、缺值、越界和未知选项在启动
worker 前拒绝。此模式不接收坐标、张量或校准覆盖参数，也不接受普通运动
模型模式的参数。

仓库提供已冻结的输入：

- `crates/kinetra-worker/tests/vision_check_trust.pb`
- `crates/kinetra-onnx/resources/visual_landmark_v1/landmark_rgb_v1.onnx`
- `crates/kinetra-onnx/resources/visual_landmark_v1/validation_00.rgb`

将这些文件、已构建的 worker 和本机已审阅的原生 ONNX 库解析为绝对路径后传入。
该配置的历史 generation 不会复用为本次执行 generation。模型、输入和校准
的冻结检查、时钟准备、实体可用性和入场前原始 proposal/grant/lease 检查仍由
现有生产启动屏障和 owner 执行；通过参数检查不能证明推理或物理成功。

## 结果和原始记录

入口等待生产 monitor 检查完整原始事件，完成最终精确 ACK，然后关闭和回收
worker。输出分别报告物理结果与进程收尾：

```text
visual_recording=... exit=Clean reaped=true stream_complete=true final_ack=true
visual_execution=Verified generation=... execution=... events=... stationary=true
```

成功启动后另输出 `visual_request_entity=... max_duration_nanos=...`，供核对
实际提交的选择和期限；这条请求信息本身不证明执行成功。

只有完整验证的物理成功且正常完成收尾时退出码为零。可信终止结果打印
`visual_execution=Terminated` 和原始原因，退出码为二。已声明任务期限到达也
可返回原 Failed/DeadlineExceeded：必须有完整独立停止证明；普通 Stop 已
发生不能抹掉最终验证超时。见[任务期限验收](audit-0.7-visual-task-deadline.md)。
任务超时已经开始安全停止后，原心跳或后续取消/关闭/会话失联也可能被记录。
有限反馈边界上的合法心跳必须遵守原lease规则，AlreadyStopping不能改写原
Failed原因或再下发Stop；完整原记录通过独立验证后才最终确认。见
[后续请求验收](audit-0.7-visual-secondary-stop.md)。
最终回执被拒绝时，WorldEvidence错误保留具体回执门槛和原解码错误链；
未通过的回执不能建立物理结果，也不返回最终确认。发送端原执行失败且终止
证明拒绝时，worker错误同时保留这两个原始原因；后续清理失败独立保留，不能
覆盖它们。监督者是否保存子进程错误输出仍取决于原诊断配置，本轮未新增
父端诊断交付协议。见
[发送端错误保留验收](audit-0.7-visual-terminal-proof-errors.md)以及
[回执诊断验收](audit-0.7-world-receipt-diagnostics.md)。
启动失败、证据中断或
收尾失败也退出二，不能把缺少结果称为成功。`final_ack=true` 要求非空原事件
序号、完整事件流和最后确认序号相等，两个空序号不构成确认。

任务期限预留的停止时间有有限范围。如果控制决定延后到原许可已经到期，
`FallbackUnavailable` 不能称为设备已停稳；归档和失败结果不能替代实际停止
证明。运行时保持原权限边界，也不能替代驱动保护、硬件急停或安全PLC。见
[来源/授权期限边界验收](audit-0.7-visual-source-grant-boundary.md)。

视觉模型现由已有部署管理器在模型线程内加载、检查健康状态并卸载。加载记录
同步后才报告就绪，卸载记录关闭后才完成任务清理；`attempts/deployment.stream`
保留独立、有界的模型加载/卸载历史。它与物理Episode不同，默认三流回放
不评价这条部署历史；下面的显式选项接通联合校验。见
[受管理视觉模型验收](audit-0.7-managed-visual-model.md)。

worker 保留原始输入/准备张量/完整原生输出，以及 World、calibration 和物理
三流、启动 template、实际 simulation 配置、入场前 preparation。失败可能留下
不完整记录；目录存在本身不证明归档完整。入口不会自动删除这些失败证据。

## 独立回放

在执行结束后，使用既有 Agent SDK 示例：

```text
episode_archive --visual RECORDING/visual-episode.pb --trust RECORDING/simulation.pb
```

此模式离线联合检查三流，报告 `visual_replay=Completed` 或 `Terminal`。
`Terminal` 回放中的 `verification=Some(Verified)` 表示终止所需物理证明已
核验；应结合 `task_termination=Some(Failed { ... })` 阅读，不能将它解释为
任务成功。

可信配置应来自独立启动配置和已核对的本次启动转换；从待验证 archive 自动
生成配置不能建立可信预期。模型部署历史不属于此三流回放范围，结果中
`model_deployment=not_evaluated` 应保持原义。

显式增加原始有限 worker 部署流及原始推理结果：

```text
episode_archive --visual RECORDING/visual-episode.pb --trust RECORDING/simulation.pb --deployment RECORDING/attempts/deployment.stream --attempt RECORDING/attempts/attempt-0/result.pb
```

此模式要求完整footer、独立部署Episode/资源与原generation、成功加载/卸载，
以及每个视觉发布与原始候选完全一致。原始请求至原生完成的区间内必须选择
同一活动版本，物理Skill调用须在卸载后。通过后报告
`model_deployment=verified_original_interval`；缺失或截断历史不能获得这一结果。
它不验证原始输出文件字节，不重新执行模型，也不证明当前健康、文件真实性
或升级/回滚历史；可结合已有独立输入/输出验证。
见[部署联合回放验收](audit-0.7-visual-deployment-replay.md)。

通用 CLI 的视觉回放整合及 supervisor 自身的 runtime 回放依赖仍属独立待认可
提案；本入口复用现有 core/platform/protocol 依赖，回放由独立 SDK 示例执行。


可信入口的心跳出队先于本次决策时间采样，防止合法本地接收落在旧样本之后
而被误判未来。原接收时间、来源有效期和授权/租约/任务期限保持原值；真正
未来的记录仍拒绝。见[采样顺序验收](audit-0.7-visual-ingress-clock.md)。
原并发EOF根因尚未证实，见[诊断保留验收](audit-0.7-visual-session-diagnostics.md)。

## 原始文件的离线原生重放

在录制进程关闭之后，既有 worker 入口可以独立读取原始有限记录，重新加载
同一冻结模型并重跑：

```text
kinetra-worker --vision-sim-replay TRUST NATIVE_LIBRARY ONNX ORIGINAL_RECORDING_DIRECTORY
```

四个路径均须为绝对路径。TRUST 是独立核对的本次仿真配置；本仓库有限路径
可以使用经过原启动转换核对的 `RECORDING/simulation.pb`，不能从待验证归档
生成可信预期。原历史 template generation 不能替换本次执行 generation。
原生库仍须为已审阅的匹配平台库，不支持随意的动态库或现场模型。

重放先核对三流及唯一视觉发布，再联合检查原 `request.pb`、`input.pb` 和
`result.pb`，读取摘要命名的 RGB/准备张量与完整 `output.f32le`。重新加载模型
时校验独立 artifact 摘要和固定已知答案；重新计算的 4096 个概率值必须各自
32 位完全一致，完整投影也必须一致。输出中的
`complete_probability_bits=4096` 指 4096 个概率值分别逐位比较，不是 4096 个
二进制位。缺失、损坏、不同输入/模型/候选或重新计算摘要但改变的输出都不能
获得成功结果。此入口不创建、覆盖或追加录制文件。

原始采集、完成和处理时间保持原值；模型健康上下文是显式离线逻辑上下文，
不能用它证明当前来源新鲜度、推理耗时或现场模型就绪。重放使用新的独立任务
驻留预留，卸载并释放本次原生对象后才释放预留；它不是实际进程内存限额。
它没有设备、World 发布、socket、动作授权或新的执行。

`archived_physical_phase=Completed` 或 `Terminal` 报告原归档的结论。任务期限
失败记录也可重现相同视觉输出，`Terminal` 不会因此变成任务成功。退出零
只表示离线重现通过。原部署加载/卸载的时间区间仍由上述独立 SDK 显式联合
回放检查，本入口保持 `model_deployment=not_evaluated`。

## 查看原始事件

独立 SDK 示例可以在完整可信联合回放之后，打印三条原事件流：

```text
episode_archive --visual RECORDING/visual-episode.pb --trust RECORDING/simulation.pb --events
```

`--events` 必须是最后一个参数，也可接在原 `--output` 或成对的
`--deployment ... --attempt ...` 选项之后。默认输出仍是原摘要；该选项只增加
离线查看，不加载模型、不执行动作、不写录制目录，也不改变任何验证门槛。

每条记录保留原流名、sequence、event ID、episode/execution 因果身份、记录时间
及其时钟、证据发生时间及其时钟、kind 和完整类型化 payload。记录完成可能
晚于观察或模型完成，不能把记录时间当成动作发生时间。大图像/张量仍只显示
原描述符和引用，不把原始传感器字节复制进事件。

输出按 World、calibration、physical 的原生产者序列展示，明确报告
`cross_stream_order=not_inferred`；不能仅按纳秒数比较不同的时钟或推断跨流
总时间线。原因果引用和既有联合回放用于核对关系。最后才输出
`events_complete=true original_events=...`；还须确认程序退出零。输出中断不能
得到该完整尾行。格式、独立配置、归档或任一已请求的可选联合校验失败时，
不会打印原事件行。不完整留档也不能被此模式称为完整任务记录。

## 可重复执行的整条验收

仓库工具 `tools/qualify_visual_episode.py` 串联已有实际监督入口、独立SDK部署/
原事件查看与离线原生重放。它使用调用者给定的已构建程序、独立配置与冻结
库/模型/RGB；不自动下载、构建、生成可信配置或接通公开Agent/硬件。

```sh
python3 tools/qualify_visual_episode.py \
  --supervisor /absolute/kinetra-supervisor \
  --worker /absolute/kinetra-worker \
  --sdk /absolute/episode_archive \
  --trust /absolute/reviewed-trust.pb \
  --library /absolute/reviewed-onnxruntime-library \
  --model /absolute/landmark_rgb_v1.onnx \
  --rgb /absolute/validation_00.rgb \
  --report-directory /absolute/new-report-directory
```

父目录必须存在，报告目录必须尚不存在。每阶段默认45秒，可显式指定
`--timeout-seconds`（1–120），不能延长运行时来源、许可或任务期限。
退出零仅表示本次有限仿真验收通过；`qualification.json` 的 `qualified=true`
须连同原始日志和指纹阅读，不代表完整愿景、真实硬件或长期运行资格。

工具核对实际Verified/Stationary和Clean/reaped/完整最终ACK，再核对独立SDK
同一generation/execution/物理事件数量、部署区间、完整原三流顺序及尾行，最后
核对原生完整输出/投影重放。原启动template必须与独立输入相同；全部程序、
配置、库、模型、RGB及录制文件前后指纹必须一致。失败立即停止后续阶段，
结果保持 `qualified=false`，留下原始日志，不覆盖、不删除原证据。

每个命令拥有独立POSIX进程组；超时、日志超限或遗留后代会触发本组清理并
拒绝资格。日志总容量每阶段32MiB，录制条目最多64、总字节32MiB；这些是
离线验收工具预算，不改变控制线程容量。清理失败单独保留，不能把强制终止
称为原生卸载或完整停止证明。同一最终工具已经在macOS与Linux实际运行验证；Linux在固定Rust镜像构建，
再于固定Python镜像执行，两者均无网络。此前Rust链路的完整双平台资格仍
以各自独立验收记录为准，不将这次工具运行当作新的工作区全量测试。
