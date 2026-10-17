# 0.11 第二十七检查点：模型 Context 工具与 Context/Memory/动作联合回放

在已认可的模型适配器、supervisor 和实际 Worker 仿真边界内实现，只增加四个既有模块内普通实现/fixture 文件；不新增 crate、依赖、Kinetra 依赖边或协议版本。

## 只读模型工具与原上下文

显式 Memory 仓库/robot 配置启用 `read_context`，工具仅接受空对象，拒绝数组、null、查询词、来源路径、scope 和执行权限等自选参数；所有空参数 Query 工具也使用对象形状校验。工具支持种类增加至十一，原 active allowlist 上限九不变。实际 supervisor 从独立原 TaskOriginArchive 获取完整声明与操作者 scope，经既有 Worker 管道读取完整原 ContextQueryArchive。纯投影接口严格验证完整原任务、作用域、归档版本、字节上限、因果标识和历史/权限标记。

投影保留完整 canonical Context packet，另提供可读目标、进度、Robot/World、能力、回执和 Memory 状态。每个 World 对象仍携带原坐标系、时间、来源、版本、有效性、场景与原组装时的评估；没有刷新旧观察或从历史生成当前状态。初始未发布场景可返回明确的 missing_goal_observations，不伪造健康空场景，不隐式额外查询。查询拒绝保留原类型、原计费序号和时间，packet 为 null。

读取 Context 或 Memory 会清除待动作状态，必须重新 `read_state` 后才允许动作；工具输出不包含执行权限。没有已交付 Memory 查询时，Context 明确保留 NotRequested，不暗中读取 Memory。

## 联合关联与公共离线回放

新增纯 Context 联合验证 API，以原 TaskDeclaration、独立操作者 MemoryScope、完整独立 Memory/Context 查询归档及 closed Worker/模型记录为输入。每次 read_context 必须关联唯一原 Worker 输入、实际 LocalWriteCompleted、完整原投影和原计费因果序号；错序、遗漏、重复、外国任务/作用域、交付失败或隐藏 Context 命令拒绝。Context 中 Memory 引用必须对应之前最近一份实际已关联的 Memory response：完整原归档摘要/版本、条件、计费、完成时间和历史正文逐项匹配。新观察与动作仍要求独占原 state 消费和原动作记录，Context 不成为动作授权。

公共 supervisor 离线入口在显式 --memory-robot 下独立重开原 Context 文件，统一验证 Context、Memory、Worker、新状态与原物理动作；无 Context 的 Memory 路径保留原验证。旧的导航/Memory-only API 不能略过 Context 工具历史。回放只检查原动作，不产生新执行或升级原未完成目标。

## 实际验证范围

实际 supervisor→Worker 桥接测试证明：原 Unicode Memory 词保持不变，初始 Context 明确缺少三个目标观察，新状态发布后 Context 有三个可读 World 对象；完整投影与独立冷重开的 Context 原字节一致。

实际独立任务 A/B Worker 和规范模型记录 fixture 完成两条链：原 Memory 查询→Context→新 state→原动作；未请求 Memory 的 Context→新 state→原动作。公共 supervisor/Worker 回放各确认一个原物理子记录，并保留 task_goal_verified=false、new_execution 不可用。额外一致性攻击重新封装有效 Context 归档、Worker 交付记录、模型反馈及后续消息，使普通模型/Worker 反馈核对仍通过；独立联合关联仍拒绝替换的嵌套原 Memory 摘要。这证明拒绝原因不是单纯校验和或消息不一致。

全部模型响应为受控规范 fixture，provider=none；实际进程和仿真动作证据不等于真实 DeepSeek Context/Memory 使用，不是实机或真实相机验收。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,172 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,133 个输入，其中 735 个编译/架构输入；相对第二十六检查点 17 个编译输入变化，包括 4 个既有模块内普通文件。Cargo.lock、依赖图和协议版本不变。独立核对完整固定源码、七阶段日志摘要及所有既有/新增实际进程标记；最终文档更新后再次核对编译源码。

证据见[固定源码资格](../tmp/model-context-joint-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/model-context-joint-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/model-context-joint-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/model-context-joint-qualification-2026-10-08/test.log)。前两次全仓测试分别发现 serde 空结构接受空数组、旧初始无场景测试与新明确缺失行为冲突；失败日志分别完整保留在 tmp/model-context-joint-qualification-2026-10-08-attempt-1 和 -attempt-2。改为严格空对象，更新初始缺失与活动 owner 拒绝的联合断言后，冻结新源码重新运行全部七阶段。

## 尚未完成

本检查点完成本地模型 Context 桥接和原 Context/Memory/Worker/状态/动作关联。真实供应商跨任务经验使用及当前观察纠错、三类 Memory 的完整来源与保留/回收、生产有界非控制持久发布/交付、供应商窗口/压缩和 token 预算、实机与相机仍未完成。完整愿景 goal 保持 active。
