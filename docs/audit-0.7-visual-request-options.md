# 有限视觉监督入口的实体与任务期限参数

2026-10-04。承接已认可的视觉进程集成方案，在既有 supervisor 入口内
接通实体选择与任务期限；没有新增 crate、模块边界、依赖或传输。

## 行为

此前公开视觉入口总是选取模板中的实体并提交四秒任务。现在可在六个绝对
路径后独立提供 `--entity 32_HEX_DIGITS` 和 `--duration-ms INTEGER`。
默认行为保持原义，整数期限沿用协议的 100–5000 毫秒边界。
入口将请求交给既有 WorldMoveToInvocationRequest；实体必须非零，标识必须
为恰好32位十六进制，不接受前缀、坐标、张量、校准或设备覆盖。
重复、缺值、未知参数和越界期限在读取启动配置、生成记录和启动 worker 前拒绝。

选择并不声明实体存在，也不赋予额外权限。当前单地标 owner 只接受原可信
配置和已接受场景中的实体；期限不续期来源、校准、grant、lease或permit。
请求信息只在成功完成子进程启动后打印，不能代替最终物理结果。

## 验证范围

三项新入口行为测试覆盖默认请求、两个协议期限端点、参数顺序、完整实体
编码往返，以及非法/重复/其他模式参数。实际进程进一步检查五秒请求拒绝、显式
实体四秒成功、一百毫秒超时、不存在的实体、非法期限和重复实体选择。
成功与终止三流记录由独立 Agent SDK 重开回放；终止不能称为任务成功。

macOS 完成 fmt/check/Clippy（warnings为错误）和全 workspace/all-targets 测试；
Linux固定ARM64镜像完成check及同范围测试。两端各1682项/37组、零失败和ignored。
原完整测试日志只执行一次最终全量作业；Worker139项、Agent原生26项、ONNX
原生16项均从原日志提取，不另外重复原生套件。Worker72项视觉测试与76组原生
标记均通过；Worker完整组耗时macOS313.00秒、Linux488.49秒。
固定protoc35.1 DTO生成和12crate依赖元数据检查通过。

两端作业开始前均写下537项源指纹，结束后与当前源树逐项一致。
相对上次来源/授权期限资格，源文件仅supervisor/src/main.rs变化。
最终作业 `/tmp/kinetra-visual-request-qualified-{mac,linux}.py`，完整日志
`/tmp/kinetra-visual-request-qualified-{final,linux}-*.log`。
独立核验器 `/tmp/kinetra-verify-visual-request.py` 返回0，原始报告
`/tmp/kinetra-visual-request-qualified-verification.json`。

两端各六类实际参数调用均通过。显式实体四秒成功，有真实停稳、完整事件流、
最终精确ACK、Clean/reaped及独立Completed回放；100毫秒为原Policy/
DeadlineExceeded、真实停止证明、完整ACK、非成功退出及独立Terminal回放。
回放中的verification=Some(Verified)验证物理证明，不把原任务失败改为成功。
不存在的实体与五秒请求没有物理Episode、没有最终ACK或成功声明；非法期限
与重复选项没有记录目录，也未启动worker。记录已独立重开检查。

五秒是协议格式上限，当前冻结文件来源有效五秒，owner还要求原任务期限后
有100毫秒停止余量。实际五秒请求因此拒绝，保持原来源和权限边界；不把
格式校验通过当作入场成功。第一版验收器错误期待五秒成功以及Terminal回放
没有Verified字段，这两个预期已按原记录修正；原失败日志保留在
`/tmp/kinetra-visual-request-cases-mac-first-*.log` 和
`/tmp/kinetra-visual-request-cases-mac-stop-interpretation-*.log`，未修改运行时
或回放语义。最终六类记录与日志为 `/tmp/kinetra-visual-request-cases-{mac,linux}*`，
独立文件/日志校验 `/tmp/kinetra-visual-request-cases-verification.json`。

最终Linux资格容器
`d462a7f8ea3ae9043dad86940851fa0d9a99b58260ab01727f999c71ad4157d6` 与参数调用容器
`debd5e070e9160304079d990cac6d90899794be8d36c2b1f34c7ad85d89b71d0` 均已停止、
删除并确认不存在。调用容器使用本次资格构建后复制的三个原Linux入口，
指纹见 `/tmp/kinetra-visual-request-linux-binaries-sha256.json`。
只读挂载、断网、独立IPC，原录制证据保留；临时会话目录无残留。

## 开发日志与资格边界

开发阶段测试用实体字面量误为34位，编译拒绝；改为32位后补齐Clippy要求的
数值分隔符。未放宽lint、期限或权限。第一次Linux作业在这一测试字面量修正
时被主动中断并回收，不作为最终资格证据；之后重新冻结最终源并重启两端作业。
原开发日志 `/tmp/kinetra-visual-request-development-first-*.log` 保留。

整体愿景继续 active，估计约63%；本次是公开入口接通，不能据此宣称真实相机、
硬件资格或完整模型部署历史已经完成。
