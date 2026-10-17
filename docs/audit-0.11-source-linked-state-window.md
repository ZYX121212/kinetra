# 0.11 第三十五检查点：带原始来源的状态窗口与真实跨任务目标完成

日期：2026-10-09。真实 DeepSeek Task B 在原预算下完成“读取 Task A 经验 → Context → 新状态 → 两目标 → 原 home”，三个仿真动作均得到实际成功反馈；完整 Memory/Context/State/Worker 因果来源联合回放通过。完整愿景仍未完成：此结果不是新观察纠错、学习效果、真实硬件、相机或 AGI 验收。

## 从离线原型到正式请求

承接[状态窗口离线设计](design-0.11-source-linked-state-window.md)及[第三十四检查点](audit-0.11-context-compact-projection.md)。后者的真实 Task B 完成一目标后，第二提案 reported input=8,118 超限。无损缩短单个 Context 不能替代有界提示窗口。

既有 `kinetra-openai` 非控制模型模块加入普通私有表示/测试文件，不新增 crate、依赖边、schema、设备句柄或控制路径等待。新 recorded conversation 的 root 明确声明 `message_window_profile`；实际送出的 normalized request 在 `metadata.kinetra_state_window` 保存完整窗口选择和完整原消息 SHA-256。

模型提示只将已被动作消费、且已有同域更新状态的旧 ReadState 原生调用/结果对转换为历史引用。原 root/system/user、最新 State、全部 Memory/Context、动作提案与执行回执保持原生消息原样。完整原 normalized response/result 与 journal producer extent 仍保存，能独立重建原消息；不只保留最后几轮、不删除源记录、不改原 usage。

选择要求原 context/state/scene/skill/revision 与动作参数匹配，原 invocation 与反馈关联，并有同 clock kind/id/frame 的更新状态。v2 还要求原 robot source/version/观察与失效时间完整，原查询在原有效期内；未知或不足的原数据保留原样。该表示检查是数据关联，不认证状态消费或授予权限；独立 Worker/State/Task 来源验证继续负责相应物理关联。

历史引用保留原版本、时钟/坐标系、观察/失效时间及原来源摘要，明确 `historical_record=true/current_observation=false/execution_authority=false/fresh_state_required=true`。完整 call IDs、原生消息对摘要和 invocation 绑定保留在 request 的完整审计 metadata；v2 可读提示避免重复这些已在原记录或保留动作里存在的字段。没有刷新旧时间、重开旧任务或恢复执行许可。

任何前缀出现 opaque/reasoning 内容、不能可靠划分完整原生对，或不能证明所需表示关系时，保留整个原生前缀；不删除或解码不透明内容。原完整消息/请求仍有 64KiB、24 attempts 等有限容量，因此不声称已经解决任意长任务的上下文增长。

## 完整原记录重算与版本兼容

`BrainContinuationHistory` 与 `BrainClosedHistory` 从独立原 response、已确认 feedback 和原 root 重建完整原生消息，重新选择窗口，比较整个送出消息及完整 metadata。原输入估算仍依实际 normalized request 计算。缺 selection、改源摘要/版本/解释、未知 profile、旧新混用、重复/错序/未确认反馈均拒绝；单独 budget history 不冒充完整消息来源验证。

没有窗口 profile 的旧根继续使用原完整消息规则，且不允许混入窗口 metadata。第一版 `consumed-superseded-state-v1` 反馈逐字保留原完整历史 guide；最终 v2 明确版本化精简 guide，不能把 v1 源记录按 v2 重写。实际 v1 的原 A 成功和 B 返回 home 前的拒绝尾用最终构建回放通过，原文件 SHA 不变；其 90k reservation、49,409 个所有响应 reported tokens、失败结果都未重定价。

五项新行为测试覆盖真实文件门、完整旧 State 保留、最新原生 State 精确、累计 reservation、accepted-prefix 和 closed 冷重开、resealed producer extent 下错误 selection/metadata/profile/checkpoint 拒绝、clock kind/id/frame 与时间边界、缺/坏来源信息保留、opaque 原生前缀保留、旧完整消息及 v1/v2 混用拒绝。受控模型 fixture 明确 provider=none，不作为真实模型或硬件证据。

## 真实调用的原失败与最终完成

首先的一次启动因私有 warehouse 目录尚不存在而 exit=2，没有产生 Task/model root 或动作记录；原 stderr/catalog 保留。建立私有目录后使用新独立 scope，不覆盖失败目录。

第一版 v1 实际 Task A 完成三动作。Task B 两次 exact literal Memory 查询后选中一条 A 经验、读取完整 Context，并完成两个目标；第二动作 input=7,522 接受，最后 home 提案 input=8,184 仍超过 8k，在发布动作前拒绝。九 admissions 原 reservation=90,000，accepted reported=41,070，所有九响应包括拒绝为 49,409。两目标进展没有改写为完整任务成功；最后未消费 State 的严格完整 planning 回放仍拒绝 Binding。

