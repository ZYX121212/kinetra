# 0.11 第二十三检查点：模型只读 Memory 工具与显式本地桥接

本检查点沿用已认可的模型适配器、supervisor 和开发 Worker 职责，不增加 crate、依赖、设备权限、协议版本或 supervisor→runtime 依赖。

## 已实现范围

模型工具 `read_memory` 只接收 `query`；严格拒绝未知/重复字段、控制字符及超过 256 字节的关键词。中文和连续空格按原字节保存，不能选择仓库、robot、principal 或执行许可。活跃工具容量仍为九项，没有扩大原任务额度。没有 Memory 查询路由的 learning 入口明确拒绝该工具。

supervisor `--brain-sim` 通过显式配对 `--memory-repository ABS_CANONICAL_PRIVATE_DIR --context-robot ROBOT_HEX` 启用历史读取，要求原任务记录目录；目录由操作者选择，必须已存在、canonical、绝对路径且权限 0700。未配置保持原导航工具。Worker 仍须启用既有显式经验导出配置，没有默认仓库、自动供应商切换或新权限。

原 Worker 记录握手后独立解码 TaskOriginArchive，核对完整任务目标、task/session、原 monotonic clock/runtime/generation；后续只读工具绑定这份完整原声明及操作者配置的 scope。模型关键词使用有限 `memory-hex` 内部桥接，无换行或命令拼接；空查询沿用 `memory`。Worker 仍经原 Agent 预约/查询预算和普通来源 IO 服务，保持第二十二检查点的当前完整来源复查和迟到拒绝。

模型结果由公开纯函数 `memory_tool_feedback` 生成：严格完整 MemoryQueryArchive 解码，核对原完整声明、scope 和精确关键词，保留全部返回记录/来源/保留期限/版本/条件、所有筛选计数、查询计费、原查询/完成时间及记录序号。拒绝、不可用和降级保持明确状态，不替换成健康空结果。输出引用完整查询归档摘要，摘要不构成来源认证；模型上下文不重复堆入整份归档 hex。

每个结果均明确 historical_record=true、execution_authority=false、current_observation=false 和 fresh_state_required=true。读取 Memory 后没有当前规划 state，只提供只读工具；独立 read_state 返回后才开放 invoke_skill，调用仍受原状态/版本与可信执行链检查。Memory 结果不能标记目标成功。原模型 journal 保存该工具和精确反馈后再续接。

## 行为证据

实际两个 Worker 进程：Task A 产生真实仿真动作并关闭导出经验；独立 Task B 经 supervisor 生产桥接读取，返回完整 snapshot 与冷重开原库相同，原查询文件可冷重开，中文连续空格关键词精确保留；另获取新的 state，Task B 零动作，最后实际 Stop 并回收两进程。provider=none。

公开纯接口测试覆盖完整 metadata、不刷新状态/权限、外国完整预算声明/robot/关键词、授权伪造、未知桥接字段、非法/大写/trailing/超长 hex，以及原 Expired 计费和 Degraded 排除原因。模型工具测试覆盖两供应商的原工具收窄，读取历史后直接提出动作被拒绝；原记录 fixture 验证精确 Memory 查询、原反馈、下一轮续接与 closed history 重开。fixture 没有调用供应商 API。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、原回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。全仓 2,156 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。未新增 Linux、供应商 API 或硬件验收。

固定源码共 1,120 个输入，其中 725 个编译/架构输入。相对第二十二检查点 10 个编译输入变化，包含两个既有模块内普通辅助文件。独立验证核对固定完整文件清单、七阶段日志摘要、全部既有查询/失效/停止标记及本检查点两个模型工具/实际桥接标记；当前编译源码与固定输入摘要一致。最终文档更新不变更已验收的编译输入。

证据见[固定源码资格](../tmp/model-memory-tool-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/model-memory-tool-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/model-memory-tool-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/model-memory-tool-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 后续验收

本检查点完成本地模型工具接口、纯历史投影和实际 supervisor→Worker 路由；没有新增真实 DeepSeek/OpenAI 调用、跨任务模型使用或实机证据。完整原模型—Memory 查询—Worker 命令/物理历史的联合关联验证仍待实施；既有导航观察验证器对含 Memory 的历史保持拒绝，未通过跳过工具放宽验证。通用 Context Memory 组装、其他两类完整来源、当前冲突纠错、保留压缩/来源回收、生产非阻塞持久发布、供应商窗口/压缩及 B9/B10 真实验收仍需继续。完整愿景 goal 保持 active。
