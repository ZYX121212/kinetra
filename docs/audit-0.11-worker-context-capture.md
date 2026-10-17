# 0.11 第十二检查点：Worker 实际仿真 Context 捕获

本批在既有 Worker 本地仿真入口接入已经版本化的 Context 查询。原任务、查询预算和受控停止继续由原 Worker 持有；没有新增 crate、依赖或依赖边。它是实际仿真数据捕获与本地记录检查点，完整愿景和生产模型工具接入仍在进行。

## 可执行入口与来源

```text
kinetra-worker --brain-sim-session --context-robot 0000000000000000000000000000004d [--evidence-directory ABS_NEW_DIR] [--scene-change-once]
stdin: record → state → context → invoke ENTITY ORIGINAL_SCENE_REVISION → context → stop
```

`--context-robot` 是启动时的操作员逻辑 RobotId，要求 32 位小写十六进制非零值。模型/命令不能指定或替换 scope、原任务、profile、文件路径或设备。没有操作员 scope 时，`context` 拒绝并关闭原任务。没有 World 发布或存在活动控制步骤时，不进行 Context 捕获。

可信入口使用完整原 TaskDeclaration 构造 AgentTaskBinding 和只读查询 facade。输入序号 + 1 分配原 ContextId；原查询在捕获前消耗共享 StateQuery 预算和原原因果身份。request/response/refusal 直接使用既有 ContextQuery v1；无需另建语义协议。

实际 `SimMobileBase` 反馈包含原 DeviceId、pose、velocity、observed_at；有界 StateSnapshot 增加当前源版本并保持原来源与 50 ms 有效期。设备和句柄始终留在 Worker 中。三项 WorldEntitySelection 从既有 catalog 捕获，不发布、刷新或延长旧 World 的有效期。实际 Sim `advance_to` 会自行更新健康观测；投影保留该实际健康值、时间及独立有效期，不修补过期健康。能力使用既有本地仿真生命周期、模式与配置的证据并保留不可用/过期状态，不能授予执行权限。

Context progress 来自原 TaskPlanCoordinator 无损记录，含已实际接受的访问、查询/动作等原预算。已有实际 child 但未提供独立 World 源核验的回执时，`receipt_sources_missing` 明确计数，不提升为 Verified 历史来源。Memory 为 `NotRequested`；当前没有加载并验证共享仓库，不是健康空仓库。body/skill 条件及 retention anchor 为显式未知。没有 camera、bulk payload、变换推断或隐藏 Memory 请求。

## 原记录和失败关闭

本地输出包含完整 canonical `ContextQueryArchive` 的十六进制字节、`historical_record=true` 和 `execution_authority=false`。它是历史记录，不承诺到达模型时仍新鲜，也不代表模型已使用。既有命令记录单独限制 16 KiB；archive 超过 7,500 字节即整体拒绝，不截断，也不扩大协议 64 KiB 上限。

录制启用后，闲置 Worker 将完整记录独占写入 `context-query-INPUT_INDEX.pb`，权限 0600；写入、同步文件/目录、关闭后冷重开严格解码并比较完整结果。原因果响应字节也进入既有原命令记录。Context 文件不是 TaskSessionClose v1 的新增闭包组件；不能据此宣称生产 Context 源复制/保留/删除语义已完成。

构造、scope 或文件出版失败保留原错误，取消原任务并记录查询拒绝。实际输出管道失败保留原 `LocalWriteFailed`，关闭原任务，不添加违反既有命令状态机的第二个拒绝。独立原 root 的关闭记录/离线回放确认 Stopped，且不伪造 goal success。查询在实际活动运动中到达时沿用既有输入拒绝和受控停止流程；不启动 Context 文件工作。

捕获本身是非控制、有界、不调用文件/网络/model 的普通工作，保留原任务时钟与 100 ms 本地单调期限。出版/响应采用既有闲置证据入口，文件系统调用尚不是有界异步 Context IO 服务；不能声称其交付延迟满足 100 ms，或生产查询能在文件阻塞期间响应控制消息。活动动作中不执行这些 IO。

## 验证

新增六项真实 Sim 单元行为测试：原反馈/World/profile/scope/版本、过期 World 与实际 Sim 健康更新、已实际 settled child 的原访问进度及缺失回执、迟到查询消耗/原因果重放/任务关闭、活动控制拒绝与操作员 RobotId、旧健康证据不能重标时间。

新增五项真实 host-clock Worker 进程测试：实际运动前后两份 Context 独立冷重开、独占文件冲突关闭并离线核对原停止、缺失操作员 scope、活动运动期间查询拒绝与实际停稳、实际断管失败记录及独立停止回放。全部是固定输入；provider=none。

macOS 项目内固定源码执行 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy、全目标 test 七阶段，全部退出 0。**2,091 项测试 / 56 组，0 失败、0 忽略**。实际 ONNX Runtime 与既有公共回放入口配置保持；13-crate 架构元数据检查单独通过。

固定源码共 1,093 项完整输入，资格期间逐 SHA 保持不变；当前与固定源码的 709 项编译输入集合逐 SHA 一致，七份阶段日志摘要一致。本批修改六项编译输入，其中三项既有模块内的普通实现/测试新文件；Cargo、依赖声明、Agent schema 和 private frame 1.43 未变。最终审计说明补入结果后再次核对所有编译输入。见[资格记录](../tmp/worker-context-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/worker-context-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/worker-context-qualification-2026-10-08/test.log)、[架构检查](../tmp/worker-context-qualification-2026-10-08/architecture.log)和[检查点摘要](../tmp/worker-context-qualification-2026-10-08/checkpoint-summary.json)。测试日志 SHA-256：`2cc86c9fcfa4e2feb18e8b47420d5b73c86cbf69a01eec63582615cc862ebbeb`。

四个实际 Worker 原日志标记已独立确认：`context_capture_live`（实际 child、两个查询文件冷重开）、`context_capture_fault`（独占出版冲突、原任务离线停止）、`context_capture_control`（活动运动中拒绝查询、实际停稳、不运行 capture IO）、`context_capture_delivery`（真实断管、原查询冷重开、一个真实失败写入及停止回放）。既有 Memory 归档损坏/权限错误两类实际故障的 Worker 停稳和原 child 独立重开标记再次通过。所有这些固定刺激均为 provider=none。

## 剩余工作

Worker 生产只读查询路由、非控制有界 Context/Memory IO 与最新来源/仓库复查、World Episode 专用历史来源核验、真实 body/skill profile、provider 输入/输出与累计 token 预算、必要 reasoning/call/result 续接链、实际跨任务模型 Memory 使用和超窗口连续任务仍未验收。本批不改变这些边界，也不宣称真实硬件/相机/训练/跨机体任务完成。
