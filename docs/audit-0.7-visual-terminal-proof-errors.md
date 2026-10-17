# 视觉终止发送端保留双重失败原因

此前生产发送端用 terminal_delivery_receipt().is_ok() 决定是否保持证据入口。
原完整proof仍严格执行，未知终止profile仍拒绝发送，但具体proof错误被丢弃，
返回的只有原执行错误和后续cleanup错误。这是诊断缺口，不是错误结果被接受。

## 实现边界

原run_ingress_accepted结束后，有限terminal_delivery_outcome只在Acknowledged
模式且原执行失败时调用一次原owner proof。成功和Local模式不调用proof。
proof通过只允许沿既有路径保存/重开后交付，原执行结果仍为失败；proof拒绝
则保持关闭入口、保存原记录、拒绝交付和非成功返回，新增TerminalEvidence
同时拥有原execution和rejection两个typed BootstrapError。

Display同时展示原执行和proof拒绝原因；标准source保持原执行cause，原proof
cause可从具名rejection字段和其原source链访问。后续settlement/archive/delivery/
Draining/join错误仍通过既有Cleanup嵌套，不覆盖这两个cause。没有复制大数据，
没有添加诊断通道、wire字段、设备访问、许可、重试、时限延期或新物理结论。
原proof和archive继续执行原完整校验；诊断不把未知终止profile变为可交付。
双重原因保留在worker应用错误中；本轮没有新增父端诊断协议或日志捕获，
DiagnosticMode::Null的监督配置仍可能丢弃子进程stderr，不能宣称公开父端已获得
新的诊断信息。父端仍只接受原严格证据，不从stderr建立物理结果。

只变更三个既有源文件：vision_bootstrap.rs错误类型、vision_endpoint.rs收尾
编排/测试、vision_tests.rs原生行为断言。没有新crate、目录、模块、依赖、
schema或启动配置。endpoint为608行，仍是单一有限子进程会话生命周期/收尾
职责；bootstrap为373行；大型fixture维持测试例外，无机械模块拆分。

## 行为证据

新增一项边界测试：成功的两种模式都不读proof；Local失败不读proof；原错误
和明确World Receipt(UnprovenTermination)同时保留，proof恰好调用一次，拒绝
资格始终false，原source和rejection的typed原source都可访问。模拟cleanup失败
只形成独立Cleanup，不能抹掉前两种cause。此处是错误编排反例，不冒称真实
物理故障或实际transport拒绝。

扩展既有原生有界循环例：真实原生来源、真实仿真owner、注入冻结控制时间，
原400周期边界实际停止并保留原失败。实际owner缺少独立session proof，调用
生产同一判定函数后拒绝交付，原执行/原source文字和原proof/source仍保留。
随后原三流归档重开、静止Stop和Terminal回放全部成立，不把归档当作会话权限。
专项通过，5.93秒；日志 /tmp/kinetra-terminal-proof-dev-native.log。

既有session原生矩阵的正常停止、watchdog和反馈边界profile继续读取实际owner
完整proof，经同一判定函数得到交付资格，但精确保留原失败；并未改为成功。
生产实际子进程/监督入口以及独立回放均纳入最终冻结回归。

首轮测试错误地引用私有execution模块类型导致编译失败；保持模块私有，改为
核对真实移入的原错误和source及原proof错误，未扩大可见性。首轮日志保留
/tmp/kinetra-terminal-proof-dev-unit.log；修复边界测试日志
/tmp/kinetra-terminal-proof-dev-unit-fixed.log。严格lint零警告。

## 最终冻结验收

macOS fmt/check/clippy（零警告）/test全部通过；Linux locked/offline完整
check/test及原生执行通过。两端各1,678项/37组，零失败、零ignored；原生Worker
各71项，macOS 344.82秒、Linux 353.57秒；75个完整行为标记各出现一次。
Agent 26项、ONNX视觉16项原生专项均通过，没有因缺失原生库跳过。
两端537个源输入指纹完全一致且运行前后不变，相对上一检查点只变化上述三个
既有源文件。生成协议和12个crate的架构元数据检查通过，未增加依赖或schema。

实际监督入口均Verified、stationary、完整stream、精确最终ACK、Clean/reaped；
macOS generation `93757286971bd6ca8f0c084548b7b722`、物理事件2233；Linux
`a79891ce1691ba7f126e289951c3760b`、物理事件2386。独立SDK重开原World 3项、
calibration 1项及全部物理记录，Completed/Verified；scope为world-calibration-physical，
model_deployment=not_evaluated，不能称为模型部署联合回放。原local Run、FileCheck
兼容、不覆盖目录和错误输入/模型拒绝均通过独立验收。

最终独立验收器 `/tmp/kinetra-verify-terminal-proof.py` 成功；报告
`/tmp/kinetra-terminal-proof-qualified-verification.json`，核验日志
`/tmp/kinetra-terminal-proof-qualified-verification.log`。完整日志为
`/tmp/kinetra-terminal-proof-qualified-final-*.log` 和
`/tmp/kinetra-terminal-proof-qualified-linux-*.log`；输入清单为
`/tmp/kinetra-terminal-proof-qualified-{mac,linux}-source-manifest.json`。
专属Linux容器只读挂载、断网、独立IPC，固定原ARM64镜像和原生库；容器
`dfdcadcaba9b2669c35bde16623f41db31790da77810170d75da6683dddca98c` 已停止、
删除并独立确认不存在。归档和首次开发失败日志保留。

历史偶发并发拒绝仍未复现或解释。本轮明确原因保留不等于其修复；真实相机/
硬件、其他失败组合和独立依赖提案保持原状态。完整愿景goal继续active，工程
总体估计约63%。