完成第一版固定源码的七阶段资格检查后才修改 guide，最终 v2 重新冻结源码并重新执行全部七阶段。最终真实 A/B 用相同任务指令、原 8k input/2k output/100k 累计 reservation、24 attempts、48 tools、170s 模型总期限和原任务完成条件，在新的独立 private warehouse/scope 执行。

| 原实际记录 | Task A：export-only | Task B：before-state |
|---|---:|---:|
| admissions / 已接受反馈 | 6 / 6 | 9 / 9 |
| 原累计 reservation | 60,000 | 90,000 |
| 所有响应 reported input+output | 13,742 | 48,974 |
| 最大 reported input | 3,025 | 7,950 |
| verified 仿真动作 | 3 | 3 |
| 实际目标与 stationary | 完成 / true | 完成 / true |

Task B：第一次原 Memory 查询 cold Expired；第二次原样重试 `entity 00000000000000000000000000000004`，命中一条原 A Experience。随后 read_context 一次，三次 fresh read_state 和三次实际 invoke_skill，依次完成实体4、实体5、实体6(home)。最后实际反馈 `task_completed=true/phase=Completed/steps=3/stationary=true`，home 测得 x=0.00023046912876861471、y=0.009852765652008964，符合原声明的完成条件。每次选择依当前新观察，不比较两任务的不同历史 frame，Memory 不授予当前权限。

最后请求 actual input=7,950，只余 50 token 输入空间。这证明本次有限场景完成，**不能证明任意记录/指令/后续长期运行都能容纳**。本地估算并非 tokenizer 或上界，实际 reported 上限检查仍在提案发布前生效。reported 指供应商返回的归一化 usage，不声称账单、缓存计费或供应商身份的密码学认证。

Task B 的完整原 query archives、Worker delivery、nested Memory、Context、fresh planning observations、全部已发布动作及完整实际 Worker 反馈用公开 CLI 联合冷回放通过；model 49 个原对象、九 admissions、九 accepted decisions、九 confirmed feedback、tail Ready/end CallerReturned 保留。Task A 同样完整回放通过。所有回放 new_api_calls=0/new_execution=unavailable，不重新驱动设备；字节来源关联与原真实请求/执行证据分开报告。

模型确实发出这些工具参数与动作提案；初始化读取策略由操作者配置，Memory 查询词由用户任务指令指定。本检查点不证明模型自主判断“何时需要记忆”、经验导致更优路径、学习效果、跨机器人迁移或真实环境泛化。

## 最终固定源码资格与完整性

最终固定源码目录 `tmp/state-window-v2-qualification-2026-10-09/fixed-source/`。Worker/supervisor 构建、episode_archive example 构建、协议生成一致性、全仓 fmt、all-targets check、严格 all-targets Clippy、all-targets test 七阶段全部 exit=0。macOS 配置原已限定 ONNX runtime；2,202 项测试 / 56 组通过，0 失败、0 忽略，13 crate 架构 metadata 通过。

固定完整输入 1,156 个，编译/架构输入 749 个。相对第三十四检查点 10 个编译输入变化，包括两份既有模块内普通实现/测试文件；Cargo.lock、依赖图和协议 schema 未改变。独立验证固定源完整 SHA 清单、真实当前编译输入集合、七阶段日志摘要、全部既有及五项新标记、真实 v2 完整来源及 v1 原拒绝记录。旧 2026-10-07 nominal/recovery 和第三十二至三十四检查点六条原模型闭合记录用最终构建只读回放通过；旧预算/拒绝不按新窗口规则重算。最终文档更新后再次验证编译输入集合和 SHA。

实际 v2 证据目录：`tmp/deepseek-state-window-v2-live-2026-10-09-1791509295618340000/`。第一版实际源：`tmp/deepseek-state-window-live-2026-10-09-1791508197466970000/`。独立结果、清单和资格日志集中在最终 qualification 目录。凭据仅通过不回显终端进入进程内存，未写入文件、argv 或 Worker 环境；runner 对完整证据检查凭据未持久化。

## 完整愿景剩余范围

本次完成有限 nominal 跨任务经验读取及 Context/新状态/完整目标链，未完成真实新观察纠错链、可恢复失败与 Memory 同时启用的完整真实链、学习收益/动作创作/视频理解、完整三类 Memory 生命周期与长期容量、OpenAI/GPT 实际 API，以及选定硬件/相机/标定/实机停止故障验收。此前严格失败尾接口依然要求对应 planning State 已消费；不能为让原失败记录变绿而弱化它。接下来补齐这些实际要求，完整目标未完成；最终读取到的 goal 工具状态为 paused，本轮成果已保存。
