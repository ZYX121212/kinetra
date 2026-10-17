# 0.11 第三十四检查点：完整 Context 的无损表示与旧投影回放

本检查点缩短完整 Context 的重复表达，保存原查询和原包全部字段，并支持原 v1 Debug 投影。真实 DeepSeek Task B 从“命中经验后零动作停止”推进到“命中经验并完成一目标”，随后第二动作响应 input 超限仍被拒绝。完整愿景 active，B9 尚未完成。

## 原问题

第三十三检查点的实际 Context 10,055 bytes，其中原 canonical packet 4,474 bytes、重复 Debug 决策视图 4,857 bytes。实际模型读取 Context 与新状态后，第一提案 reported input=8,958 超过 8k。不能通过放宽额度、截断原消息或丢弃来源让它通过。

## 完整有界表示

默认反馈显式标识 `context_projection=complete-typed-v2`。原完整 ContextQueryArchive、ContextArchive v1 信封和 whole-query digest 不改变；Worker 原 archive/完整桥行仍原样保存，原 15k hex/16k bridge 边界不放宽。

`context_query.packet` 的 `encoding=kinetra-context-json-v2` 保留完整 canonical JSON body：

- 原 `kind/epoch/nanos` 时间用 `$time=[domain_index,nanos]`，完整 domain 表按 **kind+原 epoch bytes** 去重；同 epoch 不同 Monotonic/Realtime/Simulation/External 不合并。没有采样新时钟、翻译 epoch 或刷新有效期。
- 已知二进制字段（原 declaration/observation protobuf bytes，以及明确身份/digest 等 byte 数组）用 `$bytes=lowercase_hex` 表示；原数据还原为完全相同 uint8 数组。普通计数数组、浮点标量、文本、null、条件、scene/frame/source/version、retention、World、能力、回执、Memory 查询与全部 body/source 元数据保留。
- 每次生产 pack 均还原并与原 canonical Value **全字段相等**核对。表最多 128 domain，嵌套最多 32 层；原/表示/还原 JSON 完整 bytes 继续有界。先用有界结构/字符串工作检查，再序列化，不接受无界深度/节点/超长串。
- 新 `original_context_packet` 是纯 JSON **数据**解码接口，带公开文档和行为测试；不认证来源、不恢复 StateSnapshot/ledger/设备，不授予权限。正确解码修改后的有效数据不会“发现伪造”；完整来源比较仍由原查询 association 实施。

新增普通 helper 仅属于既有 openai 非控制模型模块，无新 crate/依赖边/schema。没有核心或控制路径引入 JSON、transport 或 model 后端。

## 可读决策视图

用结构化 goal、原 limits/usage、phase/visited、World 标量与原 metadata、Motion/Joint/Gripper 标量和 provenance、能力原 assembly 评估、回执结果、Memory Historical/Excluded 用法与原因、omissions/missing-goal 标志代替重复 Debug。完整复杂记录以反馈中本地 JSON pointer 引用 **同一完整 packet**；没有遗漏底层字段、截取最后几项或引用不存在的外部记录。

所有 Current/可用性评估仍仅属于原 assembly 时刻，反馈 `historical_record=true/current_observation=false/execution_authority=false/fresh_state_required=true` 保留。Context、Memory 与回执不能确立任务进度或代替动作前的新 State。

## 独立新旧投影关联

已有模型/Context/Worker 验证器依原 tool-result 的明确投影 tag 选择 v2；无 tag 才选择 **原 v1 Debug**。从独立原 ContextQueryArchive、原 Worker 交付和原 task/robot scope 重新生成完整投影，严格核对整段原反馈。未知版本、缺字段/删 tag 混用、伪造 clock、改变完整 packet/决策解释仍拒绝。旧 Debug 各字段和原反馈不升级或重写。原 byte/10k token 预约 profile、全部消息及 opaque reasoning 仍依各自原版本验证。

## 测试

新增两项有界 codec 行为测试验证四种时钟、相同 epoch 不同 kind、完全相同二进制、数值/文字/null 全字段还原、普通计数数组保持、未知版本/非法引用/hex/标记冲突/深度/bytes 拒绝；明确解码不是 source authentication。

