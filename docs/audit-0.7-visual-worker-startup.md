# V0.7 视觉执行进程：非执行型原生启动检查

历史检查点；当前有界服务任务的实现与验收见 `audit-0.7-bounded-visual-task.md`。

日期：2026-10-03。原始完整目标保持 active；工程覆盖估计约 62%，本检查点
不按新增测试数量提高总体完成度。

## 认可和实际实现边界

项目所有者本轮明确表示“视觉模块完成了架构认可。”，已记录到
`proposal-0.7-visual-worker-integration.md`。按该方案创建 worker 的
vision_bootstrap.rs、vision_task.rs、vision_tests.rs，并在既有 main 入口中
组合。没有增加 crate、依赖、跨层边或 live 协议变更。其余认可范围继续实施，
独立 CLI→Agent / supervisor→runtime 提案保持原状态。

这是方案第一阶段内的启动子步骤，不是整个第一阶段或完整视觉执行闭环完成。

## 用户可以运行的入口

```text
kinetra-worker --vision-check /absolute/trust.pb /absolute/native-library /absolute/model.onnx
```

恰好三个绝对路径，重复/额外参数和相对路径在文件操作前拒绝。独立模型线程
先有界读取已审阅的信任配置，再检查身份、两种输入角色、坐标 frame、单 CPU
线程要求和物理验证容差。配置错误不会读取模型或加载运行库。

线程随后使用已有 ONNX 适配器，核验实际 artifact SHA、固定输入/输出 schema、
CPU target 和完整已知图像答案。已知答案来自此前冻结的 validation_00.rgb
与 known_probabilities.f32le；以固定大小资产编入程序，无须无界输入文件读取。
加载/验证使用实际单调时钟，完成时刻也检查原始启动期限。成功和失败路径均
尝试显式卸载；同时失败保留主因和清理因。只有线程结果返回且 join 成功后才
输出：

```text
visual_model=validated native_unload=confirmed execution=unavailable
```

应用最多等待 30 秒。挂起的原生调用无法通过 Rust 线程安全强杀；超时输出失败，
当前入口退出整个检查进程，不声称卸载完成。单容量结果通道不传 Session、设备
或执行权限。测试用阻塞夹具证明等待可结束，并单独确认夹具最终退出；panic
和丢失结果保留不同错误原因。

这个检查模式不创建 actuator owner、控制循环或通信 endpoint，不发布能力/
World 状态，不申请或宣称已有模型资源租约，不录制 Episode，不复用历史校准
为新鲜现场校准。单线程配置检查不是实际计算/内存预算、硬实时或现场安全验收。
普通运动启动路径保持既有行为；MuJoCo shared 构建不包含该模式。

## 验收证据

新增五个行为测试覆盖路径/参数、角色/身份/frame/验证容差、超大/畸形配置、
模型线程超时、panic 和无结果退出。独立测试配置存放在已有 tests 目录的
vision_check_trust.pb；测试不依赖临时运行输出目录。

macOS 实际运行检查命令：正确已训练模型成功并卸载；错误 artifact、缺信任文件、
额外参数和相对路径均 exit 2 且成功输出为空。错误 artifact 为具名
ArtifactDigestMismatch，不声称已到达 schema 验证。
Linux 在网络关闭、源码/缓存/原生库只读的独占容器中运行相同原生成功命令。

最终 macOS 通过 workspace/all-targets 的 fmt、check、Clippy -D warnings、tests，
固定 protoc DTO 校验、架构元数据校验及实际 worker/Agent example 构建。
Linux 完成 locked/offline 全 workspace/all-targets check/tests 和实际二进制构建；
两端各 1,580 项独立测试 / 37 组 / 0 ignored。原生环境实际启用，未用缺原生库
的提前返回代替验收。Linux 另行确认既有 26 组原生视觉 Agent 回放矩阵、12 项
原生视觉适配器测试，以及现有运动模型子进程的 Verified/stationary/Clean/reaped。
这些既有组合不代表新视觉进程已接通。

独立核验 514 个源码/协议/模型/资产/测试配置哈希在两平台完全一致且当前未变。
macOS 输入清单、Linux 输入清单及汇总记录位于：

- /tmp/kinetra-vision-startup-qualified-mac-source-manifest.json
- /tmp/kinetra-vision-startup-qualified-linux-source-manifest.json
- /tmp/kinetra-vision-startup-qualified-verification.json
- /tmp/kinetra-vision-startup-qualified-final-*.log
- /tmp/kinetra-vision-startup-qualified-linux-*.log

本轮唯一容器 d082e653b0e28d09309a03ea207cf86629a0aa8a3443ab97a849d30aee767e48
已停止、移除，并独立确认不存在。

## 尚待完成

vision_task 当前只完成 check-only 生命周期，不提供可调用的有界视觉推理服务。
后续仍需有限 RGB 输入、采集/准备时间、单飞推理与取消、持久化确认、所有失败
与未发布结果记录，以及 vision_motion/vision_recording 与显式 World 调用协议。
再验证实际 supervisor/worker 子进程的执行、停止、三流文件关闭/重开、联合回放
及完整原生重跑。真实相机、现场校准、实际硬件和生产部署仍有独立验收要求。

## 本轮开始时补验的既有 MuJoCo 目标

视觉启动修改前，重新验收主 workspace 排除的原生 MuJoCo worker。使用已核验
SHA/签名/Team ID/安装名的现存 MuJoCo 3.12.0 framework，无新供应商依赖或下载。
单独 locked/offline fmt/check/Clippy、依赖例外范围和 cargo deny、48 项常规测试、
1 项实际原生 fatal 故障注入及 release 构建通过；512 个冻结输入当时未变。

框架 SHA 为 9ce81586927bc230f33329e4938ff21c92abd6c22f465f191bc1d80d79b30ad3。
release Mach-O 依赖仅系统库和既有 @rpath MuJoCo framework。原生正常执行及
取消测试证明 receipt/实际停止/进程回收，fatal 测试拒绝伪造终态。
记录在 /tmp/kinetra-current-mujoco-*.log 和 source-manifest.json。

该补验不是新发布包验收：没有重新挂载 DMG、打包/签署分发文件、执行原完整
打包流程或查询最新远端 advisory 数据库。依赖审查仅使用本机缓存数据库，
paste 例外仍受已认可的 2026-12-31 复审期限约束。MuJoCo 的运动模型元数据
测试也不等于已训练视觉模型接入 MuJoCo 执行进程。
