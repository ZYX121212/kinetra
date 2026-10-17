# 0.11 第四十检查点：容量拒绝后的真实查询细化与任务继续

日期：2026-10-14。Memory 完整结果超过本地交付上限时，现在保留原结果、明确返回原收费查询的 Capacity，并允许会话继续。真实 DeepSeek 收到该拒绝后，按任务提示细化查询、读取完整 Context 和每步新状态，完成两个目标/home；完整来源联合冷回放通过。2,215 项测试通过。Task/Knowledge 的完整生产来源和完整愿景仍未完成。

## 原边界与修复

在[第三十九检查点](audit-0.11-memory-removal.md)真实仓库的独立副本中复现：宽泛 `World` 查询首次原期限 Expired，第二次完成有效的 14,733 字节原查询归档；原本地完整归档上限为 7,500 bytes，hex/JSON 交付需适配原有限 stdout 消息。旧实现保存原结果后返回 Scope 并安全关闭 Worker，未交付大快照，但调用者没有可用于细化查询的明确结果。原诊断保存在 `tmp/memory-capacity-diagnosis-2026-10-14/`。

只修改四个既有 Worker/supervisor 实现与测试文件，不新增 crate、依赖边、模块目录或 schema。沿用原 MemoryQueryRejected::Capacity，不扩大 7,500 byte 本地边界、64KiB 原查询归档、原结果数量、原 100ms 双期限或模型预算。

先保存 `memory-query-N.pb` 的完整原准备结果，再编码检查。已越过原交付检查期限时，继续优先返回原 Expired；否则原 Response 超过本地边界时，保存 `memory-capacity-N.pb` 的明确拒绝，携带原 request/cause、原 subset/shared charge、原时钟的拒绝时间和实际原 wall wait。未重新 admission、退款、延长 deadline、截断 hits 或把大结果伪装成健康空快照。

只有实际交付的 Response 才能成为 Context 原 Memory 引用。Capacity 后，模型历史读取策略仍保留 Memory 阶段，可使用新的收费窄查询；未交付的完整大结果仅作历史准备证据，不获得 Context 使用权或执行权限。

## 独立回放及行为测试

离线验证继续支持原无附加记录和原 `memory-expired-N.pb`。存在容量拒绝时，要求完整原归档实际大于 7,500 bytes，准确 request/cause/charge、同域非倒退时间、原 wall wait 不倒退以及 Capacity 原因均一致；小原结果伪造 Capacity、替换 cause/额度/时间、损坏文件均拒绝。同一输入出现两个交付拒绝记录时拒绝，不能择一忽略另一份。

新增实际进程测试使用六个实际 Sim 来源任务和第七个查询 Worker：完整大结果保存、容量拒绝冷重开、Context 不引用未交付结果、后续窄查询成功且原收费序号连续，查询进程零动作停止，仓库字节不变。来源准备等待只发生在测试编排的查询 admission 前；实际 Expired 重试仍是新的原收费查询，未改原期限。

新增 supervisor 行为测试使用明确 provider=none 的有界元数据 fixture，核对真实编码大小、准确 cause/charge/time、文件冷重开、损坏和双拒绝拒绝，以及 legacy 原规则；不将 fixture 当作物理来源或真实模型。既有最终交付 Expired 和完整旧记录规则回归通过。

## 固定源码资格

`tmp/memory-capacity-qualification-2026-10-14/` 固定完整输入 1,161 个，编译/架构输入 749 个；相对第三十九检查点四个既有文件变化，没有新增或移除编译输入。Worker/supervisor 构建、Episode example 构建、协议生成一致性、fmt、all-targets check、严格 all-targets Clippy、all-targets test 七阶段全部 exit=0。macOS 使用原限定 ONNX runtime；2,215 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构检查通过。

独立核对固定源码、当前编译输入集合/SHA、七阶段日志和既有/新增标记。当前构建回放早期 nominal/recovery、六条较早闭合模型历史、v1/v2 原拒绝尾、第三十五/三十七完整 A/B、第三十八纠错及第三十九删除的原实际模型/物理来源。原字节、预算、成功/失败均保持；旧未消费 State 的严格接口仍拒绝。文档完成后再次核对编译输入、二进制和原来源。

## 真实 DeepSeek 容量降级与查询细化

首先在新的私有仓库准备两个实际 Sim 来源任务，每个完成两个目标/home，共六条有完整原来源的经验；准备阶段 provider=none/new_api_calls=0，不能称为模型自主经验生产。来源准备脚本首次把 state_version 传给要求 scene_revision 的旧入口，被安全拒绝；原目录保留，没有步骤归档或经验发布，严格回放为 Source(Incomplete)，不把这份启动失败当作完整来源资格。修正脚本后使用全新目录，两个原来源任务均通过独立完整回放。

实际成功源目录：`tmp/deepseek-memory-capacity-live-2026-10-14-1791958141626537000/`。真实 Task G 首先调用 `read_memory(query="World")`，完成六条原结果的 11,185 byte 准备归档，收到 328 byte 的 Capacity 拒绝，原 charge=[1,1] 保留。随后按原任务提示查询给定的单条 execution ID，获得唯一原经验，原 subset/shared ordinal=[2,2]。

完整 Context 只引用第二次实际交付窄查询的原 digest/charge，不引用第一次大准备结果。模型随后逐步 read_state/invoke_skill，完成两个目标和原 home，三个实际动作均 verified success，最终 Completed/stationary=true。

| Task G 原实际记录 | 结果 |
|---|---:|
| admissions / accepted decisions / confirmed feedback | 9 / 9 / 9 |
| 原 reservation | 90,000 / 100,000 |
| 所有 reported input+output | 48,777 |
| 最大 reported input | 7,875 / 8,000 |
| actual physical children / verified success | 3 / 3 |

原模型历史完整闭合，end CallerReturned/tail Ready；独立 task-root/model-root/model-close 的完整模型、物理及 Memory/Context/fresh State/动作联合回放全部 exit=0。原大结果、实际容量拒绝、实际窄查询、Context 原引用和所有新状态/动作逐项核对；两个独立来源任务各三动作完整回放通过。全部原源 SHA 不变，回放 new_api_calls=0/new_execution=unavailable。凭据仅经不回显终端进入进程内存，未持久化或交给 Worker。

本案例的宽查询、窄查询词和细化策略由任务提示给定，不证明自主搜索最优查询、学习收益或无限长期运行。模型输入仍只余 125 token，更多记录、失败或长指令可能继续触发明确限制；没有扩大预算、删除必要原生历史或缩小原完成条件。

## 后续范围

此检查点补齐本地 Memory 交付容量拒绝和调用者继续路径。它不解决任意大结果传输、所有 IO 的硬实时保证、完整 Task/Knowledge 生产来源、三类生命周期/保留压缩、mutation/crash 恢复、学习/创作、OpenAI/GPT 实际 API 或实机/相机。完整目标保持 active。
