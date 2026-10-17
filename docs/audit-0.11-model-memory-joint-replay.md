# 0.11 第二十四检查点：原模型、Memory 查询、Worker 交付与物理历史联合回放

沿用已认可的模型适配器与 supervisor 回放入口，不新增 crate、运行时依赖包、供应商或 Kinetra 依赖边。生产代码不持有设备/执行器，也不读取记忆目录或运行查询。

## 独立记录的关联

公开 `BrainClosedHistory::verify_worker_memory_observations` 接收完整原 TaskDeclaration、操作者独立选择的 MemoryScope、closed Worker command history 和有序完整 MemoryQueryArchive。要求至少一个原 Memory 查询且最多 24 份，所有原 Task、Session、monotonic Clock 和完整任务声明相符；重复、缺失、外国声明、错序或未消耗归档拒绝。

先执行原模型预算/工具/消息续接及全部动作—Worker 返回关联检查，再逐次验证 Memory 调用。严格工具参数保留原关键词；Worker 的唯一原 response 必须能重算为模型记录中的逐字相同投影，含完整查询摘要/记录序号和原筛选结果。原完整查询归档必须与独立选定归档相等，query id 与原 input index+1 相符，原输入须为精确有限 `memory`/`memory-hex` 命令，且有实际 LocalWriteCompleted。准备记录、摘要相等或未完成发送均不充当交付。

所有 Worker Memory 输入均必须唯一关联，不能藏入额外读取。Memory 不能消费或替代已有 state；其后的状态读取必须晚于该 Memory 输入。每个动作仍独占消费随后读到的原 state，六个参数/next invocation 保持原绑定，期间仅允许原 model 计费命令。原导航 API 保持只支持既有导航历史，对含 Memory 的历史仍拒绝，不通过跳过未知工具放宽检查。

该接口验证原记录关联，不授予新权限，不重新执行查询，不翻译或续期旧时间，不证明来源认证、供应商真实执行或当前事实。历史源事实由实际原查询和既有来源核验路径建立；原物理结果在 Worker 独立完整回放后分别确认。

## 显式离线入口

原 `--brain-sim-replay` 在完整 `--model-close` 和 `--planning-observations` 后可追加 `--memory-robot ROBOT_HEX`。robot 由操作者独立选择，不从模型关键词或返回 snapshot 推导。入口按 closed command history 的有限 Memory 输入索引读取原 `memory-query-{input}.pb`，严格 canonical 解码，不接受模型文件路径，也不创建新仓库、模型或查询额度。

纯联合校验通过后，既有独立 Worker 进程重放完整 task/command/World/物理记录；只有它实际成功退出，入口才报告 Memory/query/state 关联及原物理结果。原失败目标保留 task_goal_verified=false，回放明确 new_execution=unavailable。

## 实际证据与故障测试

实际 Task A Worker 产生 World 动作并关闭导出；独立 Task B Worker 的两次原 Memory 查询进入真实 model journal 保存/反馈门，随后获取实际新 state，受控 model proposal 按原 invocation 绑定调用一次真实仿真动作。模型输入、原返回、全部 query archives、command close 均冷重开后联合通过，实际 supervisor 公共入口与独立 Worker 物理回放通过。Task B 最终停止，原目标未完成，不将一个子动作冒称整个目标成功。模型响应为规范受控 fixture，provider=none。

同一实际记录拒绝空/遗漏/错序/重复查询归档、外国 robot，八种重新封装的 Worker stage 变更（错误关键词、损坏归档、伪造权限、非历史标志、未知返回字段、LocalWriteFailed、用 progress 替代新 state、状态与动作之间隐藏 Memory）。另将模型归档引用摘要改变并一致改写后续消息、重新封装闭合记录：原模型消息/预算验证仍通过，联合校验因实际 Worker 投影不符拒绝。这不是仅靠 checksum 失败的替换测试。

复用既有 Tokio 1.53.2 开发依赖，通过 cargo add 显式开启 process/io-util 以运行和回收实际测试进程；未新增包或版本，Cargo.lock 和生产依赖不变。测试 fixture 专门覆盖同一联合记录职责，生产纯接口不导入 process。原有普通历史/helper 测试继续保留。

## 工程资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、原回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。全仓 2,158 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 检查通过。未新增 Linux、供应商 API 或实机验收。

固定源码共 1,124 个输入，其中 728 个编译/架构输入；相对第二十三检查点 11 个编译输入变化，包括三个既有模块内普通实现/fixture 文件。开发依赖仅增加既有 Tokio 进程/IO 测试 features，Cargo.lock 和生产依赖图不变。独立验证核对完整固定文件清单、七阶段日志摘要、全部既有查询/交付/停止标记及本检查点实际联合回放标记，当前编译源码摘要一致。最终文档更新不改变已验收编译输入。

证据见[固定源码资格](../tmp/model-memory-joint-qualification-2026-10-08/qualification.json)、[独立验证](../tmp/model-memory-joint-qualification-2026-10-08/independent-verification.json)、[检查点对照](../tmp/model-memory-joint-qualification-2026-10-08/checkpoint-summary.json)和[全仓测试日志](../tmp/model-memory-joint-qualification-2026-10-08/test.log)。架构日志 SHA-256：`2f1040f47ad8595c4e5f5db96a782ea78bad9e070d04ac45701bf984b009a860`。

## 尚未完成

本检查点取得本地原记录联合验证与独立仿真物理回放，不是 B9/B10 真实供应商验收。通用 Context Memory 组装、其他完整来源、当前冲突纠错、保留压缩/来源回收、生产非阻塞持久发布、供应商窗口/压缩、实机和相机继续实施。完整愿景 goal 保持 active。