已有实际双 Worker / model Context 链增强为 v2 整包还原与原 v1 packet 比较、digest 一致、新旧完整匹配与伪造拒绝；supervisor 实际 Context 桥也独立打开原 archive，比较还原的 **整个 body**。新增实际双 Worker +受控模型旧 Debug 链，以独立完整 query/delivery/fresh-state/physical child 及公开 replay 核对 legacy 支持；这些受控模型测试均 provider=none，不冒充真实 API。

## 实际 DeepSeek

新 scope `tmp/deepseek-context-compact-live-2026-10-08-1791472413599807000/` 实际 catalog HTTP 200 核对 `deepseek-flash` 后调用。原凭据仅进程内存/模型环境，Worker 清除凭据变量，完整证据目录扫描无凭据；失败 scope 没有重新开始。

- Task A ExportOnly：exit=0，六 admissions，原 reservation=60,000，全部原 response input/output=16,501；最大 input=4,473。三个动作完成两目标加 home；公开完整 model/所有 planning/Worker 原物理反馈回放通过，goal=true、stationary、三 physical children。
- Task B BeforeState：先原查询 cold Expired，实际模型原样重试选中一条 Task A 经验；读完整 v2 Context，再 fresh State；第一次实际 InvokeSkill 完成实体4。再读新 State，第二次 InvokeSkill response input=8,118 超过 8k，原 Capacity decision 保存，第二动作没有 action binding、没有下发。Worker 停止，goal=false；一个 physical child。七 admissions 原 reservation=70,000，四十八 tools/二十四 attempts、170s、8k input/2k output、100k 原上限和完整消息没有放宽。

本次 Context 全反馈 6,197 bytes、完整 compact packet 3,706 bytes，较上一真实样本的 10,055 bytes 反馈少约 38%。两次独立 scope 的实际源 timestamps/ids 不同，因此这是实际样本对比，不是假定同源字节的精确压缩比。第三十三检查点首次提案 input 8,958 被拒绝；本次首次提案 input 6,786 接受并完成一目标，下一提案 8,118 再拒绝。不能把一动作进展等同于完整跨任务目标/学习效果。

本次完整闭合模型回放保留七 admissions、六接受决策与六确认反馈、末尾 Rejected；accepted reported=25,557，所有七原 response（包括拒绝 response）input/output=33,833。原拒绝 usage 不删除，accepted reported 不等于实际总供应商用量或账单。独立已交付动作与完整 Worker 因果反馈回放通过、sources SHA 不变。由于最终 fresh State 未消费，严格完整 Memory/Context/已消费 planning 联合回放仍拒绝 Binding；该拒绝保存，不宣称完整联合链通过。

原 2026-10-07 nominal/recovery 两真实链用本轮构建只读回放通过，311 原来源 SHA 不变。第三十二/三十三检查点完整模型闭合记录也用本轮构建重放通过，旧 quota/拒绝不重新定价或覆盖。每次 replay new_execution=unavailable、new_api_calls=0，real_provider=not_evaluated；实际 catalog/响应记录和只读历史验证不混作供应商身份认证。

## 全仓资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,197 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,152 个输入，其中 747 个编译/架构输入；相对第三十三检查点 8 个编译输入变化，包括 3 个既有模块内普通实现/测试文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及三项新增完整表示/legacy 冷关联标记，以及原/本轮实际 DeepSeek 来源、完整 model/物理回放结果与严格失败尾拒绝。最终文档更新后再次核对编译源码。

## 剩余要求

完整后续轮次仍累积原消息，B 未完成第二目标/home。继续供应商兼容、原 checkpoint/窗口或进一步完整有界表示，保留全部原记录、opaque 内容、metadata、原 cumulative reservation 与因果关联；不裁剪最后几轮、不恢复权限、不重开预算。当前严格失败尾联合接口仍不支持原未消费状态，需要明确历史尾验证而不伪造消费。新观察纠错的真实链、学习效果、reported usage 可用性、Memory retention/GC 以及真实摄像头/硬件验收仍未完成。
