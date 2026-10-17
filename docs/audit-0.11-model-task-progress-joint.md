# 0.11 第四十九检查点：模型记录与实际任务进度联合验证

完整愿景仍未完成。本轮在既有模块内补齐受控归一化模型记录、真实 Worker 进度查询、完整 Context 和三个仿真动作的联合验证；无新 crate、依赖或真实提供方调用。

八次受控模型调用依次读取 State、执行首个目标、读取 task-progress-v1、读取 Context、读取 State、执行第二目标、读取 State、返回原 home。每次使用原 Task 模型预算准入并保存原 request/response/decision/tool-result；三次动作保存完整 action binding。八次原准入累计预留 80,000 tokens，原 100,000 总预算及 8,000/2,000 单次输入/输出界限不变。

联合重放要求原模型闭合记录、独立 Task 根与 command 闭合记录、独立 Memory/Context Query archives 和物理子结果全部存在且相互匹配。读取的进度为首个真实结果后的 revision 1，完整 transport Context 为 v2，模型领域投影保持原 query digest。后续动作均先读取新 State，最终三个仿真结果及原目标完成，仓库进度 revision 3。测试另保留全部原字节用于独立复核，不把历史进度当当前 State 或权限。

缺少 Memory 或 Context 独立来源、通过旧入口跳过历史关联、伪造 execution_authority、替换来源、缺少交付确认、原输入不符，均拒绝。原有重封嵌套来源攻击测试继续执行。Supervisor 的 export-only 配置保留进度导出，同时不向模型提示已禁用的历史读取工具，并有独立行为测试。

这证明受控模型记录与实际执行证据可闭合关联。fixture 的响应是预设的归一化模型数据，provider_events 为空，没有真实提供方或自主决策证据。真实模型读取新进度及据此决策、长期记忆容量与降级、Knowledge/学习/创造、硬件与相机及完整愿景验收仍需继续。

## 最终资格与独立复核

固定证据位于 `tmp/model-task-progress-joint-qualification-2026-10-15/`。1,185 项固定完整输入、764 项编译输入；相对第四十八检查点修改三个既有文件，新增一个既有模型记录测试模块内普通文件。Worker/Supervisor build、archive example build、protoc 一致性、fmt、workspace check、严格 Clippy、workspace test 七阶段通过；2,252 项测试 / 58 组，零失败、零 ignored，13 crate 架构检查通过。

独立受控模型复核保留 180 份原文件：八次模型 request/response/decision/tool-result、原闭合记录、Memory/Context query、仓库及物理来源。独立根下 model 与完整 planning/physical 重放均 exit 0；进度 revision 1 的原查询及 v2 Context 完整领域投影匹配，三个动作前的新 State 与实际 invocation 对应，最终原目标完成、仓库 revision 3。原字节复核前后 SHA 相同，无新 API 调用。旧真实 DeepSeek H 的 model/physical/planning 重放亦通过；旧记录未读新进度，不能借此称真实模型新进度验收通过。

Supervisor 路由独立复核发现最终 x/y 经既有 serde_json Value 解析并重新输出后，各有一个浮点 ULP 差异（约 2.71e-20 与 1.73e-18）。复核器显式记录原值/投影值，仅这两个几何浮点字段允许最大两个 ULP；所有其他字段、权限、标识、时间、query/source 摘要和原文件继续精确匹配。完整 Context 领域投影仍逐字段匹配。此为既有 JSON 数值转换行为，未修改控制与生产重放校验。

本轮最终状态：受控模型记录联合验收通过，真实 provider 新进度验收仍未完成；编译输入及三个资格二进制摘要保持一致。
