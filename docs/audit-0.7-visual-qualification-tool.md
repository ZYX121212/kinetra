# 有限视觉 Episode 可重复验收工具

日期：2026-10-04。原愿景要求实际执行与Episode记录可重复运行、检查及复现。
本检查点将现有监督、独立SDK联合查看和原生重放串入仓库工具
`tools/qualify_visual_episode.py`，使有限闭环资格不依赖临时驱动脚本。
这是既有可执行程序的离线工具组合，没有Rust代码、crate、依赖、协议或控制
行为变更。公开Agent新依赖方案仍待独立认可。

## 已实现

调用者明确提供三个已构建程序、独立可信模板、已审阅库、冻结模型/RGB与新
报告目录。顺序执行实际supervisor、部署联合原事件查看、原生重放；每阶段
退出零且原结果字段满足预期才继续。程序/配置/库/模型/RGB和全部有限录制
文件前后指纹相同；原template与独立输入完全相同。

监督结果必须Verified、Stationary、Clean、reaped、完整流及最终ACK；独立SDK
必须同generation、execution及原物理记录数量，完成部署联合验证，保留各流
完整原顺序及尾行。原生重放必须验证原RGB/张量、完整4096概率逐位及完整原
投影、原时间、Completed和实际卸载，保持无新执行权限。

独占创建报告/日志，不覆盖旧报告或录制；失败保存 `qualified=false` 与原日志，
不执行后续阶段。超时与日志容量有上限；每阶段拥有独立POSIX进程组，异常
只清理该组，原错误和清理错误分别保留。强制终止不等于原生卸载或物理停止。
录制条目/字节有有限预算，symlink拒绝。工具不生成可信配置、不新增设备或
传输职责、不运行AI控制线程、不替代原领域/SDK验证。

## 最终行为证据

工具最终SHA-256：
`619f3270d3e546e1a62317c4d5fc635c310cff626b79c9ed120f98a1bcb52686`。

macOS实际运行：

- `/tmp/kinetra-visual-tool-qualified-success/qualification.json` 为true，三个
  真实命令退出零，原generation为929979544637c6ebfa4c5a9cc4bbe8c5，2530条
  物理、3条World、1条calibration事件，原三流2554条完整尾行。全部录制与
  输入指纹不变，原命令组独立确认不存在。
- 冻结的错误输入形状模型实际supervisor退出二；
  `/tmp/kinetra-visual-tool-qualified-invalid-model/qualification.json` 为false，
  仅启动首阶段，SDK/native阶段未启动，原stderr与指纹保留，进程组已不存在。
- 已存在的成功报告目录再次运行在参数阶段退出二，原报告字节完全不变。

独立核验：`/tmp/kinetra-verify-visual-tool.py` 退出零，原日志哈希、成功录制文件
哈希和实际进程组清理均核对。汇总位于
`/tmp/kinetra-visual-tool-qualified-verification.json`，原驱动输出为
`/tmp/kinetra-visual-tool-qualified-driver.log`。

`tools/test_qualify_visual_episode.py` 五项通过：真实睡眠子进程超时并回收、
日志超限即使命令退出零仍拒绝、非零错误原stderr保留、旧日志与符号链接
拒绝、语义缺失报告false且后续阶段未启动。测试日志：
`/tmp/kinetra-visual-tool-unit.log`。测试不冒充原生视觉执行资格。

Rust与冻结输入539份指纹逐一与先前最终资格一致；没有重跑或冒称新增Rust
资格。沿用双平台各1692项/37组、Mac四项门槛及Linux check/test的
[原事件查看资格](audit-0.7-visual-original-events.md)。此节记录最初macOS资格；随后同一冻结工具的Linux实际资格如下。
两平台工具资格均不构成真实硬件验证。

## 尚未完成

工具报告只证明本次有限冻结RGB仿真闭环。历史EOF根因、真实相机、现场校准、
硬件安全、公共Agent实际进程组合、远程认证与长期多场景仍未完成。完整愿景
保持active；整体工程估计约63%。使用方法见
[视觉入口说明](visual-simulation-entry.md)。


## 同一工具的Linux实际资格（2026-10-04）

固定编译镜像`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`
没有Python，先离线构建原worker/supervisor/SDK，再将三个程序只读挂入已有
Python3.10.20 Debian13 arm64镜像
`sha256:63669fd2563fa90b0442fa7b568e66e3667755636cda086d7bcaaa895f66fe39`。
两个环境网络均关闭、IPC私有、源码/原生库只读。工具及五项测试文件均冻结
同一版本；没有改动生产代码或依赖。

实际成功generation为0eaaff60607fb4cff991de8a9c8216dd：2629条物理、3条World
和1条calibration，原三流2633条。实际监督Verified/Stationary/Clean/reaped，
流完整且最终ACK精确；独立SDK同一generation/execution/物理数量、原部署
区间及完整原序列通过；原生全部4096概率逐位/原投影/时间重放通过并卸载。
全部输入与录制指纹一致。错误形状模型只启动supervisor并退出二、报告false；
旧报告目录在参数阶段拒绝。五项失败路径测试同样全部通过。

原证据完整复制至`/tmp/kinetra-visual-tool-linux-evidence`；原驱动、各阶段日志
位于`/tmp/kinetra-visual-tool-linux-*.log`。原Linux端验证退出零，所有命令组
确认不存在；宿主另行逐一核对复制日志与原录制哈希、541份源码/冻结输入
（539份先前Rust资格输入加工具/测试2份）及两个专属容器不存在。汇总：
`/tmp/kinetra-visual-tool-linux-verification.json`和
`/tmp/kinetra-visual-tool-linux-host-verification.json`。

编译容器b799228866d3c6780ba6b652e45f24d10401314cda9585e0870d85ad3baf522c及
运行容器5c23937cc1671177822f85234edcfd180ce924090373378285770daf604c7a72
均已停止、移除，并由独立宿主inspect确认不存在。没有触及其他运行容器。

这次是工具本身的Linux实际资格，不新增工作区全量Rust资格、不声称硬实时/
真实硬件/公开Agent整合完成。完整愿景继续active，整体工程估计约63%。
