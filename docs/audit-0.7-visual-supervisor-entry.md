# 有限视觉仿真监督入口验收（2026-10-04）

## 已实现行为

既有 supervisor 入口新增显式 `--vision-sim`，只接受绝对 worker、独立可信配置、
原生库、模型、冻结 RGB 和新记录目录六项路径；不接受混入普通运动模式的参数。
复用 VisualSimulationLaunch/生产 Supervisor 启动、固定视觉发现摘要、原始准备
屏障和 World entity-only 调用。调用选择配置中的 EntityId，任务期限固定四秒，
不接收目标坐标、原始张量或校准覆盖。

生产 monitor 原完整成功/终止 profile 保持不变，最终严格验证后才精确 ACK。
入口始终先收尾/回收再传播调用失败；分别输出物理结果、原始记录位置、实际
exit/reaped/stream_complete/final_ack。两个空序号不能成为 final_ack；正常返回
必须是物理 Verified、Clean、已回收、完整事件流和非空最后精确确认。
可信 Terminated 保持非成功退出和原原因；未知、不完整或失败结果不伪造成功。

归档和原生模型生命周期继续由 worker 持有，失败记录不删除、不覆盖；监督入口
没有设备/模型句柄和 runtime 回放器。既有独立 Agent SDK 示例在执行后联合回放
World、calibration 和物理三流。运行方法见[使用说明](visual-simulation-entry.md)。

## 行为验证和边界

新增真实 supervisor 可执行程序测试：成功执行、完整最终确认、静止反馈、正常
退出/回收、重开原三流归档和独立 SDK Completed/Verified 回放；同一入口再次
使用原目录必须退出二并保留原物理归档；错误输入形状模型必须退出二且无成功
声称和无物理归档。入口单元测试还拒绝缺少、多余、相对和混入模式的参数。
原生产 WorkerSession 的取消/实际 Shutdown、失败启动回收，以及原 watchdog、
停止接纳、最终证据原子性等矩阵继续回归。

本入口没有增加 CLI→Agent 或 supervisor→runtime 依赖，没有新 crate、生产
依赖、模块树、schema、模型、RGB 或模板变更。只修改 supervisor main、平台
session 中已经过时的 World API 注释，以及 worker 集中视觉 fixture。main 保持
入口解析/已有 API 组合职责，现有运动逻辑在同文件函数内分离入口分发；800行
含集中已有测试，未机械调整目录边界。新增公开库 API 为零，生产控制路径不
添加文件读取、模型调用或同步等待。

开发第一次 fixture 编译缺少局部 Command 导入；首次严格检查发现既有 run 因
分发分支增至102行，改为同文件入口分发与原运动函数，未放宽 lint。原开发日志
`/tmp/kinetra-visual-entry-dev*.log` 保留；专项修正后通过，9.26秒。最终完整验收
另行冻结源码执行，没有调整既有取消/关闭注入时间或生产执行/传输期限。

本阶段仅覆盖冻结合成图像仿真，不证明真实相机、硬件部署/实时资格、完整模型
部署回放、AlreadyStopping/其他失败 profile 或全部长期愿景。独立 CLI 与主机
回放依赖提案未获得新的认可。本次完成完整视觉监督入口的可运行闭环，不把
测试数量当作愿景完成百分比。完整 goal 保持 active，总体工程估计仍约63%。

## 最终冻结验收

macOS 强制 fmt/check/clippy/test 四项全部通过，protoc35.1 生成一致性和12-crate
架构元数据检查通过。macOS/Linux 全工作区各 **1,675项/37组，零失败、零ignored**；
原生 Worker 各 **68项**，独立验证器检查 **68条行为标记各出现一次**、无跳过。
Linux 原生 Agent26项、ONNX16项和原普通原生模型 supervisor 回归也通过。
macOS 测试并发2、Linux并发1；不宣称并发负载或实时资格。

独立验证器退出零，核对两平台和当前 **537个一致 SHA-256**；相对上一 watchdog
验收仅变更 main.rs、session.rs注释和vision_tests.rs。报告
`/tmp/kinetra-visual-entry-qualified-verification.json`，脚本、manifest及日志
`/tmp/kinetra-visual-entry-qualified-{final,linux}-*.log` 保留。

单独真实监督入口执行与保存后重开 SDK 回放：macOS generation
`1b2fe89949c4cd0eea81afd8b9c2b67f`、物理2287项；Linux generation
`286688077a21995742689097cbb483df`、物理2512项。两端 World3/校准1、
Completed/Verified、stationary、完整最终ACK、Clean/reaped。
回放范围仍为 world-calibration-physical，model_deployment=not_evaluated。
这些入口成功记录不能冒称是取消/watchdog边界故障注入记录。

专用 Linux 容器
`63776705ea3609a370f966ef283f940e1c8c028807dddb1dc7e11a27ab1e4f19`
已停止、移除并独立确认不存在；本轮测试、执行和验收进程已结束。
原始成功及失败记录保留，不清理历史验收目录。
