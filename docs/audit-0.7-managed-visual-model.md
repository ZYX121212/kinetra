# 视觉工作线程的受管理模型生命周期

2026-10-04。在已认可的视觉进程方案内，补齐视觉bootstrap的模型生命周期
所有权和部署记录。既有bootstrap内部增加vision_model.rs实现文件，保留原
bootstrap/线程/录制职责与依赖方向，不新增crate、公开加载协议、相机或设备API。

## 实际改变

视觉线程此前直接拥有原生后端并自行load/validate/infer/unload。现在既有
ModelDeploymentManager拥有原生后端，执行实际加载、已知答案验证、健康状态
检查、有界状态推理和卸载；独立有限coordinator只属于这一模型线程。
这不是进程级模型调度器，也不把声明预算称为RSS约束。

线程内的Rc/RefCell只共享原有有限输入读取器，允许文件准备和原始输入录制；
没有开放manager的backend_mut或绕过生命周期的推理接口。Rc不跨线程，控制
线程没有读取器、模型或设备句柄。推理仍需既有profile/原始租约和实际时间检查。
一格原生输出证据保留完整概率或原后端错误，独立于管理器的接受结果；迟到
输出不会被丢弃，也不能因此获得发布权。原journal保留输入、全部输出、完成
时间、失败和交付状态，可信World/物理路径保持原规则。

有显式录制位置时，原attempts目录中独占创建deployment.stream，先同步目录项，
通过既有有界部署记录线程保留加载回执。加载记录同步后才发布就绪；退出时
实际卸载、完成footer并关闭记录线程，原后端/读取器存储销毁后才释放原
CPU/内存reservation。加载失败保留原backend错误与拒绝回执，不选择活动版本。
没有录制位置的纯模型检查使用有限内存管理器；不能称为持久化记录。

部署流使用独立模型Episode 0xfb12和原启动generation；它并非物理Episode。
现有Agent SDK三流回放仍报告model_deployment=not_evaluated，不能把部署流
存在、footer或历史结构校验称为视觉/物理联合部署回放，也未新增升级/回滚入口。

## 行为证据与资格

新增实际原生测试：读取就绪前同步加载前缀，证明前缀不能成为完整journal；
原生推理保留原输入和全部输出；关闭后重新读取加载/卸载完整历史，每个截断
前缀都不能成为完整流。另一个实际失败加载保留ArtifactDigestMismatch、关闭
拒绝历史、没有活动版本，输入读取器不能执行。
既有17项native_visual_task过滤验证通过，包含实际迟到输出保留、持久化、
资源拒绝、取消、线程失联及原任务期限停止；没有为管理器放宽原行为断言。

最终两端各1684项/37组、零失败和ignored，Worker141项中74项视觉测试通过，
78组原生标记各出现一次；Agent原生26项、ONNX原生16项均通过。
macOS完成fmt/check/严格Clippy与全部workspace/all-targets测试，Linux固定
ARM64镜像完成check及同范围测试。固定protoc35.1 DTO生成和12crate依赖
元数据核验通过。Worker完整组耗时macOS309.66秒、Linux479.18秒。

两端作业开始前保存538项源指纹，结束后与当前源树逐项一致。相对上轮入口
参数资格，仅bootstrap/file/recording/tests四个既有源文件和新增bootstrap内部
vision_model.rs变化。没有新增依赖、core/runtime公共接口或控制线程调用。
最终作业/tmp/kinetra-managed-vision-qualified-{mac,linux}.py，完整日志
/tmp/kinetra-managed-vision-qualified-{final,linux}-*.log。原生分组由原完整测试
日志提取，没有重复运行原生套件来充当全量证据。独立核验器
/tmp/kinetra-verify-managed-vision.py返回0，报告
/tmp/kinetra-managed-vision-qualified-verification.json。

实际supervisor/worker执行均Verified、stationary、完整事件流/最终精确ACK、
Clean/reaped。macOS generation 9bd9a955dff3ef4a241d07c589ab29eb、物理2404项；
Linux generation 9328c1f0c2fd90ba8935da85a95d5896、物理2449项。两端原FileCheck/
local Run与独立SDK三流重开回放亦通过，scope仍world-calibration-physical、
model_deployment=not_evaluated。实际录制目录中有新的deployment.stream；
完整生命周期结构与所有截断前缀拒绝由新增原生行为测试证明，不宣称现有SDK
已经联合验证实际物理动作与模型部署历史。

固定镜像sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950，
原ONNX Runtime1.23.2、只读挂载、断网、独立IPC。最终资格容器
060779e1ac0fdbc90394dac3e7605ee85ea79d5e6e4312254c92f69226d7636d已停止、删除，
独立确认不存在；被中断的专属容器7af7a39c876475cb93fd527bf75f887ec4daeb1dfc2d1c59aaac59ed55a001b6也已回收。
原始录制与日志保留。

## 开发与边界

初次Clippy发现ModelDescriptor应借用、测试局部类型应在语句前声明；已修正，
不放宽lint。完成源审查时补齐新部署文件的目录项同步，因此主动中断第一次
资格作业，回收专属Linux容器后重新冻结最终源；中断日志不作为最终资格。
日志在/tmp/kinetra-managed-vision-development-*，原日志保留。
整体愿景继续active，估计约63%；真实相机/硬件与完整联合部署回放尚未完成。


后续检查点：上述not_evaluated描述的是当时的默认三流范围。新增显式部署
联合读取及其资格见[联合回放验收](audit-0.7-visual-deployment-replay.md)，默认
模式仍保留原结果。完整愿景与并发稳定性限制继续开放。
