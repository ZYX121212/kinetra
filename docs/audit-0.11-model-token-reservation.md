# 0.11 第三十三检查点：按单次 token 上限预约与真实原文查询

本检查点修正新任务的模型 token 预约单位，在原非控制模型边界记录可验证的规则版本；旧记录保留原规则。实际 DeepSeek Task B 首次命中一条原任务经验，但随后 reported input 超过 8k，在动作下发前被拒绝。完整愿景 active，B9 仍未完成。

## 原问题与规则

此前新请求将完整规范 ModelRequest 的 JSON **字节数**加 2k output 当作 token 预约。字节容量和 token 使用量是不同单位；较长完整上下文会过早消耗累计额度。经核对已认可的 `proposal-0.8-real-gpt-autonomous-simulation.md`：完整上下文最多 64 KiB，candidate estimated input 与 reported input 各 8k，response output 2k，任务累计 usage 100k；缺失 usage 保留保守额度而不是认定为零。

新请求在原完整 byte 容量和版本化 estimated input gate 通过后，按已声明的每次 reported input 8,000 + output 2,000 **上限**预约 10,000 token，累计 100,000 原上限不变。预约不采用启发式输入估计、不依据一次较小返回退款，也不靠裁剪原上下文获得额度。由 token 额度最多可接纳十次调用；24 attempts、48 tools、170 秒等独立任务上限不改变。第十一次在调用供应商前拒绝，原计数不变。较短请求可能比旧 byte+output 方法更早用完额度，这是明确的保守上限语义。

这不是供应商 tokenizer、计费或未知 usage 的精确证明。供应商若返回超过单次上限的 input/output，原响应与拒绝仍记录，原预约仍保留，提案不能释放。供应商违反报告约束或缺失 usage 的实际计费不能因此宣称被严格限定；reported 可用性与真实账单仍是独立问题。

## 原记录与独立回放

新 root 保存 `reservation_profile`：version=1，method=`per-response-token-limits-v1`，reported input=8000、output=2000、reservation=10000。每个实际 request 保存原 `reservation` profile 和 tokens；`admission_tokens` 累计原预约，不从 estimated tokens 或 reported usage 反推。

接受前缀、原 continuation 和完整 closed history 按 root 选择规则并重算每项实际 admission、累计额度、原检查时间、原模型消息和反馈。新 root 缺少/伪造 request reservation、未知版本/方法/上限及伪造计数均拒绝。原 root 不含此 profile 时，继续按原完整 request byte+2k 核验，不重新定价、不续额度。旧 root 与新 request profile 混用拒绝。没有恢复 ledger、provider conversation、设备状态或执行权限。

完整规范请求、工具 schemas、全部消息、opaque reasoning、原反馈及 query archives 不裁剪。原完整 request 版本化输入估算和供应商返回 input/output 限额保持独立。普通新实现/测试文件属于既有 openai 模块，无新 crate、依赖或 schema。

## 查询说明

ReadMemory 工具说明明确了当前实际语义：完整字面查询须作为子串出现在原 body 或 tag；冷准备 Expired 不说明关键词不匹配，应保持原查询字串重试，每次仍新收费。这是工具说明，不是独立的强制重试状态机。实际模型仍生成全部参数；不能声称任意模型一定不改词。

## 控制测试

三项新增测试使用实际 file/record gate、完整规范请求和受控响应：

1. 每项完整 request 大于 12k bytes，全部原 context 与消息保留；十次返回每次 input=8000/output=2000，原 reported=100k 与 reservation=100k，十一项调用前拒绝且计数不变，完整 close 冷回放通过。
2. 修改 root 的方法/版本/各上限、缺少 request metadata 及伪造 reservation/counter，重新封装原记录及 close 摘要后仍被独立完整历史验证拒绝。
3. 受控历史移除新 reservation profile 后，必须使用旧 byte+output 原计数才能通过完整/前缀消息核验，混用新 request profile 拒绝。此受控兼容样本不是原真实 API 调用。

原 32k 完整 request estimated input 包含边界测试保留，预约断言与新单位区分。全部既有原 Memory/Context/来源/动作回放与 native opaque reasoning codec 测试保留。测试标记均 provider=none，不冒充真实模型。

## 实际 DeepSeek 证据

新 scope `tmp/deepseek-token-reservation-live-2026-10-08-1791470003212914000/` 先以实际 catalog HTTP 200 核对 `deepseek-flash`，再调用实际模型。原凭据仅进程内存/模型环境，Worker 清除凭据变量，完整证据目录核对没有凭据。

- Task A ExportOnly：exit=0，六 model admissions、原 reservation=60,000，实际返回 input/output 合计 16,462，最大 input=4,462，三个原动作完成两目标加 home，stationary/goal=true。公开完整模型、原 Worker 与全部 planning/实体动作联合回放 exit=0；三 physical children。
- Task B BeforeState：第一 ReadMemory 查询原字串 `entity 00000000000000000000000000000004`，冷准备 Expired。第二实际 ReadMemory 原样重试，Available 快照选中 **一条**源 Task A 经验；随后 ReadContext 完整 recorded packet，再 ReadState。第五实际模型响应提出 InvokeSkill，但 reported input=8,958 超过 8,000；原 Capacity decision 记录，提案不释放，**没有 action binding 或设备动作**。Worker 安全停止、goal=false、physical children=0。五项 reservation=50,000，完整模型确认四反馈、接受四决策、末尾 Rejected。此失败发生在供应商报告 input gate，不是 100k 累计预约用完。

模型闭合回放的 accepted reported=13,627；五项原 response 包括拒绝 response 的 input/output 原文总计 22,742。拒绝响应中原 usage 不被删除，accepted reported 不等于实际总供应商使用量或账单。完整模型与 Worker 独立原来源/closure 回放均通过；由于零动作且最后状态未消费，当前至少一动作/完整已消费 planning 联合接口不支持这条失败尾，因此不宣称完整 Memory/Context 联合关联或跨任务学习闭环通过。实际桥对原查询 archive 的当时验证与独立完整失败尾核验应区分。

此前真实记录均保留：2026-10-07 nominal/recovery 两链、311 原来源摘要，以及第三十二检查点 A 成功/B 一动作后停止，都用本轮构建只读回放通过；旧预约数保持原数，没有转成新 10k 规则。所有回放 new_execution=unavailable、无新 API 调用；回放 real_provider=not_evaluated，不是供应商身份认证。

## 全仓资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,194 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,148 个输入，其中 744 个编译/架构输入；相对第三十二检查点 8 个编译输入变化，包括 2 个既有模块内普通实现/测试文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及三项新增 token 预约/原规则回放标记，以及原实际 DeepSeek 两链和第三十二/本轮 A 成功/B 失败来源、日志与明确回放边界。最终文档更新后再次核对编译源码。

## 后续

现在真实原文查询可以读到经验，但原完整历史/Context 足以使下一提案达到 8k input 上限。继续实现完整、可回放的 Context 投影或供应商兼容原 checkpoint/窗口机制，保留来源、原时间/版本、全部 opaque 内容与原预算。不能截取最近几轮或重新开始预算。失败尾的原未消费状态/Memory/Context 全关联、容量候选 metadata、reported usage 可用性、学习效果、新观察纠错、retention/GC、真实摄像头和物理设备验证仍未完成。
