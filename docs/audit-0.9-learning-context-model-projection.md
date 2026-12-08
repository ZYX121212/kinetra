# 学习 Context 完整投影与受控模型消费验收

最新限定验收为 2026-10-20 的类型化证据读取工具与实际 Worker 回复绑定：七阶段、2,433 项测试/61 组、13 crate 架构及独立公开接口核验通过。新增适配器参数和纯回复校验，旧学习会话仍拒绝新工具。新会话/window 版本、Supervisor 模型按需读取与闭合送达关联尚未接入；默认完整 Context 模型路径不变，真实自主学习、训练、视频和真机仍未完成。

下文保留纯投影阶段及后续两轮完整失败的历史边界，最新限定验收在文末。

## 纯投影 API 行为

调用方独立选择原 `DanceTaskDeclaration`。适配器重开完整 Context 档案，核对原任务、时钟、请求因果 ID、100ms/原任务余量窗口、原查询与 Memory 费用、完整 status 和候选历史版本。当前候选撤回后，已接受候选的历史版本不归零。来源 schema、完整 SHA/extent、角色/时间/版本及复合 children 必须与原 packet、原父文档和原 UTF-8 材料一致；额外字段、歧义 JSON、错误 scope/权限/有效性声明和超容量均拒绝。

投影保留完整原 packet、source manifest、全部原 `document_json`，不重新编码来源数字。可读 pose/velocity 辅助视图与原 protobuf 观测逐标量核对；原观测字节与时间、版本、来源、有效期仍保留。原回复全文摘要和原档案摘要分别记录。投影大小限制为 64KiB，超过时拒绝，不截断来源。字节容量通过不等于模型的 8k 输入预算通过。

Prepared Memory 仍是原查询的历史准备回执，当前仓库丢失不触发重新查询或有效性提升。交付、当前有效性、生产者认证、物理真值和执行权限均不据此获得。此 API 不打开来源文件、不操作设备、不预留费用、不调用模型。

## 固定源码检查

最终目录：`tmp/learning-context-model-binding-qualification-2026-10-18-r5/`。

- 七阶段通过：Worker/Supervisor 构建、公开历史检查示例构建、protoc 35.1 schema、fmt、workspace all-targets check、Clippy -D warnings、workspace all-targets tests。
- 2,363 项测试、60 组，零失败、零忽略；13 crate 架构通过。
- 固定编译输入 828 份、完整固定资料 1,270 份；相对第六十七检查点为 33 份编译输入变更、15 份新增、零删除。相对已验收第六十八检查点的明确变更为 6 份修改、6 份新增，逐 SHA 清单保留。
- 34 组独立复核通过；编译输入、四份二进制、核验脚本和逐组日志摘要在验收时再次核对。
- 独立编译的程序调用公开 API，处理本轮 9 份实际 Worker 原回复，并拒绝 29 项真实来源失效/构造的负向输入。逐份核对完整 packet、原来源/children 字节与完整 SHA、原回复和档案的分别摘要，以及可读标量。输入原件不变。

限定验收回执为 `pure-projection-acceptance.json`，完整独立结果为 `independent-verification.json`，逐组日志清单为 `independent-script-results.json`。公开检查程序源码、链接库和二进制均记录摘要。核验脚本首次变量覆盖错误的日志、生成资料和修改前后摘要另行保留；只修正脚本，不修改 Rust 或原执行资料。

## 保留的失败和测试约束

本阶段前四轮完整失败分别保留于同名前缀的初始目录、`-r2`、`-r3`、`-r4`，没有用定向通过覆盖失败。

第一轮旧导航引用测试在两次真实 Memory Expired 后强制要求不存在的嵌套引用；157 份原资料保留。正向测试最多四次独立付费读取，只有真实 Expired 才重读，完整模型/Worker/原档案和引用篡改拒绝仍核对。

第二轮旧进度测试收到实际 Context 交付 Expired：准备 20.316375ms，实际交付 153.779333ms；83 份原资料保留。仅预先间隔的尝试未证明充分，另有 65 份原资料保留。进度测试改为逐次记录并交付原 Expired，再允许新的模型决定和收费读取；Memory/Context 共用最多两次额外调用。原 100k reservation 上限、24 次 Worker 模型上限、48 次查询和 100ms 查询期限不提高。八次基本调用之外至多两次，逐次 reservation 必须不超过 100k。

第三轮在原 21.003573875s 已提交最后返航，旧 30s 测试观察窗耗尽；177 份原资料保留，原最后反馈未交付，不能补称完成。只有该三动作测试的初始观察窗改为 bootstrap 前一次性声明 60s，匹配既有模型生命周期；其他测试仍 30s。运行中没有续期，原 Worker/模型/查询/设备期限不变。原失败前缀与新通过运行分开。

第四轮回执故障测试在注入前请求了跨越原来源期限的 4s 窗口，SDK 正确拒绝，20 份原资料保留。测试现在收紧请求到原来源剩余窗口内；不延长生产捕获的 5s 有效期或改变观测。14 项实际故障场景仍须有原 Succeeded 后注入、精确错误、停止、最终 ACK 和物理回放。本轮及定向运行中实际缩短请求的场景均为零；离线公开 SDK 复核原现场只证明缩短后的请求构造有效，没有短窗执行证明。历史更早的视觉提前 EOF 原因仍未确认。

## 纯投影阶段的后续事项

纯投影阶段结束时尚需独立版本的学习 conversation/profile/tool、Supervisor 读取与原字节保留、明确拒绝投影、原额度下的有界模型上下文整理，以及完整闭合历史中“原 Context → 工具结果 → 下一次模型请求及接受响应”的关联。后续受控 profile 和关联的完成范围见文末；Supervisor、拒绝、长任务窗口、真实模型任务和聚合经验继续实施。

该纯投影阶段是本机固定源码与只读资料验证；当时没有新增供应商调用、学习 Context 模型消费、训练、视频或真机验收。

## 首轮模型配置历史：组件验证通过，全量检查未通过

以下为纯投影验收之后的独立修改，不改变上文历史验收的范围。新增 `bounded-learning-context-v1` conversation/journal 和 `verify_learning_context_feedback`：保留原 DanceTaskDeclaration、24 次模型调用、250k 累计 reservation、8k 单次输入限制，以及完整原回复和来源材料。旧 learning/Memory profile 不能获得 Context 工具。Context profile 内的 Memory 继续使用 compact-v2，另以独立 robot scope 核验。

固定源码目录为 `tmp/learning-context-model-profile-qualification-2026-10-18/`，包含 831 份编译输入、1,274 份整体输入；相对已通过的纯投影阶段修改八份编译输入，增加三份普通实现/测试文件，无删除、crate 或依赖边变化。构建、示例、schema、格式、check、Clippy 六阶段通过，13 crate 架构检查通过。全量测试运行至 55 组，2,235 项通过、1 项失败，Cargo 随后停止；不能声称完整 60 组或该阶段通过。

五项新行为测试全部通过，另有四项原纯投影和十项原 Memory 定向回归通过。组件专用独立检查 `learning-context-model-verification.json` 明确记录 `full_qualification_passed=false` 和 `component_only=true`。公开 API 对本轮两份实际 Worker 历史复核：Context→下一次接受，以及 Memory→Context→下一次接受；原字节、完整 packet、来源摘要、原查询计费和下一次 normalized request 精确关联，缺失、额外、替换、跨任务输入均拒绝。分别使用两次/20k 和三次/30k reservation，最大估计输入为 1,981 和 3,581 token，动作均为零。只有记录、没有下一次接受的闭合历史另有实际回归，不能算消费。这些是受控 normalized 模型回复，未调用供应商。

唯一全量失败为旧 Worker 进度发布正向用例 `actual_worker_automatically_publishes_complete_progress_and_only_meaningful_revisions`：四次独立收费 Context 原准备耗时为 51,531,333、53,865,333、54,238,500、53,200,083ns；交付时分别为 100,866,958、119,082,791、105,721,875、100,523,125ns，均超过原 100ms。原输入编号 10–13、原查询 ordinal 7–10 保持；公开 `verify_delivery_expiry` 对四组准备/拒绝记录全部通过。104 份原 Worker/仓库文件及完整 SHA、诊断源码/二进制/链接库摘要保留于 `original-progress-delivery-failure/`。不将准备成功冒充交付成功，不增加读取次数、修改期限或跳过失败；额外耗时的根因尚未确认。

35 组全量独立检查的脚本已准备，但未执行通过；只完成上述组件检查及四组原拒绝关联。独立检查程序首轮把 `RobotId::new` 的 Result 当成 Option 导致编译失败，原源码和日志保留于 `component-probe-first-failure/`；修正仅限检查程序，不修改项目源码或原证据。Supervisor 实际驱动、拒绝投影、长任务有界上下文整理、真实供应商任务与聚合经验仍未完成。整体愿景保持未完成。

首轮失败用例随后定向通过，但最初的窄 Cargo target 重建了 Worker，不能当作原资格二进制复核。按原 Worker/Supervisor 组合重新构建后，四份二进制摘要全部恢复为原资格值；直接运行既有测试二进制，原用例在 33.19s 通过，前后四份摘要均不变。两次定向日志分别保留，不以定向通过覆盖原完整失败，也不据此确认延迟根因。

相同 831 份 Rust/编译输入的第二轮完整检查位于 `tmp/learning-context-model-profile-qualification-2026-10-18-r2/`，六项前置检查和架构再次通过；52 组运行中 1,875 项通过、1 项旧 Supervisor 进度用例失败后停止。失败位于三次动作结果和最终 `task_completed` 断言之后的 `child.wait()`，原 35 秒观察窗耗尽。原记录、仓库共 105 份文件及 SHA 保留于 `original-supervisor-reap-failure/`。

公开接口冷重开原 origin、command-close 和 session-close，确认原任务声明时间 1,959ns、原任务期限 180,000,001,959ns、command-close 时间 29,220,478,500ns、最终 prefix 13、三个物理子记录和十二份 World 来源。此复核只验证原关闭记录完整性，不证明进程退出、物理结果或关闭后额外耗时的根因。未修改测试观察窗、Worker 原任务、模型、查询、控制期限或额度；未跳过失败。两轮均未通过完整资格，35 组全量独立检查仍未运行通过。

## 第三轮验收前的性能诊断与修正

诊断目录为 `tmp/context-owner-shutdown-diagnosis-2026-10-18/`。首个采样编排在到达最终结果前耗尽四次原 Context 读取，没有采到堆栈，95 份文件保留；冷读优化后的另一次运行在原 35s 动作观察窗耗尽，100 份文件保留。后续明确采样 20–28s 阶段，抓到 Worker 正在 `finish_call → checkpoint → publish_task_progress → EpisodeArchive::new_version → validate_evidence_time` 内反复扫描前缀；该运行仍未通过，原记录和采样保留。采样影响调度，不把它当作未插桩时序或进程退出证明。历史提前 EOF 的根因仍未确认。

同一份原 7,074 字节 Context 的二十次离线测量，严格解码中位数约 31.26ms，写入/文件同步/目录同步/冷读中位数约 8.04ms。Worker 本地发布现先编码完整 typed archive，再保留原排他创建、0600、完整写入与 flush、文件与目录同步、关闭和冷重开；冷读最多原字节数加一个 sentinel，并要求每字节及 extent 完全一致。省去将本次已知原编码再次转换成领域对象，不改变外部未知来源的严格解码、损坏拒绝、来源验证或原交付期限。新增回归覆盖截短、加尾、改字节、无限 reader、IO 错误和容量，独立严格解码仍验证原有效编码。

EpisodeArchive 构造原先对每个事件扫描此前全部事件，查重复 ID、查是否进入 joint 模式，并查最大证据时间。现以最多 E 个条目的有序 ID 集合查重，增量保留原前缀 high-water 和已出现的 joint 标志；非 joint 延迟观测不降低 high-water，joint 仅从原 proposal 之后使用前一事件证据，版本 1 原单步规则保持。时钟、顺序、身份、终端形状及规范字节规则不放宽。增量 stream 原扫描入口保留，作为独立公开对照路径。

新增 512 组 archive/stream 时序差分全部一致（308 接受、204 拒绝），另覆盖 joint 前缀切换和未来 joint 不得追认旧回退，以及 4,096 事件满容量规范往返和远处重复 ID 拒绝。四组协议测试共 91 项通过；Context 捕获与交付九项通过，严格 workspace Clippy 通过，无 lint 豁免。相同三份保留的子档案重开总耗时从约 1.148s 降为约 0.067s，重建的完整关闭记录字节一致；这是离线单组资料测量，不是硬实时保证。

两项原失败用例使用原测试二进制和修改后的 Worker 均定向通过，分别 13.91s 与 13.51s。Supervisor 原 35s、Worker 原任务期限、100ms 查询、最多四次独立收费读取、模型和控制额度均未修改。完整资格目录为 `tmp/learning-context-model-profile-qualification-2026-10-18-r3/`；定向结果不代替新的全量检查或真实供应商验收。

## 第三轮受控验收通过

`tmp/learning-context-model-profile-qualification-2026-10-18-r3/qualification.json` 的构建、示例、schema、格式、check、严格 Clippy、工作区全部 targets 测试七阶段均通过。固定整体输入 1,275 份、编译输入 832 份，2,372 项测试/61 组、失败与忽略均为零。相对第二轮仅修改三个生产/测试输入并增加一个普通协议测试文件；相对已通过的纯投影阶段修改十一份输入、增加四份，无删除或依赖变化。13 crate 架构通过。

36 组独立脚本全部通过，执行前脚本摘要、每项输出摘要和最终汇总已核对，分别保存在 `independent-script-first-run-source-sha.json`、`independent-script-results.json` 和 `independent-verification.json`。原 Worker 来源、完整 UTF-8 材料、原观测、闭合模型/任务历史、旧真实供应商资料及拒绝前缀均按各自范围复核；没有新增供应商调用。

`learning-context-model-verification.json` 在本轮重新链接公开 API，分别关联两次/20k、三次/30k reservation 的初始 Context 与 Memory→Context 场景。最大估计输入分别 1,980、3,576 token，均在原 8k 限制内；动作零，受控 normalized 回调，无真实 provider。原完整 projection 精确进入下一次已接受模型请求；缺失、额外、重复、替换、跨任务及无后续接受等回归保持拒绝。Memory 的原 robot scope 和 compact-v2 关联另行通过。

`context-owner-performance-verification.json` 核对五组共 501 份保留现场文件、原采样与输入摘要、原测试观察窗/查询/控制期限及额度未改。用本轮协议库重新读取原关闭记录、三个子档案及完整组件绑定，规范字节仍与原记录一致。本轮离线三个子档案重开合计约 0.138s，早先单次优化后测量约 0.067s；均为同组资料的离线测量，没有硬实时保证。未知来源继续严格解码，原合法交付过期仍须拒绝，历史提前 EOF 根因仍未确认。

此为本机 macOS 固定源码验收。尚未完成 Supervisor 学习 Context 入口、明确拒绝投影、学习上下文长任务整理、试验/正式执行后的完整 Context→模型接受链、真实供应商学习 Context 任务、经验聚合、训练、视频和真机验收；完整愿景保持未完成。


## Supervisor 学习 Context 与有界 v2 历史

本阶段明确启用 `--learning-context --record-directory ABS_NEW_DIR`，不自动升级旧任务或旧根记录。Supervisor 保存 bootstrap、Context 和可选 Memory 原始 UTF-8 回复（含原行尾），排他 0600 发布、文件/目录同步并冷重开核对，另保留原任务、会话、模型次数、完整长度与摘要。只有 Context 传输上限使用原协议的 262,144 字节；其他回复仍受 16 KiB 约束。完整投影文本直接进入记录与模型，不经 JSON Value 往返改写浮点数或来源文档。

来源不可用、过期和容量不足有明确拒绝投影，不冒充健康空数据。来源不可用直接进入取消策略；过期/容量只允许一次新的、单独收费的重读，第二次仍不可用则进入取消。模型仍须使用原预算，取消不表示目标成功；任何来源、阶段、收费次序或期限校验失败均安全停止。原 100ms 准备/交付资格不续期，允许在原会话期限内收集明确过期拒绝并不使迟到 Prepared 可用。拒绝中的来源认证、当前有效性、执行权和独立墙钟到期证明保持 false。带非空 continuation 阻塞原因的 Prepared 目前仍严格拒绝，未宣称所有额度终态都能继续模型规划。

显式 `bounded-learning-context-v2` 根记录使用 version 6 窗口。只有任务/本体/设备/地图一致、时间和原收费严格推进，且新 Context 完整包含旧来源及材料的旧结果，才改为指向完整 journal 的引用；最新 Context、原观测和所有原文材料完整保留，已知重复检索文档仅按精确内容关联。未知或不满足条件的材料不整理，必要时拒绝容量。旧 v1 根和 v2 会话混用在模型调用前拒绝。完整原历史上限为 3,276,800 字节；单次模型请求仍为原 8,000 输入/2,000 输出、最多 24 次和 250k reservation，未扩大模型额度。

实际 Worker 的新隔离试验完成后，受控 normalized 模型连续消费 5 份 Context，原完整投影共 74,391 字节，超过旧 64 KiB 历史上限；下一次输入最高 5,295/8,000，完整原历史冷重开与 source-complete 整理均关联。三份原 trial Episode 经独立 SDK 重放；没有正式执行。另一个实际来源损坏场景把明确 SourceUnavailable 精确放入下一次已接受模型请求。公开 v2 校验和 Supervisor 只读重放入口均通过替换、外来任务、旧根、缺失/额外结果及文件/索引篡改拒绝。只读 CLI 的测试索引由独立脚本构造，不是生产者认证或完整实时驱动证明。

第三轮固定源码资格位于 `tmp/learning-context-supervisor-window-qualification-2026-10-18-r3/`：七阶段、2,385 tests/61 groups、零失败/ignored、13 crate 架构及 37 组独立核验通过。固定整体输入 1,284 份、编译输入 841 份；相对前阶段 16 份 Rust 输入与 Cargo 编译配置改变、9 份普通源/测试/资料文件新增，无目录、crate、版本、特性或依赖边变化。新增编译配置仅使既有 SHA-256 依赖在开发/测试构建中优化为 level 3，并明确保留 debug assertions；领域/控制代码的调试配置、来源完整校验、原期限和重读次数不变。

首轮全量在旧 Supervisor 四次原收费 Context 交付处失败，93 份现场保留；第二轮在旧 Worker 进度发布的四次原 Context 读取处失败，102 份现场保留。另一次采样失败的 103 份现场、原采样和输出摘要保留于 `tmp/learning-context-current-query-diagnosis-2026-10-18/`。采样改变调度，不代表未插桩时序。公开接口重新确认两组原完整失败均含两次准备前到期和两次原 Prepared 交付到期，未改写原期限/收费或声称原任务完成。

同一份 596,035 字节原文件，既有 SHA-256 调试实现二十次测量中位数约 9.10ms，仅优化该依赖后的隔离测量约 0.49ms，摘要完全相同；独立脚本也使用本轮资格库重新测量、核对原摘要。两项原失败测试使用原测试程序和新 Worker 分别 16.66s/15.02s 通过，第三轮重新运行全部 targets。此前五组 501 份历史现场仍保留。上述数据说明已测量的成本和本机验收，不确认全部历史超时/EOF 的根因，不构成硬实时或部署负载保证。

本阶段资格无新增供应商调用，限定本机 macOS、实际 Worker 仿真、Supervisor 桥接组件与受控 normalized 模型。完整 Supervisor→真实供应商学习 Context 任务、v2 Memory 与试验后长历史的组合、正式执行后的模型消费、经验聚合、训练、视频和真机仍需独立验收；完整愿景保持未完成。


### 本阶段后的真实 DeepSeek 首次运行

在上述固定源码验收之后，显式 Supervisor→DeepSeek 完成 6 次原调用和 60k reservation，最高估计输入 4,289/8,000、供应商报告输入 5,536/8,000。两份原 Context（query ordinal 1、3）经生产保存的原 wire/pin、公开闭合历史校验、下一次真实请求及接受响应关联。`live-context-driver/real-context-driver-verification.json` 和完整失败记录保存在本阶段资格目录；独立重放没有新增 API 调用。

原任务仍失败：第三次模型回复先在只提供 read_context 时提出 search_references，作为原有 schema 纠正数据保留；第六次原回复在仍只提供 read_context 时提出全局不存在的 propose_candidate，并含不属于原 schema 的字段/越界目标。v2 边界严格拒绝，没有映射名称、提交候选、隔离试验或正式执行；闭合结果为 CallerFailed。该现场证明真实 Context 输入链与边界拒绝，不代表完整自主学习任务成功。后续错误恢复须使用显式新版本、非执行拒绝反馈和原纠正/模型预算，不得追认此失败或接受错误别名作为执行指令。


## 显式 v3：未知提案的非执行纠正

上一阶段真实供应商在只提供 read_context 时返回全局未知 propose_candidate，原 v2 严格失败的六次原调用仍保留，并已用本轮程序重新独立验证。现新增显式 `--learning-context --learning-proposal-recovery --record-directory ABS_NEW_DIR`，创建 `bounded-learning-context-v3`；单独 --learning-context 仍创建 v2。缺少 Context、重复标记或缺少原记录目录在凭据/Worker 启动前拒绝。既有 Root 不升级、原失败不续跑或追认。

模型适配器把版本化会话规则与原 Root 绑定，每次请求必须带闭合的非执行拒绝标记。仅格式有界的未知原生函数名可成为 RejectedProposal；不映射别名，不生成任何 typed 执行参数，不增加模型工具集合或 Actor 能力。名称超过 64 字节或不符合 ASCII 字母/数字/下划线/短横线规则仍失败；原始 JSON 不一致/重复字段、空/重用调用身份、并行调用、取消、原期限与原预算检查保持严格。

新的只读纠正反馈接口仅允许“待确认拒绝 + 唯一当前工具”，返回 executed=false 及当前工具的精确名称和参数 schema；没有该状态或提供多个工具时拒绝。Supervisor 使用原有全会话最多两次 schema 纠正机会，每次模型调用仍先烧原 reservation；在真正轮到提交候选时的 schema 拒绝仍烧原候选额度。未知调用及纠正数据不发送给设备/执行路径。限额、权限、时间、来源可用性和控制参数均未扩大。

原实际供应商的完整未知回复已保留为固定输入，受控 normalized 回调只重用其原 content，明确不把该回调冒称新供应商运行。实际 Worker 接受下一次合法 Context 并经后续接受响应关联；原 3 次/30k 模型收费、2 次查询、0 次候选/试验/运动全部保留，最高估计输入 2,457/8,000。未知 invoke_skill/write_motor、非法名称/身份/原文、多调用、标记缺失/篡改和新旧 Root 混用覆盖；旧 v2 仍严格失败。公开 v3 闭合历史与只读 CLI 重放均通过，独立构造 CLI 索引不代表生产者认证。

本机固定源码验收目录为 `tmp/learning-context-proposal-recovery-qualification-2026-10-19-r1/`：构建、示例、schema、格式、check、严格 Clippy、工作区所有 targets 测试七阶段通过，2,391 tests/61 groups、零失败/ignored、13 crate 架构和 39 组独立核验通过。编译输入 843 份、固定整体输入 1,286 份；相对前阶段改 15 份既有 Rust 输入并增加两个普通测试/JSON 输入，无目录/crate、依赖版本/特性/边、编译 profile 或控制路径变更。四份资格程序及冻结源摘要核对，完整原始 Worker 和模型资料不变。

本轮离线资格没有新增 API 调用。该阶段证明显式错误数据恢复及其原收费、范围和拒绝边界，真实 v3 完整任务仍须单独验证；v3 Memory 与试验后历史组合、正式执行后模型消费、经验聚合、训练、视频和实机仍未完成。整体愿景保持 active/未完成。


### 首次真实 v3 运行：恢复分支通过，任务仍失败

独立新任务调用 DeepSeek Flash 8 次，保留 80k 原 reservation；最高估计输入 5,706/8,000、报告输入 7,368/8,000。第三次模型调用只提供 read_context 时，模型返回未知 search_public_references；适配器把它作为未执行拒绝，下一次真实调用确实读 Context。第六次调用只提供 read_context 时，模型提前提交候选，同样按原机会拒绝并纠正。三份原 Context（query 1、3、4）均经生产 wire/pin、公开 v3 闭合关联及下一次真实请求/接受响应验证。证据位于本阶段 `live-context-recovery-driver/real-recovery-verification.json`，原件不变。

第八次已正确选择 submit_dance_candidate，但原回复中 heading_milliradians 分别含 900/-1100/1000，超出原 schema 的 [-500,500]；第三次 schema 错误触及原两次纠正上限，未生成第三份纠正反馈，安全结束为 CallerFailed。候选、试验、正式执行和运动均为零。接受供应商响应并不接受候选或目标成功。此结果证明确实经过真实拒绝/继续分支，不代表完整学习任务完成；未加次数、延长期限、改角度范围、裁剪目标或映射别名。

另核对 Runifold 0.10.1 的本地 Chat 编码实现：归一化 named tool choice 会编码为具名 function；工具 strict 参数则来自 ToolSpec metadata，当前默认请求未启用供应商 strict。DeepSeek [官方工具调用文档](https://api-docs.deepseek.com/guides/tool_calls/) 将 strict 标为需另设 Beta endpoint 的功能。本地严格 typed 校验与供应商 strict 不是同一证明，未为获得成功而切换接口或放宽本地验证。后续将按原约束做模型/说明对照，原失败单独保留。


## 拒绝候选后的修订计数：原 Pro 失败与修复验收

另一个独立新任务使用已批准的 DeepSeek Pro，8 次原调用、80k reservation 后失败。第七次调用已产生合法 typed 候选，但四个 cue 中部分坐标超过原 body 半径 250mm，Worker 正确返回 OutsideBodyRange；原必要时序反馈也保留未满足的段。未裁剪目标、扩大范围或执行候选，候选额度与修订编号各消耗一次，候选来源/current 均为空、试验和运动为零。第八次原 Context 已准备并保存，但旧投影将“最新消耗修订”误当作“最高已接受来源修订”，拒绝绑定。最后一份 Context 没有工具结果或后续真实模型消费，闭合为 CallerFailed；前面三份 Context 与其下一次已接受请求的关联单独核验。完整原件保留在上一阶段 live-context-recovery-pro-driver，原任务不续跑、不改写。

修复仅在既有 OpenAI 适配器的状态绑定及测试中进行。Worker 的 typed/reference-bound 尝试在 body 编译前递增修订，编译拒绝仍消耗编号；schema/reference 拒绝可能只消耗候选额度。因此现在要求已接受来源最高修订 ≤ reported revision ≤ 原候选额度，保留 current/完整来源独立表达接受事实。原 schema、body 校验、预算、期限、来源完整性、权限及设备控制不变；低于已接受历史或超过原候选额度的伪造状态仍拒绝。没有把编号或收费改成接受证明。

新实际 Worker 受控回归重现 body 拒绝，保留候选额度 1、reported revision 1、无已接受候选/无 current/无 Candidate 来源。原第一次 Context 与后续第二次已接受 normalized 模型请求经公开 v3 历史接口关联，原最终收费 2 次模型/20k reservation、2 次查询、0 试验/运动。另以公开纯投影接口读取同一份原 Pro 最后 Context，现在解析成功；包含其全部四份 Context 的消费证明仍拒绝，明确不追认旧任务成功或补造原请求。两组原文件在核验前后全摘要相等。此回归无真实供应商，原 Pro 记录只读重放无新增调用。

固定源码验收位于 tmp/learning-context-candidate-revision-qualification-2026-10-19-r1：七阶段、2,393 tests/61 groups、零失败/ignored、13 crate 架构与 40 组独立检查通过；843 份编译输入、1,286 份整体固定输入，相对上一阶段仅修改三个既有 Rust 输入，无新源码文件、crate、目录、依赖版本/特性/边或编译 profile 变化。独立 Rust 核验探针第一次缺少 trait 导入、随后重跑遇到原输出目录，两份工具日志和原探针输出均保留在 verifier-harness-revisions；修正探针导入、保存旧目录后重跑通过，产品源与全量资格未改变。

本阶段只证明拒绝后上下文计数修复、受控消费和原真实失败的只读核验。修复后新真实模型完整学习任务、v3 Memory/试验后组合、正式执行后消费、经验聚合、训练、视频与实机尚未验收；整体愿景保持未完成。


## 修复后的首次真实 Pro 任务：恢复已证实，原输入上限仍是障碍

上一阶段固定程序的新独立任务保留 9 次真实 Pro 调用/90k reservation，未触发外部超时。首个 typed 候选因 ImpossibleTiming(1) 被原 body 编译拒绝，原候选修订/额度各消耗 1；随后 Context 已投影并进入下一次接受响应，四份原 Context（query 1、3、4、5）由生产 wire/pin、公开 v3 闭合重放和原下一次请求/接受响应关联。第八次原回复在只提供 submit_dance_candidate 时请求 discover_capabilities，作为未执行纠正数据保留、候选额度再消耗 1、修订仍为 1；第九次响应报告 input 8,178 > 8,000，原边界拒绝。最高估计 input 6,442，最高已接受报告 input 7,911。没有已接受候选、试验、正式执行或运动。完整失败位于上一阶段 live-context-candidate-revision-pro-driver，real-candidate-revision-verification.json 保留只读核验；未恢复或改写旧任务。

该结果验证拒绝候选后 Context 的真实恢复，并暴露模型调用说明与上下文容量问题。原请求的拆分测量保留：最新完整 Context 消息约 9.7KB，另有约 2.3KB 的能力回复。该字节分解不是 tokenizer 校准、删减来源的许可或原始失败根因的完整证明。检索仍只取得有界 README 片段，示例包含大量目录；不能冒称已充分阅读来源或已发生知识/技能迁移。

## 原生工具说明与第二轮固定源码验收

此前除 Memory 外的工具说明只有通用“有界提案”提示。现有 ToolKind 在既有适配器内提供各自有界说明，Brain 构造原生 ToolSpec 时按当前 offered tool 取说明。Context 说明其历史/权限边界；研究说明保留原 reference_id 并将文字作为不可信数据；候选说明原起点相对目标、径向约束、扣除上次 hold 的 transit、线速度和角速度两类限制、收敛/验证余量、完整时长与回家条件；试演/执行分别说明同一修订与原正式结果判据。数字来自原 body/task，不写死动作或新的安全参数。ReadMemory 原说明保持原样。

名称、参数 schema、原函数选择、ToolSpec metadata、供应商配置、预算、控制线程及权限不变，未启用供应商 strict 模式。新增行为测试在两个 provider 的原生请求中检查六类学习工具的单一精确 offer、Named choice、原 schema、空 metadata、2,000 输出上限、有界说明和调用额度；不连接供应商、不执行动作。受控完整模型记录中的新说明逐条复核，候选/试演/正式工具的原生说明由该行为测试覆盖，不能将两种覆盖范围混称真实模型运行。

首轮 learning-native-tool-guidance-qualification-2026-10-19-r1 七阶段中，原生模型卸载/封存测试返回 RecordingTimeout（其余六阶段通过）。原测试程序、原 model.stream 和完整日志保留。冷读经公开 SDK 确认后续 Complete、两份原部署回执、active=None，但不证明在原两秒期限内封存。原测试程序随后两次通过，原源码、两秒记录期限和控制行为均未改；首次根因仍未确认。第二轮重新运行全部 targets，不能把首轮追认为通过。

第二轮固定资格位于 tmp/learning-native-tool-guidance-qualification-2026-10-19-r2：七阶段、2,394 tests/61 groups、零失败/ignored、13 crate 架构与 41 组独立核验通过；843 编译输入、1,286 整体输入；相对上一阶段仅三个既有 Rust 输入改变，无新源码文件/crate/目录、依赖版本/特性/边或编译 profile 变化。41 项包括首轮失败保留、原两次目标复跑、实际受控原生请求和上一份真实 Pro 的四 Context 重放。独立脚本曾遗漏 rustfmt match block 形式及沿用旧历史变更计数，原脚本/日志/摘要保留后修正；产品源和完整资格没有改动。

### 新说明后的真实对照：说明送达，任务仍失败

使用同一 Pro、相同操作者目标与原限制，新独立任务产生 8 次真实调用/80k reservation；8 次均返回当次 offered 函数。该观察不证明说明带来了因果或可靠的规划改善。首个候选第三段仅 1,600ms transit，原 250mm/s 限制要求约 1,669.01ms，独立重新计算与原必要时序反馈相同，因此 ImpossibleTiming(2) 拒绝正确。下一份修订响应的报告 input 8,008 > 8,000，估计 input 为 6,313、output 261，原输入上限继续严格拒绝；没有为差 8 tokens 建立例外。

四份 Context 原始投影均经公开接口核对原结果；前三份（query 1、3、4）存在下一次接受响应。最后一份（query 5）原文本确实进入第八次供应商请求，但该响应被拒绝，不能计为“下一次已接受 normalized 消费”。公开闭合历史验证 7 次接受响应、7 份反馈、80k reservation；完整 Context 消费接口及 CLI 仍拒绝该完整消费声明，三份前缀也不能冒充完整闭环。完整原件/独立报告保留在本阶段 live-native-tool-guidance-pro-driver/real-native-tool-guidance-verification.json，核验无新增 API，原文件摘要不变。

任务 CallerFailed，无已接受候选、试演、正式执行或运动。当前独立证据证明说明传递和严格拒绝，不能证明完整自主学习、学习迁移、AGI 或真机成功。后续优先解决有来源上下文的重复开销，保留所有原始资料、拒绝、修订和收费；真实完整任务、Memory/试验后组合、经验聚合、训练、视频及硬件验收仍未完成。


## 窗口 v7：可逆字典与精确配置引用

新建 v3 会话现在在原 Root 显式声明 message window v7（lossless-source-complete-learning-context-v2）；v3 纠正语义、原 250k reservation 上限、24 次模型调用、8,000 输入/2,000 输出和原任务预算均不变。旧 v2/window-v6 和旧 v3/window-v6 闭合记录继续使用原 v6 算法，旧 Root 不升级；v7 仅允许 v3 Root，新旧请求/Root 混用严格拒绝。纯 Worker Context 投影仍为原 complete-v1，原 wire/pin 与工具结果全文留在原 journal；改变的是新模型请求中的表示。

v7 保留 v6 的来源完整替代条件，再以最多 512 份 byte-array 字典、16 份 task-identity 字典表达重复的 16/32 字节标识/摘要和完整原 TaskIdentity。字典模型视图为 learning-context-lossless-v2，附原投影 SHA-256 和自描述编码；文档 document_json 始终作为原始字符串保存，不解析或改写其正文。解码要求字典、索引、摘要与重新编码的规范形完全一致，拒绝非法/重复/未使用项、循环任务引用、越界索引、非法 hex、内容篡改和超量展开。原/编码/展开 Context 都受既有 64KiB 投影边界约束；遇到原对象包含保留标记或表示不更小时保留原值，不把文档中的同名字面文本当作引用。

已出现的 discover_capabilities 回复，仅当执行配置逐值等于最新完整 Context 的原 TaskOrigin 文档、原文 SHA-256 与 profile_source 一致、task/session/clock/revision/期限一致且准备时间不晚于组装时，才把这一个重复配置字段改为精确原文位置引用。其余 body 字段、原状态和准备/到期时间全部保留；不一致、外来或未知顶层字段不引用。完整文档仍在最新 Context 中，原 body 原文仍在 journal，原 pair digest 写入窗口清单。引用不表示当前观察、生产者认证、物理事实或权限。

公开 Context 历史核验仅在已验证的 v7 Root 下还原相应原模型结果，再要求下一次请求中对应同一结果且响应已接受；旧版仍要求原表示，最后无下一次接受响应时仍拒绝，不能以字典解码成功代替消费证明。

### 固定输入与实际 Worker 验收

新的普通测试资料保留前一真实 input 8,008 失败的完整原消息，来源文件摘要逐项核对。通过 Vec<Message> 的原 canonical digest 验证重建确实是当时完整原 chronology；v6 重建与原请求/清单完全相同。对同一原请求仅改 v7 表示，normalized 总字节从 25,242 减至 23,687，减少 1,555（约 6.16%）。这不是原供应商 tokenizer 的重跑、对旧失败的退款或成功追认，也不证明所有未来请求都会低于 token 上限。

实际 Worker 受控回归依次取得 Body、完整 Context、下一次接受的 Body 响应；公开接口确认 3 次模型/30k reservation、3 次查询、0 候选/试演/运动。独立脚本分别还原新 Context 全部字段与原文、还原 body 配置原值，并使用公开闭合历史/Scope 接口确认下一次已接受请求关联；新版数据冒充旧窗口、旧 profile 混用、伪造权限和缺失原回复均拒绝。该回归是 controlled normalized callback，不是供应商或正式学习任务验收。

首轮 tmp/learning-context-lossless-window-qualification-2026-10-19-r1 的原跨任务 Knowledge 测试返回 Context 到期：ordinal 5 原准备耗时 13,465,792ns，原收费交付到期耗时 441,608,000ns，原 100ms 未续期。公开 ContextQueryArchive 核验确认 prepared 与 expiry 是同一请求/收费，四组共 74 份原现场、原测试程序和完整失败日志保留；原程序随后两次通过，未改源码、查询/记录期限或调用次数。准备成本和延迟交付是可观察事实，首次延迟根因仍未确认。前一阶段原生记录封存超时也保留，未因此追认为成功。

第二轮 tmp/learning-context-lossless-window-qualification-2026-10-19-r2 使用相同编译输入重新执行：七阶段、2,397 tests/61 groups、零失败/ignored、13 crate 架构与 42 组独立核验通过；845 编译输入、1,288 整体固定输入；相对前阶段修改 10 份既有 Rust 输入、增加一个普通 codec 文件和一个普通历史 JSON 资料，无目录/crate、依赖版本/特性/边、编译 profile、控制/设备路径、schema 或预算变化。独立核验包括全部新原值还原、公开 v7 消费、旧 v6 请求不变、旧 input 8,008 失败的完整消费声明仍拒绝、74 份原到期现场及原两次复跑。

### 真实 v7 运行：表示已核验，完整任务仍失败

在该固定程序上启动新的独立 Pro 任务，保留 11 次原真实调用、110k reservation，21.51s 内失败而无外部超时。十次响应被归一化边界接受，其中两次仅作为未执行纠正数据；第六次 typed 候选的 cue index 1 为 (180,180)mm，距离原点约 254.558mm > 原 body radius 250mm，OutsideBodyRange(1) 正确拒绝。必要时序反馈照原保留；未裁剪目标或改变身体范围。第八次在只提供候选工具时请求 read_context，第九次在只提供 read_context 时请求候选，耗尽原两次纠正机会并保留 executed=false；没有别名、执行权限或额外纠正。

本次源数据证明 v7 字典确实进入供应商请求，五份 Context 的原投影/文档均可还原，八处 body 配置引用还原原值。五份原 wire/pin 的任务、会话、attempt、字节数、摘要、canonical pin、0600/0700 和单链接逐项核验；这些是本地来源/格式检查，不是生产者认证。四份 Context（query 1、3、4、5）进入下一次已接受响应。最后一份 query 6 虽进入第十一次请求，但供应商报告 input 8,147 > 8,000，原容量边界拒绝；最高估计输入 7,046、最高已接受报告输入 7,675。最后输出为 303，非放宽输入预算。

公开闭合历史核验确认 10 次接受响应/10 份反馈及原 110k reservation，并核对全部五份原投影；完整 Context 消费接口和只读 CLI 继续拒绝，四份前缀也不能代替完整闭环。完整原件及只读报告位于 live-lossless-window-pro-driver/real-lossless-window-verification.json，核验未新增 API，原文件摘要不变。新任务原记录仍 CallerFailed，无已接受候选、试演、正式执行或运动。继续到更多调用不是规划改善、学习迁移或任务完成的证明；真实几何/时序修正、后续容量、Memory/试验后组合、经验聚合、训练、视频与真机继续保持未完成。

## 候选拒绝的必要可行性反馈

在既有 Worker 拒绝路径增加有界 `planar-necessary-feasibility-v1` 数据，仅对通过 typed wire 验证的候选生成。原 `owner.submit` 已先拒绝，原 timing 反馈逐字节对应的实现保持不变。新增数据报告每个目标的原点半径、越界 cue、transit 不足段，以及各段线性/角度必要时间较大值加 hold 的总下界；同时报告原声明时长、最终释放时间、cue 数、不同非 home 目标数和回家条件。下界不包含收敛、Stop 和验证余量，即使数学条件满足，也不是候选接纳、reference 绑定、试演或任务完成。反馈不裁剪、插入或重排目标，不修改原时长、速度、半径、预算或权限。

新增普通 JSON 资料保留上一份真实 Pro 第一候选的原 cues 和来源摘要；受控实际 Worker 回归明确换绑离线 reference，未调用供应商。独立重算确认越界 cue 为 1、2、3，transit 不足为 1、2、3、4，必要总下界为 12,320ms，大于原 8,000ms。原候选仍只收费一次，model/trial/motion 均为零。另外两项行为测试确认：数学条件满足仍不能绕过错误 reference；错误时长和不足 cue 数只被报告，不会被自动修复。

固定验收位于 `tmp/learning-candidate-feasibility-qualification-2026-10-19-r3`：七阶段、2,400 tests/61 groups、零失败/ignored、13 crate 架构及 43 组独立核验全部通过。846 编译输入、1,289 整体输入；相对上一阶段仅两份既有 Rust 输入和一个普通 JSON 资料改变，无新目录/crate、依赖、schema、预算或控制边变化。独立核验移除新增纯反馈函数、还原原拒绝分支后，整个 production 源文件与上一阶段完全一致，证明接纳和控制实现没有夹带变化。

首轮进程中断未算验收。第二轮完整测试的两项既有视觉测试分别返回启动通信错误和接受超时；24 份原现场、完整日志和原测试程序保留。接受超时现场虽已落盘 InvocationAccepted，不证明父进程收到或物理完成。两个原测试单独重跑通过；第三轮相同源码及原期限完整通过，第二轮失败不追认成功，首次根因仍未确认。

### 真实模型验证：候选接纳，仍未到试演

同一已授权 Pro、目标和预算的新任务在 16.57s 内失败退出，无外部超时。10 次真实调用/100k reservation，10 次 normalized 响应接受、9 份工具反馈；四份完整 Context 的原值还原、生产 wire/pin 和下一次接受响应经公开接口核验，Context 只读 CLI 亦通过。此处“响应接受”包括未执行的工具纠正数据，不代表动作执行。

第七次响应提交三 cue 候选并被原 Worker 接纳为 revision 1，仍为 executed=false。模型在第三、八、十次调用了非当次 offered 工具；前两次保留未执行纠正反馈，第十次耗尽原两次纠正额度，无工具执行或反馈。最后状态仅一份接纳候选，零 trial/formal/motion，任务 CallerFailed。此次没有候选拒绝，新增可行性反馈未触发，不能声称真实模型已消费该反馈、因此改善规划或完成学习。原件及只读核验为 `live-feasibility-pro-driver/real-feasibility-verification.json`，未追加核验 API 调用，源文件摘要不变。独立脚本最初错误假定 pin 有尾换行、Context 投影顶层含 status，原脚本/错误保留后按原生产格式修正；产品和真实记录未改。完整自主学习、迁移、研究深度、训练、视频与真机仍未完成。


### 后续实证：拒绝反馈实际送达与容量边界

本轮未改生产 Rust、依赖或四个已资格化程序。使用锁定 Runifold 0.10.1 的公开 Chat 编码器重建上轮全部十份原 normalized 请求，确认单一 offered schema、Named choice、thinking disabled、2000 output 保留。此为离线重新编码，不是原 HTTP 抓包，也不能证明原网络逐字节传输。供应商官方文档要求关闭思考模式才能使用 Named choice（[Chat API](https://api-docs.deepseek.com/api/create-chat-completion/)）；当前配置已经关闭，未改接口或启用 beta/strict。

另做一次隔离真实诊断，只发送最后一份重建请求，不连接 Worker、无工具分发。单独一调用/10k reservation 返回正确 trial_dance_candidate，input 7296、output 43，未执行。此前三次错名仍为原失败；此次正确响应不确定其根因，也不代表原任务通过。原请求、原响应、重新编码与新诊断分别保留于 tmp/learning-offer-wire-diagnosis-2026-10-19。

再启动相同模型、目标、限制和已验收程序的新独立任务，17.76s 内原 CallerFailed，无外部超时：9 次真实调用/90k reservation、8 次接受响应/8 份反馈，全程使用当次 offered 名称。第六次提交的四 cue 候选触发 ImpossibleTiming(2)：该段 1500ms < 必要 1612.45155ms。新增总下界约 6408.50967ms < 原 8000ms，所有目标在半径内，仍不代表每段可执行。原 2734-byte 反馈完整进入下一次已接受 Context 响应，也原值保留在随后的修订候选请求中。

第八次模型保持目标位置但修改角度、到达时间和 hold；原第三段时间不足消除，最后回家段却只剩 500ms < 必要 768.37491ms，原 Worker 正确返回 ImpossibleTiming(3)。第二份总下界约 6108.50967ms、2732-byte 原反馈已进入第九次请求，但供应商报告 input 8190 > 8000，估计输入 7045，原容量边界拒绝。第二份不计为下一次接受消费。首份反馈确实送达和修订行为不能证明可靠规划改善或学习迁移。

公开 SDK 及只读 CLI 确认四 Context 的原投影和下一次接受响应关联；生产 wire/pin 的原任务/会话、摘要、长度、canonical 原字节、0600/0700 及单链接重新核验。两份候选的半径、逐段线性/角度下界、总下界和原收费独立重算。两份均未接纳，无试演、正式执行或运动。完整只读证据为 tmp/learning-offer-wire-diagnosis-2026-10-19/verification.json；核验未追加 API，原文件摘要未变。独立数学脚本最初对 Python hypot 与 Rust sqrt 作浮点逐值相等比较而失败，原脚本/日志保留后改为严格容差比较，未改产品或记录。下一阶段需减少重复反馈表示并保留原始记录与版本重放，不能提高预算或把反馈当执行权限。完整愿景仍未完成。


## 窗口 v8：保留原值的候选反馈表格

新建显式 v3 学习会话现在声明 window v8（lossless-source-complete-learning-feedback-v1）。旧 v3/window-v6、v3/window-v7 继续原算法重放；plain --learning-context 仍为 v2/window-v6，原参数与纠正开关不变。v8 在原 v7 表示之上，将候选拒绝中重复的七个 timing segment 字段改成 columns/rows，最多六行；原字段、数值、拒绝、状态、时刻和规则均可还原。若后来反馈中的两条规则文字逐字相同，可引用同一原会话较早候选 turn 中的原规则；缺少来源、错列、错序号、篡改、越界或未知格式不能当作有效编码。原 messages 和工具结果完整保留在 journal，整体原消息摘要绑定原调用因果；每份表格保留原值规范 JSON 摘要，不把它称为认证或原 wire（含外层空白）的摘要。

新增反馈表示必须先通过原文一致性门槛：既有 JSON 读取器解析后的规范 JSON 必须逐字等于原回复正文（允许外层空白）。解析器对少数浮点字面量的舍入、未知规则对象或未知字段形状，会保留原始回复，不以近似相等替换。旧解析规则、旧 Root 和供应商配置不变，没有新增 serde feature 或依赖。仅数学诊断的表示变化，不授予 reference 绑定、候选接纳、试演或执行权限。

新的普通历史 JSON 资料保留上一真实 v7/input 8190 失败的完整原 chronology 和请求，逐项核对来源摘要。旧 v7 重建与原请求完全相同；对同一输入，仅换 v8，normalized 字节从 28,169 减到 27,393，公开供应商编码器输出从 28,492 减到 27,599。此为离线表示对照，不是供应商 tokenizer 重跑，也不追认旧任务成功。两份反馈全部字段与原规则可还原；遇到不稳定浮点字面量保持原消息，后续也不引用该条作为规则来源。

实际 Worker 的受控回归另用明确的整数距离候选及正确离线 reference ID，触发 ImpossibleTiming(0)，candidate credit/revision 均为 1。公开闭合历史确认两次受控模型/20k reservation、两份反馈、下一次接受请求中的原结果还原，零运动。此候选由测试构造，不是供应商生成；原真实 cues 的对照由历史资料测试覆盖，不能混称同一运行。

### 完整资格与原失败保留

第五轮固定资格为 tmp/learning-feedback-window-qualification-2026-10-19-r5：七阶段、2,405 tests/61 groups、零失败/ignored、13 crate 架构、44 组独立核验全部通过。848 编译输入、1,291 整体输入；相对前阶段改变八份既有模型适配器 Rust 输入，增加一个普通私有 codec 文件和一个普通 JSON 资料。没有目录/crate、依赖/feature/边、build profile、工具 schema、控制实现、任务预算或期限变化。

首轮在新回归证明未知规则对象可能被改写后主动中断，不算验收；原源码、失败回归和日志保留，修正为保留原文。第二轮既有跨任务坐标系测试未取得最后的恢复 Context，87 份原现场保留。公开 ContextQueryArchive 确认实际 ordinal 9（不是文件后缀 11），原准备约 28.4ms，原交付到期约 124.0ms，原 100ms 未续期；原测试程序两次复跑通过，延迟根因仍未确认。

第三轮 2,404 项完整测试通过，但独立逐值检查发现受控离线参考未换绑，原拒绝实际为 Scope、revision 0，且少数 geometry 浮点字面量在新表示中被舍入。该轮不予接纳。原 Scope 拒绝、原文、数值差异和脚本失败全部保留；当前公开 SDK 拒绝该未合格开发记录。产品增加原文字节门槛与回归，实际压缩测试明确改为正确绑定的受控整数距离案例，不以容差吞掉数据变化。

第四轮既有 v6 试演后上下文测试返回 Capacity；原 68 文件、未封存模型 prefix 及原测试程序保留。公开投影逐项核对原八份结果：两份 Prepared、五份 Expired、一份来源 Capacity，不能将六份拒绝全称到期。最后已记录请求最大估计 7810；只读追加原最后结果、保持固定长度摘要字节数后，重建下一请求为 33,669 bytes、估计 8418 > 原 8000；该重建不是原请求、未写入原 journal，原缺失 close 和 attempt-08-request 均保持缺失。原程序两次通过；第五轮使用完全相同编译源码通过整套，原失败不追认，首次准备/调度延迟原因仍未确认。

独立核验还保留了早期脚本把文件后缀当 ordinal、遗漏历史清单、遗漏公开 trait 导入，以及将规范值摘要当含换行 wire 摘要的失败；修正核验输入或脚本后续跑，未因此修改预算或原记录。来源完整、模型结果接受、完整上下文消费与物理完成继续分开判断。

### 真实 v8：反馈送达、修订接纳，试演仍因输入超限未启动

在该合格程序上使用同一获准 Pro、操作者目标和原限制，新独立任务运行 26.94s，无外部超时，保留 12 次真实调用/120k reservation、11 次接受响应/11 份工具反馈。第三次将 search 用在只提供 read_context 的回合，第五次在只提供 search_references 时调用 read_context；仍仅得到原两份未执行纠正，没有别名分发或增加纠正额度。

第八次 typed 候选因 ImpossibleTiming(3) 拒绝；独立重算确认无半径越界，总必要下界约 5658.865ms < 原 8000ms，但 cue index 3 的移动只有 1200ms，仍不足必要 transit。原表格反馈完整进入第九、十、十一次供应商请求并对应接受响应；第十二次也发送了同一表格，但响应被容量拒绝，不计作该次接受消费。所有数字、原规则与原反馈可逐值还原；此次只有一份拒绝，因此没有真实跨反馈规则引用的消费证据。

第十次模型提交修订，Worker 接纳为 revision 2，executed=false；这不证明试演会通过。第十一次取得下一份完整 Context；第十二次正确请求 trial_dance_candidate，但供应商报告 input 8602 > 原 8000，最高估计 7359，最高已接受 input 7809，原边界在调用 Worker 试演前拒绝。最终两次候选额度、一次接纳候选，零试演、正式执行或运动，原 CallerFailed 不变。不能将一次反馈后的修订接纳称为可靠规划改善、完整学习或迁移。

公开闭合历史核验确认原 11/11/120k；五份原 Context 投影、生产 wire/pin 的摘要、scope、字节数、canonical 原文、0600/0700 与单链接全部核对。四份有下一次接受响应，最后一份虽进入请求但无下一次接受响应，完整消费 API 与只读 CLI 仍拒绝；前缀不冒充全量。八处 body 执行配置引用还原原值。原件与只读报告为 live-feedback-window-pro-driver/real-feedback-window-verification.json，核验零新增 API，原文件摘要不变。

下一步仍需解决进入试演前的上下文容量及规划问题。最新 Context 中的 Candidate 原文为 486 bytes，已独立确认逐字等于先前接纳候选参数的规范 JSON 加原换行、匹配原材料摘要和 candidate-2.json；这是可继续减少重复的一项证据，不是已实施优化或足以解决全部超限的证明。检索器仍只保存 README 开头最多 1600 bytes，真实原参考标记 truncated 且含目录，不能宣称已深入阅读参考。完整真实学习闭环、跨任务经验、训练、视频与真机仍未完成。


### 2026-10-19：决策视图与有界证据读取基础验收

在既有 `kinetra-openai` 模块内增加纯格式化接口 `learning_context_decision_feedback`、`learning_context_evidence_feedback` 和经校验的 `LearningEvidenceSelection`。本轮相对上一轮已验收 v8 为三份既有 Rust 文件修改、一份普通私有实现文件新增；无新 crate、目录、依赖或依赖边。完整 Context 验证逻辑共用，既有完整投影输出逐字节不变：原固定样本 21,922 bytes，SHA-256 `93913167739f1118a7d5cd97f7e9b90d1b9615b2ca2ea41e6e89e17ba6abfc5e`；该样本六来源的决策视图 13,169 bytes。

决策视图显式声明 `learning-context-decision-v1`、`source_documents_included:false`，保留完整 original_packet、source_manifest、decision_view 和原始 wire/archive 摘要，文档内容改为含原摘要、长度与序号的引用。它不声称模型已阅读全文，也不代替旧完整消费接口。证据切片声明 `learning-context-evidence-slice-v1`：原 Context ID、来源序号与完整文档摘要必须一致；每片 payload 为 1–4,096 bytes，UTF-8 起点错误、越界、空片或错误绑定拒绝，终点只按码点边界收缩并返回精确 next_offset。返回原来源记录和清单记录，保留 scope/time/version；historical_only 为真，当前新鲜度、模型送达、生产者/物理真实性、当前 Memory 仓库及刷新验证均为假。64KiB 序列化上界继续有效，4KiB payload 不保证模型剩余预算足够。

固定源码七阶段通过：fmt、workspace all-target check、strict Clippy、workspace all-target test、Worker/Supervisor build、公共回放 examples build 和 protoc 35.1 schema check。2,410 tests / 61 groups、零失败零忽略，13 crate 架构声明、45 组独立核验通过；编译输入 849、全输入 1,292。新增五项行为测试覆盖旧完整投影 golden、完整决策字段、来源精确重组、异任务/Context/digest/index/offset/window 拒绝、UTF-8 与来源缺失/篡改/伪造。最初测试误认 ASCII 样本包含 Unicode 及测试转换 lint 的现场留存；修正测试并以独立 Unicode 样本检查边界，最终完整验收通过，未改写原真实资料。

公开非测试接口读取上一轮真实 v8 最后 Context 的原始捕获：完整投影 10,519 bytes，决策视图 6,405 bytes；三个来源用三片精确重组，实际原文 Unicode 边界亦经过检查，scope/time/version 全值保持。这个字节对比只证明离线视图和切片契约，未经模型 tokenizer 或新供应商调用。当前库再次重放原 12 次调用/11 接受响应/11 反馈/120k reservation，原任务最后 input 8602 > 8000 仍被拒绝，完整消费接口仍拒绝；旧失败不追认为成功。

**本轮尚未接入模型。** 默认 v3/window-v8、工具 schema、控制路径和原预算不变。新接口无 IO、网络、Worker 调用或权限续期，仅格式化已持有的历史捕获；未安装模型 evidence 工具、运行期查询计费、当前来源访问撤销检查及实际送达关联。下一步必须在显式版本化的会话/视图里补齐这些约束，不能把缺少文档的视图当作旧版完整 Context，也不能把切片调用计为已计费的实时来源读取。零新增供应商调用、试演、正式执行及运动；深入参考、自主学习、迁移、训练、视频及真机验收仍未完成。

证据目录：`tmp/learning-decision-context-qualification-2026-10-19-r1/`。核心记录为 `bounded-learning-decision-foundation-acceptance.json`、`decision-foundation-verification.json`、`decision-context-source-delta.json`、`qualification.json`、`independent-script-results.json`；最终文档核验另记 `final-source-verification.json`。


### 2026-10-19：Worker 证据读取已实施，完整验收仍未通过

既有本地 learning JSON 协议增加显式 version 4 的 `LearningSimCommand::Evidence`；旧命令仍使用原 version 1/2/3。新增经构造及反序列化校验的 `LearningEvidenceRequest`，只含原 Context ID、来源序号、完整来源摘要、字节起点和 1–4,096-byte 上限，不接收文件路径、URL、权限或执行字段。相对上一轮决策接口基础，共修改六份既有 Rust 输入、新增三份普通实现/测试文件；852 编译输入、1,295 全输入，无新 crate、目录架构、依赖、feature 或依赖边。

Worker 只保留最近一次成功 Context 的来源目录快照。每次 Evidence 都先消耗原 StateQuery 额度，记录原请求时间、独立因果 ID 和不续期的至多 100ms 截止；错误 Context 也形成已扣账的 Binding 拒绝。序号、摘要、当前目录身份或当前来源记录不匹配，源文件字节/权限/链接改变，缺失文件、无效 UTF-8 起点、空片或 EOF 都拒绝。普通 IO 工作者无设备或许可，队列及结果各一槽；过期或取消不提前回收未完成工作的槽位，不以晚结果覆盖后续查询。停止先确认，取消证据随后记录，不 join 文件读取线程。来源复用原 scope/time/version、原清单与文件摘要；新的请求时间不刷新来源观察，执行权限、模型送达、生产者/物理真实性和当前 Memory 仓库验证仍为假。

**MemoryReply 在这个新入口全部明确拒绝**，即使旧固定副本仍完整可读；尚未安装当前仓库访问核验，不能称为已支持 Memory 证据按需读取。这不改变旧完整 Context 的历史资料语义。模型尚无 Evidence 工具、分发或新会话/窗口版本；默认 v3/window-v8 保持原完整 Context。之前纯格式化函数仍不承担查询计费，不能把本 Worker 入口与纯函数的证据范围混为一谈。

新增七项行为测试通过：闭合版本化请求校验、真实 Context 后精确 UTF-8 重组、绑定错误扣账、共享额度耗尽、停放 IO 的到期/占用/停止顺序、文件变更拒绝和未经当前访问确认的 Memory 拒绝。独立启动当前 Worker，在受控参考资料上验证三次 Context、48 次共享查询、原清单/时间/版本及逐字节内容，错误或旧绑定、错误摘要/序号、EOF/非法 UTF-8、内容篡改、权限和硬链接变化均拒绝；原 wire 在输出前已持久化，最终停稳且进程 exit 0。该核验零模型/供应商调用、候选、试演及运动；不是搜索、学习或任务成功证据。三个当前公共模型 API 回放继续保持旧完整投影 golden、原真实快照重组及旧 v8 12/11/11/120k 失败历史，完整消费仍拒绝。两个额外公共只读探针检查原失败前缀与关闭记录，共六项独立公共探针通过。

**完整验收不合格，不能作为新版本通过。** 两轮均保留原源码和失败日志：

- 第一轮六个非测试阶段通过，旧 v2/window-v6 的 post-trial Context 用例返回 Capacity。76 份原现场和原测试程序已冻结。九份原 Context 中六份 Expired、三份 Prepared；原 100ms 未变，原投影共 55,500 bytes，已记录请求最高估计 7,983，下一请求与 close 均未持久化。公共接口逐份复核原反馈，未构造缺失请求。相同原测试程序两次单独复测通过，不追认原整轮。
- 第二轮六个非测试阶段仍通过；完整测试在 brain_session 组中 85 passed/3 failed 后退出 101。失败为历史异坐标系恢复回放、删除后发布用例的构造阶段，以及原目标回放。193 份原文件、五个原目录和原测试程序已冻结；三项各两次原程序单独复测均通过，原整轮仍失败。剩余五个目标单独补跑全部通过；两者合计覆盖 61 groups、2,414 passed/3 failed/0 ignored。没有将六次复测加入通过数来替换原失败。

异坐标系用例的公共冷读取进一步证明：原关闭记录含 56 条命令、14 个输入，未处置输入、未完成本地写入、晚记录均为零，但 ingress_end 缺失，因此完整命令历史正确拒绝。它不是“原 Context 已到期”或物理结果失败的同义说法。另两项原日志为 StaleFeedback，不能构造成功回执；原场景的物理和记录结论按各自资料保留。根因与修复尚未完成。检查时磁盘报告使用率 98%、约 13GiB 可用；这只是环境事实，不能认定为延迟或失败根因。未清理旧证据，未增加预算、期限或纠正额度，也未修改这些旧用例以获得通过。

证据：`tmp/learning-evidence-owner-qualification-2026-10-19-r1/` 与 `-r2/`。当前阶段状态为 `-r2/learning-evidence-owner-status.json`（`full_qualification_passed:false`）；还有 `public-worker-verification.json`、`original-failure-verification.json`、`original-close-verification.json`、`original-brain-session-failures/`、补跑日志及最终源码核对。后续先处理生产者关闭证明和 StaleFeedback 时效问题，再完成当前 Memory 访问核验、模型证据工具、显式会话版本及送达关联。完整自主学习、深入参考、迁移、训练、视频与真机仍未完成。

最终校验曾发现补跑后当前入口程序摘要与原全构建不一致。恢复同一固定源码、原 Worker/Supervisor 构建组合后，四份程序摘要均与原记录全值匹配；未改源码。恢复前未捕获具体变体摘要，因此不推断变体或 feature 的具体差异；补跑日志及原失败结论仍独立保留。


### 2026-10-20：过期目标拒绝保留与输入结束判据验收

前一阶段留下的三项原失败没有被改写。其中缺少 ingress_end 的关闭记录，原本就不能凭 Stop 回执证明输入生产者结束：这是两个独立事实。运行时没有新增等待读取线程、补写 EOF 或放宽关闭判据。异坐标系恢复测试保留全部历史隔离、新观察、恢复动作与原记录回放检查，改以实际关闭 stdin 结束，再明确检查原 Eof；另增确定性进程测试，保持 stdin 打开直到 Worker 停稳退出，确认原 ingress_end 仍缺失且完整历史拒绝。

StaleFeedback 仍按原 100ms 拒绝。修复的是拒绝后的证据丢失：原实现已结算物理子动作后返回 Goal 错误，会跳过后续子动作归档与调用结果。现在 Goal 错误仅持有已结算的领域结果和原目标评估时间，绝不持有设备、执行器或活许可。普通非控制路径先写入、关闭并公共回放核对子动作原包，再返回明确失败回执，分开 `physical_child_verified` 与 `goal_verified`/`verified`/`task_completed`。调用记录及已接收的有界队列输入按原次序保留，随后仍返回原 Goal 错误；若归档或报告失败，则将该错误附在原 Goal 错误上，不能取代原拒绝或生成成功回执。

原反馈采样时间、时钟域与目标评估时间分别保留。回执中的 `observation_refreshed:false` 指原子动作反馈未被刷新；嵌套 `feedback` 是报告时真实读取的当前停稳进度，其时间单独标明，不参与重写原目标决定。没有通过回拨评估时间、重复标记旧观察或延长许可来接受过期证据。默认模型会话、工具和 learning query 账本不变。

第一次全量通过 2,419/61 后，最终精度复核发现新增失败回执对进度 JSON 的重解析缺陷：受控格式样本中的 212.60291625469299 被旧浮点读取器改成 212.602916254693，192.09372712298546 改成 192.09372712298543。它们是序列化反例，不是实际目标或轨迹。原失败测试、源码、原程序和输出保存于 `tmp/goal-rejection-phase-2026-10-20/decimal-before-fix/`；没有修补旧原始文件。最终实现只序列化新拒绝元数据，再嵌入可信进度生成器的原 JSON 字节；不重新解析浮点数，不依赖新的 serde feature，拒绝非对象元数据和已有 feedback 字段的覆盖。第二轮因借用方式的严格 Clippy 检查失败，日志与源码亦保留，未运行该轮测试；最终第三轮重新完整验收。

相对前一证据读取阶段，共五份既有 Worker Rust 输入修改、两份既有会话模块内普通私有实现/测试文件新增；后者分别承载结果记录投影与行为测试，不引入新模块所有权、crate、目录架构、依赖边或 vendor。core/runtime 的时效、安全、预算与设备控制源码不变。构建在固定摘要的当前工作树进行，同时保留完整源码副本；不是隔离 checkout 的构建。第三轮七阶段均 exit 0：fmt、workspace all-target check、strict Clippy、workspace all-target test（no-fail-fast）、Worker/Supervisor 与公共 examples 构建及 protoc 35.1 schema 检查。2,420 tests/61 groups、零失败零忽略，13 crate 架构检查通过；854 编译输入、1,297 全输入均核对。

六项独立公共核验通过：

- 两个新实际 Worker 进程分别保持 stdin 打开后 Stop/正常退出，及通过真实 EOF 结束；公共命令关闭接口分别验证“记录写完但输入结束未知，拒绝完整历史”与“原 EOF 已观察，完整历史通过”。均无模型、运动或供应商调用。
- 受控虚拟时钟实际 Sim 子动作原包通过公共因果回放。原采样 3,400,000,000ns、目标评估 3,620,000,000ns，子动作验证通过而目标仍拒绝，来源时间没有更新；归档不可用样本没有伪造子动作包或投影。该样本是进程内控制测试及测试投影，不是实际管道交付或模型消费证据。
- 既有实际 learning Worker 的三次 Context/48 次共享查询入口再次通过；原绑定、文件校验与拒绝规则不变。
- 三个公共模型 API 探针继续保持旧完整投影 golden、原真实 Context 逐字节重组及旧 v8 12 调用/11 接受/11 反馈/120k 的失败历史。最后完整消费仍拒绝，未使旧 input 8602 超限任务变为成功。

原 76/193 文件失败语料和原测试结果仍保留，复测或新版本通过不追认旧任务完成。本次没有确定两个原 StaleFeedback 的操作系统延迟根因，也没有宣称调度抖动已消失；修复的是合法过期拒绝时的可记录性、明确失败反馈和测试中错误的关闭前提。

最终证据：`tmp/goal-rejection-qualification-2026-10-20-r3/goal-rejection-and-close-acceptance.json`、`new-behavior-verification.json`、`public-worker-verification.json`、`prior-public-api-verification.json`、`qualification.json` 及最终源码核验。上一轮全量不通过状态由本次最终源码验收取代，原失败记录保留。当前 Memory 证据访问仍未接入，模型 Evidence 工具/新会话版本/送达关联和真实自主学习闭环仍待完成；本次不新增供应商调用、模型任务成功、训练、视频或真机证据。


### 2026-10-20：当前 Memory 证据访问验收

Worker 的既有 Evidence 入口现从任务启动时的操作员配置获得独立仓库路径和 principal/robot 范围，在原有普通 IO 线程中重查来源。模型不能提供或改写仓库路径，也不持有仓库写入器、设备、许可或执行器。未配置仓库、Disabled/Expired/Cancelled 等非 Available 原回执继续拒绝；不能凭旧固定副本授权读取。

每次分段读取都先核对原 Context、当前目录身份、原记录/完整摘要和原文文件，再解开原 Memory envelope、完整 payload 摘要、任务/会话/时钟/范围/兼容条件及有界命中档案。当前 Memory 整档在来源重采集前后重开比对，来源原包独立检查，缓存命中仍重新检查当前文件；来源核验后再次取民用时间检查保留期限。只有每一条原命中仍以完全相同的记录、版本、内容、条件和来源通过当前查询，整份旧文档才允许读取。删除、版本变化、失效、范围变化、来源缺失/损坏、权限或链接不符均拒绝整份材料，不返回部分敏感内容。当前档案代次低于原查询同样拒绝。零命中的历史文档也须重开当前有效范围仓库；零条原命中不表示当前整个仓库为空。

回复保留原 source manifest、时间、版本、完整摘要及 UTF-8 原文切片，不重编码正文数字。仅在所选 Memory evidence 内增加 `selected_memory_access` 点时核验元数据，包括实际当前整档 SHA-256、代次、所选命中数及保留期限时钟。`current_selected_hit_count` 只统计本次原选择重新核验的命中，不概括当前仓库所有结果。整份 Context 的 `memory_current_repository_verified` 仍为 false；原观测未刷新，不提升生产者或物理真值认证，不授予执行权限或持续访问租约。核验完成后未来发生的撤回不因本回执失效而自动通知既有消费者；下一次读取必须重新核验。

每次读取继续预留原 StateQuery，共享 48 次上限，最多原 100ms/任务余量，无自动续期或免费重试。有界请求/结果槽和过期、取消后在实际 IO 完成前保留占用的行为不变；停止不加入该线程。没有新增依赖、crate、层或依赖边。相对上次通过版本改动十一份既有 Worker 实现/测试输入、增加三个既有模块内普通实现/测试文件，零删除。

完整固定源码验收：`tmp/learning-memory-evidence-qualification-2026-10-20-r1/`，七阶段全部 exit 0，2,425 tests/61 groups、0 failed/ignored，13 crate 架构通过。857 编译输入、1,300 全输入及四份入口/公开示例程序摘要核对；当前树构建同时保留完整固定源码副本，不称为隔离 checkout。新增三项守卫行为测试与两项实际 Worker 集成测试，覆盖原回执绑定/摘要/期限、相同但过期记录、空历史的当前仓库要求、来源撤回/损坏/恢复、删除、版本变化和外来范围。版本变化用例是显式受控档案变更，并不声称新增来源更正流程或物理事实。

独立公开接口探针启动实际学习 Worker，注册既有停止动作来源，完成 13 次共享查询；检查每段原文、原元数据、先持久化再输出和实际整档摘要。来源缺失、损坏、权限变化及硬链接均拒绝；恢复原始文件后读取通过且时间未变。公共 MemoryArchiveStore 的 CAS 删除实际记录后，旧原文与来源包仍存在，后续分段读取仍拒绝。另一次实际 Worker 的 48 次查询兼容核验、Stop/真实 EOF 区分、受控过期目标的原子动作公共重放，以及三个旧模型公开 API 探针均通过。独立程序不进行供应商调用或新学习执行；旧 v8 的 12 调用/11 接受/11 反馈/120k 失败历史继续拒绝完整消费，旧失败资料未改写。

最终结论见 `memory-evidence-acceptance.json`、`memory-evidence-verification.json`、`qualification.json` 和最后源码/文档摘要核对。当前阶段只完成 Worker 的当前 Memory 访问与可复核分段结果；模型 Evidence 工具、新会话/window 版本、实际送达关联、深度参考阅读、真实试验/正式执行、自主学习迁移、训练、视频和真机仍待完成。默认完整 Context 模型路径没有改变。


### 2026-10-20：证据工具与实际读取回复的模型适配边界

新增 `ToolKind::ReadEvidence` 和 `ToolArguments::ReadEvidence(LearningEvidenceRequest)`，声明 `read_evidence` 的五个必填字段：原 Context ID、来源索引、完整来源 SHA-256、UTF-8 字节偏移和最多 4,096 bytes。参数直接进入已有协议的验证类型；不接受路径、URL、principal、robot、许可、权限或未知字段。保留九个工具的原 allowlist 上限，不新增协议版本、crate 或依赖。旧学习 profiles 不允许该工具，声明 schema 不等于 Supervisor 已提供或调度它。

新增公开纯 API `learning_context_evidence_result_feedback`，由调用方独立提供原完整 Context、原任务和精确 selection。该函数验证真实读取回复的封闭字段、原任务/会话/时钟、因果 ID、后续查询序号、原预算上限、100ms/任务余量窗口、累计 status，以及明确成功/拒绝结果；可用切片必须与原 Context 的来源、元数据及 UTF-8 原文精确一致。绑定错误、容量、来源不可用、过期及取消不会变成健康空数据，过期拒绝不被重新标记为有效读取。该 API 验证原记录所报告的费用和时间，不执行或退款查询，不打开仓库，不检查真实墙钟交付。调用方仍须关联当前模型 reservation、跨调用单调费用、原始来源、实际传输窗口和后续模型接受；重复调用纯格式化函数不会证明发生了新的读取。

Memory 来源需要符合闭合字段的所选当前访问声明，并关联原查询 envelope/完整 payload 摘要、历史档案、任务/机器人范围、代次、记录数及保留时钟。整个 Context 的当前仓库、新鲜度、认证和模型送达声明继续为 false。当前整档 SHA 只作为 Worker 声明保留；当代次推进但原记录仍保留时，纯适配器无法独立判断新的整档摘要是否真实，测试明确不将任意非零摘要提升为认证。实际仓库重开与来源检查仍由上一阶段 Worker 执行。本 API 不刷新原观察、不授予持续租约或执行权限，也不证明完整来源或模型已消费。

测试资料是上一阶段实际公开 Worker 的四个 Context/24 个读取结果原文，逐份与原保存 wire 的摘要核对后纳入有界 fixture。21 个结果（7 Prepared、14 明确拒绝）在有效原 Context 下通过新绑定。其余三份属于一个已有接口缺口：未配置 Memory 的 Worker 仍会记录一次 Disabled 查询费用，后续 Context 的 `memory_configured=false` 与正数 `original_memory_queries` 组合被既有完整 Context 模型适配器拒绝。三份读取本身分别是来源拒绝、旧绑定拒绝和原 TaskOrigin 切片；新 API 因原 Context 不合适而全部继续拒绝，没有把它们伪装成三次 Worker 读取失败、改写原费用或放宽旧模型契约。专项测试和新实际进程 SDK 检查都保留这三次拒绝。此组合的完整模型兼容仍待处理，不能据此声称所有公开 Worker 历史都可被模型消费。

固定源码验收目录 `tmp/model-evidence-reply-qualification-2026-10-20-r1/`：七阶段全部 exit 0，2,433 tests/61 groups、零失败零忽略，13 crate 架构通过；861 编译输入、1,304 全输入和四份入口/示例程序摘要核对。源码在固定的当前树构建并保留完整副本，不称为隔离 checkout。相对上一阶段，五份既有 OpenAI 适配器输入修改、四份该模块内普通实现/测试/fixture 文件新增，零删除；八项新增行为测试，无 Worker、核心、安全、控制源码、预算、期限、Cargo 配置或依赖边变化。

独立公开核验重新启动实际 Worker：原 48 次共享查询检查通过；Memory 分段来源撤回/损坏/权限/链接/恢复及公共 CAS 删除的 13 次查询也通过。再链接公开 SDK，分别核对 21 份旧原结果与 21 份新实际结果，另两组各三份不合适 Context 继续拒绝；原文、元数据和费用关联保持一致。另单独向六个公开旧学习构造器仅传入新 Evidence 工具，全部以 InvalidTool 拒绝，避免由其他旧工具掩盖拒绝原因。三个既有公开 API 探针保持旧完整投影 golden、真实 Context 原文重组，以及旧 v8 12 调用/11 接受/11 反馈/120k 的失败历史；原全消费拒绝未改变。上述新读取场景模型计数为零，无新增供应商或模型送达证据。

第一次新增 SDK 探针因按修改时间混选不同 Cargo 构建变体的 protocol/serde 依赖而未能编译，并非出现新的依赖版本或生产源码错误。原脚本、源文件、构建错误与驱动日志保存在 `public-feedback-link-mismatch/`；修正探针为根据当前适配器实际 Cargo 依赖指纹选择完全匹配的库，所选路径和摘要另行保留，然后重新通过。七阶段原完整检查结果与源码没有更改。本轮一度观察到可用磁盘不足 1GB，后恢复到约 4GB；未清理旧证据，也不将空间变化认定为上述逻辑或编译变体问题的根因。

最终结论见 `evidence-reply-acceptance.json`、`evidence-feedback-verification.json`、`qualification.json` 及最后源码/文档核对。下一步是显式新会话/window 版本、实际模型读取分发、原 wire 持久化及下次已接受模型输入的关联；本轮尚未启用这些路径。原默认模型仍使用完整 Context，未解决旧真实供应商的 8k 输入超限，也未新增真实参考深读、试演/正式完成、学习迁移、训练、视频或真机验收。完整愿景保持未完成。


### 2026-10-20：显式 v4 证据会话与 window-v10 — 集成通过，真实任务仍超容量

新增显式 `bounded-learning-context-v4` 会话。Supervisor 必须同时提供 `--learning-context --learning-proposal-recovery --learning-evidence` 并保留记录目录才启用；配置 Memory 时仍使用操作员原范围。模型可在允许的阶段从当前动作、Evidence 及可选 Memory 中选择一个精确 schema。必须更新 Context、初次 Memory 和取消时仍保留原单工具门槛；未知函数不执行，最多两次原 schema 纠正。模型无路径、URL、仓库、设备、执行器或许可入口。旧会话和默认非 Evidence 路径不变；这不是新增架构边或依赖许可。

Evidence 实际经既有 Worker v4 协议分发，原 wire 和 source pin 在反馈前独占持久化。适配器独立保存最近 Prepared Context，检查当前模型预留、阶段、跨 Context/Memory/Evidence 单调共享查询、原截止时间与墙钟窗口。明确拒绝仍计入原账本；模型选择不能刷新已过期观察或绕过当前 Memory 来源撤回。保持 24 次模型调用、250k token reservation、每请求 8k 输入、48 次共享查询、100ms/任务余量、原候选/试验限额和两次纠正。无 Worker、核心、安全或控制源码改动。

窗口 v9 将最新 Prepared Context 转为历史决策视图，完整来源留在原 journal；旧 Context 改为明确的 journal 引用。已经进入随后已接受模型响应的 Evidence 切片才可退休，最新尚待消费切片保留。v10 另对决策和最新读取的重复字节数组/任务身份采用可逆元数据字典，保留可直接填入选择参数的 `source_read_references`；已消费的直接 Memory 留明确历史引用。正文 UTF-8 原文、原时间、版本、费用、摘要及所有 false 权限/认证标志保持。小数通过精确原文往返检查后才可压缩，不将浮点重解析后的近似结果当原文。未知、非规范或不符合封闭形状的内容不压缩。v9 原 root 仍按原算法重放，旧 v6/v7/v8 路径不变。原 v9 实际失败请求在 v10 的离线消息投影为 22,664 → 18,239 serialized bytes；不是实测 token 降幅或任务成功证明。

新增公开 `verify_learning_evidence_results`，关联独立原任务、全部原 Context/读取/可选范围 Memory、原模型预留、原 wire 及下一条已接受的规范化模型请求。它区分决策、证据切片与直接 Memory 数量；缺失、重复、改写、错范围、旧 profile、末段无后续已接受响应等继续拒绝。纯 SDK 不证明供应商身份、物理真值、整个外部文档阅读或执行授权。只读 `--learning-context-model-replay` 对 v4 调用该 API；直接 Memory 需要独立 `--context-robot`。

最终固定源码验收目录 `tmp/learning-evidence-v4-qualification-2026-10-20-r2/`：七阶段全部 exit 0，2,443 tests/61 groups、零失败零忽略，13 crate 架构通过；869 编译输入、1,312 全输入、四份入口/示例程序摘要固定核验。构建发生于固定当前树并保留源码副本，不称为隔离 checkout。第一轮 v9 的 2,440 tests/61 groups 全通过和独立核验资料也保留在 `-r1/`。最终版本的独立实际 Worker 48 次共享查询、当前 Memory 撤回/损坏/权限/链接/恢复/公共 CAS 删除的 13 次查询均通过。独立公开 SDK 与只读 CLI 验证实际受控 Worker 的六模型回合、五查询、两 Context、两读取（一个可用切片），并保留缺失/改写/旧 profile 拒绝；这是受控规范化模型回调，不是真供应商任务。三个旧公开 API 探针及原 v8 失败保持原结论；新 SDK 也冷读验证了原实际 v9 的七调用失败，未追认完成。

真实 DeepSeek Pro 共保留三项独立任务，使用原授权凭据的内存/子进程环境值，不写入源码或日志。第一项为 v9：7 调用/70k reservation、6 接受/6 反馈，最后 8,094 输入超出原 8,000 上限；没有实际 Evidence 读取、候选或试验。后两项使用同一已通过检查的 v10 程序，但输入任务指令不同，不能当同输入对照实验：

- 首项 v10：8 调用/80k、7 接受/7 反馈；实际读取历史 MemoryReply 的首 4,096 bytes。模型把历史 Memory 误当外部 Reference，下一请求报告 8,902 输入而拒绝。两份 Context、一次 Memory 和一次真实读取全部保留。
- 小片段任务：明确先搜索、区分 Reference 与 MemoryReply，并要求每次至多 512 bytes。9 调用/90k、8 接受/8 反馈；实际搜索到外部参考，三份 Context、一次 Memory、一个 Reference 首段 512 bytes 保留，下一请求报告 8,545 输入而拒绝。外部检索只保留截断前缀，读取这个前缀也尚未完整完成，更不是外部全文深读。

两次 v10 原模型关闭历史及每条原读取经独立公开 SDK 核验通过；完整送达 API 和只读 CLI 均正确拒绝，因为最新证据之后没有已接受模型响应。不能把成功 IO、模型自述或已拒绝的下一次读取提议计作有效消费。三项真实任务均没有候选接纳、试验、正式动作或任务完成；未增加任何预算来制造成功。512-byte 实验说明仍需削减累计决策/工具上下文，不能声称缩小片段已修复容量问题。

验证辅助脚本存在一项独立记录事故：复制的小片段 runner 改了摘要目标，却未改 stdout/stderr 循环文件名；第二任务的已脱敏驱动输出覆盖了第一 v10 任务的驱动输出，随后摘要目标缺失使 wrapper exit 1。第二任务输出已移至独立路径；原脚本、错误及第一任务原输出摘要保留，原第一任务驱动输出本身已丢失，未伪造恢复。两任务完整模型 journal、原 Worker 文件和生产 wire/pin 未覆盖，已逐文件摘要复核。记录见 `validation-output-preservation-incident.json`；不能声称所有驱动日志原文均保留，也不能把 wrapper 失败当产品源码测试失败或重复发起供应商任务。

最终结论见 `learning-evidence-v4-acceptance.json`、`actual-provider-v4-verification.json`、`v4-verification.json`、`qualification.json` 和最后源码/文档摘要核对。本阶段完成显式工具分发与可核验历史的集成和回归，**真实自主学习任务仍失败于容量，整体验收未完成**。未配置 Memory 却有 Disabled 查询费用的既有 Context 兼容缺口仍保留；深入参考、自主学习闭环、迁移、训练、视频和真机仍未完成。


### 2026-10-20：window-v11 的消费账本与真实分段送达

新显式 v4 会话的默认历史投影升级为 window-v11；原 v9/v10 算法和原记录仍独立回放。已进入随后已接受响应、且已有下一完整确认回合的旧 Evidence 调用/结果对，改为一份紧凑读取账本，保留原 turn、Context/来源选择、偏移/返回范围、费用序号、明确 health，并在完整 manifest 关联原对摘要和原 read wire 摘要。最新待消费结果继续完整保留。按原回合位置判断，不因中间非执行 schema 错误被过滤而错算消费位置。账本不是完整来源阅读、当前访问或执行许可证明。

证据阅读、候选及试验反思的原模型文字继续保留；旧证据对退休时，其原文字仍作为模型笔记保留，不以压缩之名丢弃学习上下文。发现、搜索和 Context/Memory 查询自身的说明文字只留原 journal，相关调用及实际结果另按既有规则保留。只有检索原文与最新完整 Context 的 Reference 材料逐值精确匹配，重复检索正文才替换为带 Context ID、来源索引和完整摘要的明确引用；不匹配或未知材料原样保留。来源正文仍须经实际 `read_evidence` 获取，引用不冒充模型读过正文。新 profile、原消息摘要、退休来源和说明文字摘要均记录在 manifest 中。模型额度、历史上限、原查询账本、时效与权限未增加；没有改 Worker、控制、安全、核心、Supervisor 源码或依赖边。

三项新行为测试以原真实 v10 失败请求及原完整已接受回合构建材料：旧 v10 的规范化消息与 manifest 全值一致；最新证据片段不退休；来源不匹配时不替换；消费账本保留实际范围/费用且原阅读笔记不丢失。原模型错误反馈在首版测试材料重组时错误地写为 is_error=false，专项比对明确失败；按实际已记录请求中的 true 修正测试材料，未改原供应商文件。原构造失败日志保留。另一次完整候选资格检查止于严格 Clippy 的 if_not_else 写法要求，原 `-r3/` 失败资料及固定源码保留，不算通过；修改写法后重新完整检查。

最终目录 `tmp/learning-evidence-v4-qualification-2026-10-20-r4/`：七阶段全部 exit 0，2,446 tests/61 groups、零失败零忽略，13 crate 架构通过；870 编译输入、1,313 全输入及四份入口/示例程序摘要固定核验。相对上一轮只改九份模型适配器实现/测试输入、新增一份测试 fixture；零删除、零新增依赖/边。源码在固定当前树构建并保留副本，不称为隔离 checkout。22 项相关专项测试不重复计入完整测试总数。实际 Worker 的 48 查询检查、Memory 来源撤回/恢复/公共 CAS 删除的 13 查询检查、受控 v4 的公开 SDK/只读 CLI、三个旧公开 API，以及原实际 v9/v10 失败的冷回放均通过；原模型 journal/Worker 字节摘要不变。原 v10 驱动输出覆盖事故仍按前节披露，不以此宣称原驱动输出恢复。

离线原失败输入的规范化消息为 24,051 → 21,543 serialized bytes；保留阅读笔记后的这一最终值替代开发中曾去掉更多文字的 21,195。字节变化不是实际 token 降幅或完整任务证明。整轮检查中不并行编译探针或启动新模型任务，以免干扰时效敏感测试。

相同小片段任务指令下，一项新真实 DeepSeek Pro v11 任务保留了 11 次调用/110k reservation、10 次接受/10 次确认反馈，约 24.2 秒退出，未发生外层超时。最后输入为 8,607 > 原 8,000，响应留存但不执行。原查询额度、截止时间、输入上限及 schema 纠正次数未重置。实际记录为三份 Context、一次直接 Memory、三次可用证据读取；零候选、零试验、零动作、task_completed=false。

独立公开 SDK 核对完整关闭历史、每条原读取与独立原 Context/精确选择/实际反馈。前两次读取是同一 MemoryReply 的 [0,512) 与 [512,1024)，均进入随后已接受规范化响应，共 1,024 bytes；这证明局部规范化送达，不证明整份 6,805-byte Memory 文档消费或理解。第三次读取是 Reference 的 [0,512)，其随后响应因输入超限拒绝，不能计作有效消费。完整送达 API 和只读 CLI 仍正确拒绝。原 Reference 是 1,866-byte JSON，正文只保留 1,600 bytes、truncated=true；首段读取、完整保留前缀与完整外部文献深读是不同范围，目前后两者也未完成。

真实模型的原文字显示，它在搜索提议因必须更新 Context 而拒绝后，把 `current_access_granted:false` 理解成原 Memory 查询被拒绝，额外读取 MemoryReply 并反复解释工具切换。该标志实际不授予当前访问或持续租约，不能单独代表原查询 health；当前退休引用对原查询结果的表述仍需更明确。这是后续证据展示/有界工作笔记改进的具体输入，不能通过丢弃阅读笔记、提高预算或只限制更容易的样本来追认成功。另有源代码审查项：私有投影对不成对的异常消息尾项需保守处理，后续补防御与测试；当前正常 Conversation 请求使用已确认的成对回合，不据正常回归声称覆盖所有畸形历史。

最终结论见 `learning-evidence-window11-acceptance.json`、`actual-v11-verification.json`、`prior-v10-verification.json`、`qualification.json` 及最后源码/文档核对。本阶段新增真实的两段局部送达证据，但**累计容量、外部参考阅读和自主仿真闭环仍未完成**。Memory health/访问语义、显式有界工作笔记及异常历史保留是下一步工作；未配置 Memory 却有查询费用的既有 Context 兼容缺口仍在。迁移、训练、视频、真机及完整愿景保持未完成。


### 2026-10-20：window-v12 的显式有界笔记与原 Memory health

新显式 v4 会话默认使用 window-v12。退休的 Memory 引用现在保留 `original_query_health` 和 `original_query_available`，并明确 `current_access_granted:false` 不等于原查询被拒绝，也不授予持续访问租约。Available 与 Expired/Unavailable 等原结果分别显示；原回执、当前访问重核验、原时效与权限未变。原 v9/v10/v11 规范化算法及真实失败历史继续按原版本回放。

模型可在 `read_evidence` 或 `submit_dance_candidate` 的同一原响应中，给出恰好一段三字段 JSON 文字：`working_notes_profile:"learning-working-notes-v1"`、`through_evidence_query` 和 `notes`。笔记最多 1,024 decoded UTF-8 bytes；覆盖序号必须等于该响应之前实际已返回的最近一条已识别 Evidence 查询（尚未读取时为 0），不能引用未来、跳过最新结果或超出原 48 查询上限。新指令要求笔记包含仍需保留的发现、不确定性和约束，不增加函数、协议字段、模型调用、输出额度或控制路径。

只有显式有效的累积笔记才可在新请求中替代较早、已覆盖的阅读说明或较早显式笔记；原完整 ModelResponse、ToolResult 和来源仍保留在 journal，退休文字关联原 turn 和完整摘要。最新笔记文字/函数调用、当前待消费切片及实际候选/试验结果保留。未知阅读结果、未提供笔记、未知/重复字段、过长文字、错误覆盖范围或无效后续笔记不授权扩大退休范围；原文不被静默截断。笔记仅是模型自行提出的有界工作记录，`summary_semantics_verified`、生产者认证、完整来源消费、当前访问及执行权限均不提升。正确的摘要格式不证明摘要语义真实、资料被理解或任务完成。

v12 还保守保留不成对异常历史的尾项；旧 v11 的既有投影不被追改。正常 Conversation 仍从已确认的成对回合构造请求。实际 Worker 的受控六模型回合核验加入了两段明确笔记：初次覆盖 0，后次覆盖原 Evidence query 2；原选择失效仍返回 Binding，原五查询/两 Context/两读取/一个可用片段/零动作不变。公开 SDK 和只读 CLI 随后重开该历史，既核对笔记退休，也要求实际结果进入下次已接受规范化请求；这仍是受控回调，不是真实模型笔记服从证明。

七项新增行为测试覆盖原实际 v11 请求消息/manifest 全值兼容、有界累积笔记、错误/未来/陈旧覆盖和未知/重复字段、UTF-8 和 JSON 转义边界、较早有效笔记不被后来无效笔记扩大、原健康状态与租约分离、未知读取原文及不成对尾项保留。开发中的 ToolResult 可选 name 类型比较错误和严格 Clippy 的函数长度/空字符串写法错误均保留原日志；修正辅助职责和写法后通过，没有放宽 lint、测试或原预算。

最终固定源码目录 `tmp/learning-evidence-v4-qualification-2026-10-20-r5/`：七阶段全部 exit 0，2,453 tests/61 groups、零失败零忽略，13 crate 架构通过；873 编译输入、1,316 全输入及四份入口/示例程序摘要核对。原树固定构建并保留完整源码副本，不称为隔离 checkout。29 项专项测试不重复计入总数。独立实际 Worker 48 查询、Memory 撤回/恢复/CAS 删除 13 查询、受控 v4 公开 SDK/只读 CLI、三个旧公开 API，以及原真实 v9/v10/v11 失败的冷回放全部通过。原模型/Worker 字节与旧失败结论保留；无新依赖、crate、边、Worker/核心/控制源码变化。Supervisor 只更新非控制模型任务指令。

一项新真实 DeepSeek Pro v12 任务约 15.8 秒退出，8 调用/80k reservation、8 个接受的规范化模型响应、7 个确认反馈。这里“响应接受”包括非执行的无效工具提议，不表示八个动作成功。实际输入依次为 1,256、3,195、3,768、5,445、4,259、5,268、6,196、6,611 tokens，均未达到 8k；但它没有进入真正的 Evidence 读取，不能据此认定容量问题修复。

原记录显示三次调用当前未提供的工具：attempt 3 在 Named read_context 下提议 search_references；attempt 5 当前提供 search_references/read_evidence/read_memory，却提议 read_context；attempt 7 在 Named read_context 下提议 read_evidence。最后一次仍用搜索前的 Context 推导来源选择，原两次 schema 纠正额度已耗尽，因而没有执行或生成反馈，没有 Worker Evidence wire。模型文字反复把较早纠正结果中的 expected_tools 当作当前集合。原规范化请求确实记录 Strict policy 和 Named choice；本地 Runifold 0.10.1 的 Chat 编码代码把 Named 映射为 function/name 对象，DeepSeek 请求明确关闭 thinking，但未捕获本次真实 HTTP 请求体，不能凭这些事实宣称供应商已被强制或确定传输层根因。

独立公开核验确认完整关闭历史，以及两份 Context 和一次直接 Memory 的后续规范化送达；完整结果验证返回 contexts=2、memory_reads=1、reads=0、available_slices=0。这一成功范围没有实际证据片段。真实模型未输出可用有界笔记、未触发笔记退休；公开受控笔记测试不能替代它。零候选、零试验、零动作、task_completed=false。旧 v11 的 8,607 超限、两段 1,024-byte 局部送达和所有旧任务各保留原结论。

最终结论见 `learning-evidence-window12-acceptance.json`、`actual-v12-verification.json`、`actual-tool-offer-failure.json`、`prior-v11-verification.json`、`qualification.json` 和最后源码/文档核对。下一步须明确每条新请求的当前工具集合，使历史纠错与当前 offer 分开；必要时进一步核验实际供应商编码。保留原两次纠正、所有费用、时效与已失败任务，不以重置额度或虚构读取消除失败。实际累积笔记、容量修复、完整参考阅读、候选试演/正式完成、自主学习迁移、训练、视频、实机及完整愿景仍未完成。


### 2026-10-20：window-v13 的当前工具快照与历史纠错作用域

新显式 v4 会话默认采用 window-v13。在当前 Native tools 和 tool_choice 全部设置之后，每条规范化请求最后追加一份有限 `kinetra-current-offer-v1` 用户数据帧，严格镜像本请求的真实工具名称与 choice，作用域为 this_request_only，执行权限仍为 false。完整工具定义、choice 和实际快照分别摘要关联到 manifest；回放从独立原消息和本次已记录工具定义重新计算，缺失/替换的快照或不匹配的选择会拒绝。空集合、重复/过长/非法名称及不属于集合的 Named choice 拒绝；不扩大原最多九个工具的限制。该帧描述模型当前能提议什么，不授予设备或物理执行权。

遇到原非执行 schema 纠正，紧随其后的下一条请求仍保留原完整 expected_tools，以便真正纠正。只有之后已有完整确认回合，较早纠错才转为标记 historical_schema_correction/original_request_only 的原 journal 引用；保留原被拒提议、未执行事实、原 turn 和完整摘要。过时工具集合留在原记录和完整 manifest，不再作为后续模型指导。未知字段、无法匹配或不符合闭合原格式的纠错原样保留。此退休不宣称纠正已经成功，不退款、重置或增加原两次纠正额度。

当前集合包含 Evidence/候选函数时，快照还给出笔记格式指导、1,024-byte UTF-8 上限和实际最近已返回 Evidence query；指导只列当前确实提供的相关函数，不填应用自编的“发现”或伪造笔记。原 v12 的有效覆盖/保留原文规则继续成立。完整来源、最新切片、模型原响应、错误与原费用仍留存，旧 v9/v10/v11/v12 按原算法回放；核心、运行时、Agent、Worker、Supervisor、原任务指令和依赖配置未变。

五项新增行为测试以原真实 v12 失败请求核对：旧消息/manifest 完全一致、当前 Named read_context 快照明确、旧纠错只作历史引用、紧邻纠错保留完整 schema、未知纠错不改写、工具定义/选择变化被摘要和回放区别、空/重复/不匹配集合拒绝，以及笔记指导引用实际最近 Evidence 查询且无授权提升。开发辅助编辑曾因格式化源片段不匹配中止，首份筛选日志为零项测试，未当作五项通过；测试模块接入后曾把原最近 query 错写为 9，实际原 Worker 三次 Evidence 的 query 为 5、6、8，逐文件核对后只修正测试预期为 8。原日志保留。受控实际 Worker 的四项 v4 测试也逐请求核对最后快照与实际工具集合，原查询和源字节关联不变。

最终目录 `tmp/learning-evidence-v4-qualification-2026-10-20-r6/`：七阶段全部 exit 0，2,458 tests/61 groups、零失败零忽略，13 crate 架构通过；876 编译输入、1,319 全输入和四份入口/示例程序摘要固定核验。当前树固定构建并保存源码副本，不称为隔离 checkout。相对 v12 八份模型适配器实现/测试输入修改、三份该模块内普通实现/测试/fixture 新增，零删除。独立实际 Worker 48 查询、Memory 撤回/恢复/CAS 删除 13 查询、公开 v4 SDK/只读 CLI、三个旧 API，以及真实 v9-v12 失败的冷回放均通过；原模型、Worker 与既有失败结论不变。

真实 DeepSeek Pro v13 新任务约 15.7 秒退出：10 调用/100k reservation、9 个接受响应/9 个确认反馈。独立核对十份请求的最终快照、Native tools 和 choice，十次模型提议均属于各自当前集合，全部 Named 选择也匹配；本任务没有再出现当前未提供工具的提议或纠正额度耗尽。这是单项任务的事实，不能宣称所有模型/后续任务的工具遵循可靠性已验证，也不能代替实际 HTTP 请求体的传输证明。

任务仍失败于原输入容量：最后请求报告 8,514 > 8,000，原响应保留但不执行。实际有四份 Context、一次直接 Memory 和一次 Reference [0,512) 读取；下一响应因容量拒绝，完整送达 API 与只读 CLI 正确拒绝，证据有效消费数仍为零。模型在第一次读取前给了普通说明，下一提议未带文字，均没有有效累积笔记或笔记退休。零候选、零试验、零动作、task_completed=false。Reference 仍是正文最多 1,600 bytes、truncated=true 的保留文档，不是外部全文深读。

最后请求消息体按 UTF-8 序列化字节分解：最新 Context 6,024 bytes、原初用户任务/指令 4,158、最新 Evidence 3,859、身体查询 2,352。字节分解不是 tokenizer 或因果实验，但明确显示决策输入中的重复来源元数据仍大；后续应在显式新版本中保留可读决策事实、原观测时间/版本/来源/有效性及可用来源引用，同时把不必重复展示的完整原包/元数据留在可复核 journal。不能用静默丢弃阅读内容、降低验收要求或提高原预算来追认成功。

最终结论见 `learning-evidence-window13-acceptance.json`、`actual-v13-verification.json`、`actual-current-offer-conformance.json`、`qualification.json` 和最后源码/文档核对。当前集合表达在本次真实任务中通过，实际结构化笔记、容量修复、完整参考阅读、候选试演/正式完成、自主学习迁移、训练、视频和真机仍未完成。原未配置 Memory/正查询费用的 Context 兼容缺口亦保留。完整愿景继续 active，未改成较小目标。


### 2026-10-20：window-v14 精简决策视图与完整保留参考记录送达

显式 v4 新会话采用 v14：只向模型提供选定决策字段和可用来源引用，完整原 packet/source metadata 留存 journal。原 scope、状态、观测时间/版本/来源/有效期以及数字原始表示保留，省略项明确标识；未知格式保持 opaque，不提升新鲜度、权限或完整消费。代表 Context 从 5,282 降至 3,225 UTF-8 bytes。旧 v9–v13 按原版本回放，原 24 调用/250k 预留/8k 输入/2k 输出、48 查询、100ms 和两次纠正上限不变，无新增 crate、依赖边、工具或控制路径。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r7/` 七阶段全部 exit 0，2,462 tests/61 groups、零失败零忽略；879 编译输入/1,322 全输入及四份入口程序摘要核对。架构、实际 Worker 48 查询、Memory 13 查询、受控公开 SDK/只读 CLI、旧公开 API 和真实 v9–v13 历史冷回放通过。受控验证不算真实模型服从或物理任务成功。

一项新真实 DeepSeek 任务在 29.3 秒后 Supervisor exit 2，非超时：13 实际请求、13 已接受响应、13 确认反馈，130k reservation。Reference 原保留 JSON 共 1,866 bytes，四次读取覆盖 [0,512)、[512,1024)、[1024,1536)、[1536,1866)，均逐字节匹配独立原来源，且进入后续已接受规范化响应。该 JSON 的外部内容本来仅保留 1,600 bytes 且 truncated=true，所以只证明整个保留记录送达，不是外部全文深读、理解或学习。12 次精简视图出现均与原完整结果核对了选定状态和观测 lineage。

attempt 11 的 submit_dance_candidate 首 cue.arrive_ms=0，原 schema minimum=1，正确拒绝，executed=false、candidate_revision=0。candidates=1 是被收费的拒绝提议，不是有效候选；trials=0、motions=0、task_completed=false。attempt 12 刷新 Context 后以 Capacity 退出，未记录 attempt 13；原运行没有精确 Capacity 分支观测，不能虚构具体估算值或宣称是供应商报超限。全部已返回供应商输入最高 7,716。有效显式笔记为零，容量问题尚未解决。完整 all-outcome 送达核验继续因末 Context 无后续接受响应返回 Binding；四段较早 Reference 的逐项送达事实独立成立，不放宽公开验证门槛。

限定验收见 learning-evidence-window14-acceptance.json、actual-v14-verification.json、actual-v14-failure-diagnosis.json 与 final-source-verification.json。开发失败和旧真实失败原样保留。下一步处理有效候选的接口约束表达与拒绝后的有界上下文恢复，继续保留原预算；不预填候选或绕过安全校验。外部全文、真实笔记、自主试演/正式完成、未配置 Memory 正查询费用的既有 Context 兼容、学习迁移、训练、视频、真机和完整愿景仍未完成。


### 2026-10-20：window-v15 带原状态的历史纠错与有界投影校验元数据

显式 v4 新会话使用 v15。原真实纠错带有 status，旧 v13 规则只识别不带 status 的精确形状，导致该类旧完整 schema 留在历史。新规则只在后续完整确认回合之后，将已识别的旧 schema 转原 journal 引用，逐项保留原计费、phase、candidate_revision、task_completed 等 status，明确 current_status_verified=false。原 assistant 文字、候选参数和实际结果不摘要或删除；紧随纠错的完整定义、未知/扩展字段、错误身份及非 error 结果保持原文。所有历史失败继续按原版本重放。

新请求的重复投影校验明细用确定性摘要关联：公开闭合核验从完整原消息、原版本算法重建全部明细并校验摘要与投影消息；不是丢弃来源，也不降低后续接受响应、原 Scope/clock/费用/selection/精确字节绑定要求。显式笔记元数据和必要计数保留，投影不能证明资料语义、当前访问或执行权。当前候选提示的 arrive_ms 最小/最大值来自实际 Native tool schema，明确第一点也必须符合到达时间下界、heading 使用毫弧度；不提供应用预填候选。没有新增 crate、依赖边、工具、协议字段、Worker/控制源码或预算。

原 v14 已录制请求逐项精确回放，离线重建其下一请求 34,408 bytes，按原估算规则确实 Capacity；新版本同一后续请求为 30,501 bytes、7,631 estimated tokens，低于原 8,000 上限。所有非纠错消息与 v14 相同，原思考/阅读文字、参数和最新 Context 保留。不得以此离线复现声称供应商输入或真实恢复已通过。三项新行为测试加入全量；初次仅退休 schema 仍超限的失败、旧测试依赖完整 metadata list 的失败、默认并发适配器运行的九项期限/来源过期失败均保留。按既有逐项验证方式，原期限未改，209 项适配器测试全部通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r8/` 七阶段 exit 0、2,465 tests/61 groups、零失败零忽略；882 编译输入/1,325 全输入及四份入口程序核对。13 crate 架构和九项独立核验通过，覆盖实际 Worker 48 查询、Memory 13 查询、公开 SDK/只读 CLI，以及原真实 v9–v14 冷回放。v14 四段保留 Reference 的送达和末 Context 未消费的失败结论保持，未追认为整个旧任务成功。

一项新真实 DeepSeek v15 任务约 10.4 秒后 Supervisor exit 2，非超时：7 次模型调用/70k reservation、7 接受响应、6 确认反馈。第 7 响应 finish=stop、output_tokens=285，只含 809 字符文字及不完整 DSML 尾标记，没有原生工具调用，并非 2k 输出耗尽。应用没有从文字伪造函数调用，正确报告 model text cannot complete a dance task。公开送达核验通过的范围仅为 3 Context 和 1 Memory；Evidence=0、有效显式笔记=0、候选/试验/动作=0、task_completed=false。当前请求 Native ToolChoice=Auto，虽文字要求恰好一个工具，仍允许只返回文字；下一步检查并修复学习路径的原生必选工具约束，保留旧版本和原预算。此次没有触发历史候选纠错恢复场景，不能宣称真实容量问题已解决。

最终限定验收见 learning-evidence-window15-acceptance.json、actual-v15-verification.json、actual-v15-outcome-diagnosis.json、final-source-verification.json。另已定位检索固定只保留 1,600 bytes，而当前协议内容上限为 4,096 bytes；next-research-gap.json 保留确切源码摘要，尚未修改该部分。外部全文、真实笔记、独立试演与正式完成、既有未配置 Memory 正查询费用兼容、学习迁移、训练、视频、实机和完整愿景仍未完成。


### 2026-10-20：window-v16 原生必选工具已真实核验，重复阅读耗尽原预算

新显式 v4 使用 v16：多个当前工具时设置 Native ToolChoice::Required，单工具仍精确 Named；不从文字或 DSML 尾标记构造函数。模型缺少原生 ToolCall 时，本地 InvalidResponse，原响应先保存，原预留仍收费，不提交历史消息、call 或执行。旧 v15 对同一原文字响应的接受语义保持，旧 Supervisor 仍拒绝把文字当任务完成。新根的公开冷回放拒绝将该文字伪造为接受，也拒绝把 Required 降级成 Auto；旧 v9–v15 继续按原版本处理。并行、schema、身份、期限、8k/2k、24/250k、48 查询、100ms、两次纠正与执行边界不变，无新依赖、crate、边或 Worker/控制修改。

已检查锁定 Runifold 0.10.1 的 Chat encoder 将 Required 编为 JSON required；DeepSeek 官方接口文档说明 Required 与 Named 需关闭 thinking，现有配置正是 disabled。依据：https://api-docs.deepseek.com/api/create-chat-completion/ 。此源码与文档检查不是实际 HTTP 请求体捕获；没有据此虚构传输强制或认证证据。

三项新行为测试保留原 v15 stop/285-output-token/纯文字失败响应，验证新本地拒绝、原 10k reservation 不退款、原单工具 Named、旧多工具 Auto、新多工具 Required、完整失败记录零接受/零反馈冷重开，以及伪造接受和 Auto 降级拒绝。初次测试误用不存在的 Uncertain 名称而编译失败，改为原 UncertainResponse；失败日志保留，生产门槛未放宽。逐项运行 212 项适配器测试与严格检查通过。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r9/` 七阶段全部 exit 0、2,468 tests/61 groups、零失败零忽略；883 编译输入/1,326 全输入、13 crate 架构和四份入口程序核对。十项独立核验通过，含实际 Worker 48 查询、Memory 13 查询、公开受控 SDK/只读 CLI、旧公开 API 与真实 v9–v15 冷回放。原 v15 7 调用/6 反馈/纯文字退出保持失败；其 3 Context/1 Memory 的有限送达不被新规则撤销或追认为任务完成。

一项新真实 DeepSeek v16 任务约 40.9 秒后 Supervisor exit 2，非超时。24 请求/24 接受响应/24 确认反馈，原 reservation=240k；独立逐次检查每个响应恰好一个原生工具，全部属于当时集合，单工具 Named 均匹配。这是单项运行的事实，不是供应商普遍可靠性。

任务没有提交候选、试演或动作：18 次 read_evidence 始终选同一 Context 的同一 Reference/source SHA，按 [0,512)、[512,1024)、[1024,1536)、[1536,1878) 完整循环四次后，又读取前 1,024 bytes；原准备读取共 8,536 bytes，唯一保留记录仍只有 1,878 bytes。17 次读取有后续已接受响应，至少一次全保留记录的字节送达经独立原来源核验。但该记录内外部内容原本 truncated=true，不能算外部全文或学习；本次 Evidence 响应均无文字笔记，有效显式笔记为零。没有可观察的模型文字解释循环原因，不能将推测当作已确认根因。原 24 次模型上限正确终止，未重置预算或继续第 25 次调用。最高原供应商输入低于原 8k，没有重现候选纠错后的容量场景，不宣称总体容量问题已解决。

末次重复切片没有下一已接受响应，完整 all-outcome SDK/只读 CLI 因 Binding 拒绝，门槛未放宽；较早已完整送达保留记录的事实独立成立。最终候选/试验/动作=0、task_completed=false。限定验收见 learning-evidence-window16-acceptance.json、actual-v16-verification.json、native-tool-selection-verification.json、actual-v16-reading-loop-diagnosis.json 和 final-source-verification.json。下一步补足完整外部文档及可核对的阅读进度表达，避免把仍未取得的外部全文与已覆盖保留字节混为一谈；不伪造理解、笔记或候选。完整愿景、学习迁移、训练、视频和实机仍未完成。


### 2026-10-20：window-v17 完整有限文档与原字节进度，真实任务仍未完成

ReadOnlyResearch 新增 search_complete，只在原两候选仓库、65,536-byte HTTP 与 4,096-byte 内容上限内接纳完整读完的 UTF-8 文档。超过内容上限的候选跳过；无合适完整文档时明确失败，不把前缀改标完整。旧 search 仍按原 1,600-byte UTF-8 边界保留 excerpt。仅显式 Evidence Supervisor 选择完整模式，原 URL/DNS/TLS/重定向、搜索费用、任务期限及控制隔离不变。协议仅修改字段文档说明，没有 wire/容量变更、新依赖、crate 或依赖边。

新 v4 默认 window-v17：从原已保存 Prepared Reference 结果与原 Context 校验选择、完整来源摘要、scope/clock、查询 cause/费用窗口、原 source/manifest record、精确 UTF-8 区间。合并覆盖区间和重复量，保留缺口及原 truncated 标记；不是生成模型理解或授权。当前实际切片保持原文，旧 ledger 由可重算进度替代；未知/篡改的结果保留全部原消息并放弃派生结论。读取完整保留记录后才提供对应精确 retained_reference_text、原 URL 与 reference_id，避免旧片段退休又没有模型笔记时，只剩最后一段资料。未返回的正文不提前注入，已覆盖不等于理解、当前访问或实际完整消费。旧 v9–v16 按原表示回放。原 8k/2k、24/250k、48 查询、100ms、两次纠正及完整可信执行链不变。

三项新检索行为测试和七项新进度行为测试覆盖原 v16 实际请求全值兼容、缺口/重叠、唯一字节、后继拒绝与历史覆盖分离、原文只在完整覆盖后出现、未知/字节/摘要/scope/查询 cause/clock/期限/游标变更的 opaque 保留，以及原实际所有读取输入前缀仍符合原候选估算。原 v16 样本保持完整正文后请求 29,218 bytes、估算 7,307/8,000；这是离线样本，不证明所有新文档的供应商输入都合格。最终逐项 222 项适配器测试通过。开发中的 Optional SHA JSON 类型错误、局部编辑脚本匹配失败、严格 Clippy 的相近命名和测试分号问题均保留原日志，未放宽检查。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r10/`：七阶段 exit 0，2,478 tests/61 groups、零失败零忽略；886 编译输入/1,329 全输入、13 crate 架构、四入口程序核对。十一项独立核验通过，含实际 Worker、Memory、受控公开 SDK/只读 CLI 和真实 v9–v16 冷回放。原 v16 的 24 调用重复阅读和末切片未消费失败保持，不被新格式追认成功。

一项新真实 DeepSeek v17 任务约 41.9 秒后 Supervisor exit 2，非超时：23 请求/23 接受响应/23 确认反馈、原 reservation=230k，零候选/试验/动作。返回原生工具不等于都匹配当前 offer：逐项原选择记录保留在 actual-v17-capacity-reading-diagnosis.json；当前未提供的搜索提议仍由原拒绝路径处理，未执行或增权。

本次完整获取了 https://api.github.com/repos/dennisss/tansa/readme 的 3,701-byte 原正文，truncated=false，参考 JSON 共 4,039 bytes；内容摘要、原 Worker 文件与模型原搜索结果精确匹配。完整参考对象确实出现在第 6 个零基请求（attempt 06），其后模型响应接受，证明这一有限规范化送达；没有独立 HTTP 请求体捕获、理解或物理执行声明。

后续 16 次证据读取仍发生重叠及重读。唯一准备字节覆盖完整 4,039-byte 记录，但只有 3,836 个唯一字节有下个已接受模型响应；最后补齐尾段的结果已确认反馈，其下一请求尚未发布即 Capacity。最高已返回供应商 input=7,940，原日志没有未发布请求的精确估算，不虚构为供应商报超限。完成覆盖后应显示的原文因这次本地 gate 未进入已发布进度视图。原 model-call 余量没有重启或扩额，整体 SDK/只读 CLI 继续 Binding 拒绝，不能追认完整 Evidence 消费或学习成功。

实际每个进度视图已由独立脚本从原 Worker 选择、区间、正文重算核对；这些事实不解释模型为何回退或重读，没有模型文字就不宣称根因已知。限定验收见 learning-evidence-window17-acceptance.json、complete-reference-source-verification.json、actual-v17-verification.json、actual-v17-capacity-reading-diagnosis.json、final-source-verification.json。下一步减少重复读取元数据并给出明确未覆盖起点，必须继续保留完整参考原文、原始 journal、全部限制和安全边界；不改成只看进度计数或应用虚构摘要。学习迁移、训练、视频、实机及完整愿景仍未完成。


### 2026-10-20：window-v18 精确读取视图通过，真实候选因供应商输入容量被拒绝

新 Evidence 会话采用 window-v18：只对已经由原 Context、原选择与精确字节区间校验的 Prepared Reference 结果提供紧凑读取视图。保留原切片正文、selection、status、任务/会话/主体/时钟、查询 cause/次序/时间、原来源版本/记录时间/修订和摘要；完整响应与元数据仍保存在原 journal。进度增加 next_uncovered_offset，完整覆盖时为 null；未知字段或不一致结果保留全部原消息。完整覆盖后的原参考正文继续保留，不生成理解或授权。旧 v9–v17 精确回放行为不变，新视图修正实际投影消息摘要。公开送达核验仍先校验完整原始结果，再对照下一已接受请求的对应视图；缺少原来源或篡改正文继续拒绝。原预算、可信执行路径、crate、依赖边和协议容量均不变。

五项新增测试包括保留原 v17 实际请求与失败历史、精确原文/来源/时间、重复读取后的未覆盖位置、未知状态/manifest/变更字节保留，以及实际 Worker 配合受控模型的下一请求和公开 SDK 送达核验。原 v17 未发布下一请求的离线重建为 32,302 bytes；新视图为 31,284 bytes、估算 7,821/8,000，完整 3,701-byte 正文保持。这是离线样本，不是供应商真实 token 上限保证。最终 227 项适配器测试通过。开发编译/严格检查失败日志和锁定依赖缓存补取日志均保留，无新增依赖或检查放宽。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r11/` 七阶段全部通过，2,483 tests/61 groups、零失败零忽略；889 编译输入/1,332 全输入、13 crate 架构及四入口程序核对。十三项独立复核通过，含新紧凑读取的公开 SDK/只读 CLI、实际 Worker 与 Memory、旧公开 API 和真实 v9–v17 冷回放。受控模型记录明确不算实际供应商或物理学习。

一次新真实 DeepSeek 任务约 38.14 秒后 Supervisor exit 2，非超时：17 请求/17 响应、16 接受/16 确认反馈，原 reservation=170k。首次检索明确 Content 失败，第二次取得完整 3,701-byte README、4,039-byte 参考记录、truncated=false；原搜索结果、Worker 原文件及 request 07 的完整参考对象精确一致，其后响应接受。这一有限送达不等于理解或独立 HTTP 捕获。

本次 8 次 Evidence 读取从 0 连续到 4,039，重复字节为零。完整阅读进度与精确参考正文确实进入 request 16，最后返回的原生工具是引用匹配原来源的 6 段舞步候选；但供应商报告该请求 input=8,532，高于原 8,000，响应在本地 Capacity 检查被拒绝。此处是供应商响应后拒绝，不是 v17 的请求发布前 Capacity。原始候选没有被接受、校验可行性或交给 Worker；候选入库/试验/动作均为零。只有 3,584 个唯一 Evidence 字节有后继已接受响应，完整 all-outcome SDK/只读 CLI 继续 Binding 拒绝，未将原始候选或已发布请求冒充完成。

限定验收见 learning-evidence-window18-acceptance.json、reference-view-verification.json、actual-v18-verification.json、complete-reference-source-verification.json、actual-v18-capacity-reading-diagnosis.json 和 final-source-verification.json。下一步需要在保留完整资料、原始证据与原 8k 上限的前提下继续压缩重复上下文，验证真实供应商容量，再进入独立试演与反馈修订。该次顺序读取与原始候选是有限进展，不能宣称自主学习闭环、学习迁移、训练、视频、实机或完整愿景完成。


### 2026-10-20：window-v19 合并已被替代的 Context 引用；两种真实目标均未完成

新会话将已经被后续 Context 替代、并有后续已接受消息的历史 read_context 原生消息对合并成有界引用表。表中保留原 call_id/raw_arguments、原 turn、替代 turn 和原 wire SHA；投影证明保留原消息对与被合并表示的摘要。最新 Context、完整参考正文、最新实际读取切片、用户目标和不可变任务声明不变。未知元数据/结构/多种内容不作为可合并引用；未知 Evidence 仍保留全部原消息。新版本不授予访问、来源认证或执行权。应用运行说明精简为 1,400 UTF-8 bytes，原预算与全部执行约束保持，旧 v9–v18 按原表示冷重开。

五项新增行为测试覆盖原 v18 全历史摘要和实际请求全值重现、最新完整正文/切片逐消息不变、引用标识与原消息摘要、未知内容保留、实际 Worker/受控模型的 Context 送达与缺失来源拒绝，以及原任务/用户文本不变。原失败样本仅合并引用后为 25,480 bytes（原 26,704），不是供应商 token 保证。固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r12/` 七阶段通过，2,488 tests/61 groups、零失败零忽略；892 编译输入/1,335 全输入、13 crate 架构与四入口程序核对。十五项独立复核通过，包含新增 Context 引用表的公开 SDK/只读 CLI、实际 Worker/Memory 和真实 v9–v18 冷回放。开发中的 fixture 构造、缺失测试文件、枚举拼写及严格函数长度检查失败均保留；函数抽取后原门槛不变，无新增依赖、crate、依赖边或协议容量。

详细目标的一次真实 v19 任务约 33.17 秒、Supervisor exit 2，非超时：17 请求/响应、16 接受/反馈、170k reservation。仍完整取得 3,701-byte 原 README（参考 JSON 4,039 bytes、truncated=false），8 次连续读取、零重复。完整正文进入 request 16，但供应商 input=8,007，仍高于原 8,000，最后原生候选因 Capacity 拒绝。原始候选有 7 cues，还超过当时 schema 的 maxItems=6；该事实是离线字段对比，生产流程先因容量拒绝，没有执行候选参数校验、入库或试验。唯一有后继接受的 Evidence 字节为 3,584，完整 all-outcome SDK/CLI 继续 Binding 拒绝。本轮比原 v18 的 8,532 减少 525 tokens，但容量问题尚未解决。

另用同一固定源码和同一每任务限制运行一项独立的简短目标，将重复的应用自拟说明从 735 缩为 314 UTF-8 bytes；仍要求公开参考、完整 Reference、每读至多 512 bytes、当前身体/schema 限制、试演、真实反馈修订及仅正式执行通过版本。该任务有独立任务/会话/目录，未续跑上一失败任务，原始两份日志不覆盖。它约 49.47 秒、24 接受/24 反馈、240k reservation 后用尽原模型次数，没有搜索、外部 Reference、候选或动作。18 次 Evidence 查询读取 TaskOrigin/MemoryReply，发生重复读取；最高供应商 input=7,075，但未取得完整外部 Reference，不能据此宣称容量已恢复或任务变简单后成功。末次读取无下个接受响应，整体送达仍 Binding 拒绝。模型没有解释选择来源的原因，不能将推测当成已知根因。

两项独立任务合计 41 次供应商响应、410k 原 reservation，40 接受/40 反馈；两者候选入库/试验/动作均为零，未建立自主学习闭环。下一步同时处理剩余重复元数据和来源种类/任务阶段的明确表达；简短目标的失败说明产品仍依赖过于详细的应用提示，不能只追求长提示下的单次成功。原预算、安全边界和完整原文继续保留。证据见 learning-evidence-window19-acceptance.json、actual-v19-capacity-reading-diagnosis.json、context-ledger-verification.json、concise-goal-live/concise-goal-outcome-diagnosis.json 与 final-source-verification.json。完整愿景、迁移、训练、视频、更多身体与实机均未完成。


### 2026-10-20：window-v20 当前来源状态与紧凑提示通过，简短目标规划仍未完成

新会话采用 window-v20，只修改非控制模型输入的表示：应用说明由 1,400 缩至 718 UTF-8 bytes；当前 offer 和阅读进度的重复说明精简，完整参考正文、最新切片、原始目标/声明、查询字段与全部 journal 保留。source_stage 取自最新已选历史 Context，明确 Reference 是否列出及其来源索引、Context ID 和原阶段；TaskOrigin/MemoryReply 不算外部 Reference。未识别或更新后拒绝的 Context 返回未知，不能回用更早健康状态。全部 source_stage 明示历史、非消费证明、无当前访问或执行权。候选 cue 数量及到达时间提示取自本次工具 schema，不提供候选或改动工具权限。旧 v9–v19 原表示继续冷重开，控制、预算、crate、依赖边与协议容量不变。

五项新增行为测试从两份真实 v19 原历史摘要和完整请求精确重现，检查新提示的来源种类、动态 schema 上限、未知/更新拒绝状态保留，以及正文和当前切片逐值不变。实际 Worker 的受控 Reference 读取、Context 引用表、公开 SDK 与原目标/用户字节测试继续通过。开发中第一次实际 Worker 测试发现默认 profile 仍是 v19，修正仅新会话默认值后复跑通过，失败日志保留。固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r13/` 七阶段全部通过：2,493 tests/61 groups、零失败零忽略，895 编译输入/1,338 全输入，13 crate 架构及四入口程序核对。十七项独立检查通过，包括两份真实 v19 失败的冷复核；旧失败未被追认成功。

仅运行一项新真实 DeepSeek 任务，使用与 v19 简短任务完全相同的目标和原每任务限制。约 52.56 秒后 Supervisor exit 2，非超时：24 原生响应/24 接受/24 反馈，240k 原 reservation，原模型次数用尽。6 次 Context、4 次 Memory、12 次 Evidence、1 次身体查询和1次公开搜索；搜索返回 Content 失败，没有 Reference 文件，也无候选/试演/动作。四次 Memory 实际 query 分别为 Reference、dance、planar、dance waypoints mm heading hold stop home，没有使用目标要求的 stopped-motion-v1；不推测模型原因或未核对的查询命中数。

12 次 Evidence 中10次 Prepared（TaskOrigin 7、MemoryReply 3），另2次因为 Context 已更新而仍用旧选择被 Binding 拒绝。TaskOrigin 唯一覆盖 1,753 bytes，MemoryReply 唯一覆盖 1,536/2,065 bytes；都不能充当完整外部参考。24 个当前 source_stage 与原 Context 独立核对一致：初次未知，后续23次均未列出 Reference。模型仍选择了无助于取得外部参考的查询；这是观察到的行为，不能把一次出现搜索归因于提示改动或宣称规划已修好。最高供应商 input=7,548，但没有完整 Reference，因此完整参考后的容量恢复、实际候选数量守规和学习闭环均未验证。

有限协调器在原实际核验步骤 exit 1：旧的附加 Rust probe 错误地按请求的 Context ID 选择来源，碰到合法的 stale-Context Binding 拒绝时与 journal 不同。生产 Binding bridge 和公开 SDK 本来都使用“按查询次序最新的 Prepared Context”，无需生产改动。保留原 probe、原失败日志和原固定检查源；另建拒绝感知 probe 按原费用次序选择 Context，增加原生调用参数与 wire.selection 精确比较，使用公开 formatter 验证完整原结果。新核验成功，并对真实 v18 及两份 v19 失败重算，计数/结局/原字节均不变，无新 API 请求。完整 SDK/只读 CLI 仍因末次 Evidence 没有下个接受响应而 Binding 拒绝，不为任务授予成功。不得把主协调器原 exit 1 改写成全部协调步骤绿色。

额外准备并编译了只读的公开 Episode/实际观察核验程序；本任务没有成功或失败执行子记录，故没有执行结果可验收，不算物理证据。限定记录见 learning-evidence-window20-acceptance.json、actual-v20-verification.json、actual-v20-source-selection-diagnosis.json、refusal-probe-repair-verification.json、actual-simulation-child-verification.json 与 final-source-verification.json。下一步应检查任务前置条件、当前来源与工具说明怎样共同形成规划输入，并继续验证完整资料下的真实 token 余量；不通过增加预算、隐藏合法失败、强制预写候选或把提示正确当作任务成功来验收。完整愿景、反馈学习/迁移、训练、视频、更多身体与实机仍未完成。


### 2026-10-20：window-v21 当前工具用途绑定通过，普通目标仍在纠错前容量失败

新 v21 将已验证的历史来源状态直接用于当前工具说明。search_references 明确取得公开 Reference 的用途，并只在精确识别原失败结果时提示更换短关键词；read_evidence 区分已有 TaskOrigin/MemoryReply 与外部 Reference，标明最新记录 Context ID、Reference 索引，完整已读时提示使用精确 retained text；read_memory 明确完整字面查询和非公开参考获取的区别；read_context 提醒反馈后刷新选择身份。没有改动名称、参数 schema、可选范围、生成上限、原始消息、参考正文、模型权限或执行链，也没有代选查询、候选或动作。新版本冷验证从原始历史重算说明，并拒绝篡改说明、未知 ToolSpec 元数据及新增 output_schema；旧 v9–v20 保留原表示和验证行为。

六项新增测试验证原 v20 历史摘要/完整请求精确重现、消息逐值不变且仅说明变化、已读范围与来源身份、当前 Context、已知失败/未知字段区分，以及说明替换拒绝。两项实际 Worker/受控模型公开送达测试通过。初次严格检查发现测试专用导入、相似命名、字符串分配和原验证函数106行问题，修正并抽取私有版本分发后通过，原失败日志保留，无 lint 放宽。固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r14/` 七阶段 exit 0：2,499 tests/61 groups、零失败零忽略；898 编译输入/1,341 全输入、13 crate 架构及四入口程序核对。十八项独立检查通过，包括 v20 真实拒绝历史；使用上一阶段单独修正的拒绝感知 probe，生产 SDK 未因 probe 改动。完整有限协调器四阶段均 exit 0；这不是实际 Supervisor 成功。

仅一次新的真实任务，目标、原8k/2k、24/250k、48查询/100ms和两次纠正均未变。约24.26秒后 Supervisor exit2、非超时：11请求/响应、11接受/反馈、110k reservation。Memory实际查询为 stopped-motion-v1 planar dance reference，没有精确使用目标的 stopped-motion-v1 标签。两次公开搜索的查询分别为 stopped-motion-v1 planar dance reference、stopped-motion-v1 dance reference body poses choreography，均返回 Content 失败；未保存任何 Reference。随后两次 Prepared 查询读取 TaskOrigin 的[0,512)、[512,1024)，只覆盖1,753-byte记录的1,024 bytes；不能算公开参考阅读。

第10个零基响应又提议 read_evidence offset1024，但把工作笔记字符串放入未经声明的 notes 参数，当前 schema 的 additionalProperties=false，故按原规则拒绝，executed=false，没有第三次 Worker Evidence 查询。该响应在会话层被接受为非执行的 RejectedProposal，不等于参数合规或动作通过。其纠错反馈已保留；下一请求在发布/新reservation前即 Capacity，未出现 attempt11-request。供应商已返回的最高input仅6,310，日志没有未发布请求的精确估算或具体容量子检查，不把它虚构为供应商超限、24次数耗尽或schema纠正次数耗尽。完整Reference后容量恢复与实际候选上限守规仍未评估。

这次4 Context/1 Memory/2 Evidence 的限定规范化送达，经公开 SDK与只读CLI均核验通过；末次实际 Evidence 有下一已接受原生响应，虽然该响应的提议被拒绝。该查询送达不等于最终纠错被模型消费：末次schema纠正没有下一接受响应，更不等于完整来源、理解、学习或物理结果。全部11个当前工具用途均从原来源独立核对，仍未令模型取得 Reference；不据此归因或宣称提示修复成功。候选、试演、动作均0，task_completed=false。

另依据 [DeepSeek Chat 文档](https://api-docs.deepseek.com/api/create-chat-completion/) 与 [思考模式文档](https://api-docs.deepseek.com/guides/thinking_mode/) 核对兼容性：当前 Required/Named 不能直接与 thinking 模式组合，工具历史还有额外回传约束。这只是后续设计调查，本轮未改模型、供应商配置、传输、预算或依赖，不证明切换模式能完成任务。下一步需要有界决策上下文与明确的笔记/原生参数边界，保留所有原始证据、严格schema和任务权限；不能通过接受未声明参数或恢复失败预算来绕过。

限定记录见 learning-evidence-window21-acceptance.json、actual-v21-verification.json、actual-v21-planning-capacity-diagnosis.json、provider-planning-contract-review.json、actual-simulation-child-verification.json 与 final-source-verification.json。没有执行子记录可供实际观察验收。完整愿景、参考驱动反馈创作/迁移、视频、训练、更多身体和实机仍未完成。


### 2026-10-20：window-v22 有界决策数据通过验收，真实参考获取仍失败

v22 为新的 LearningEvidence 根使用独立输入版本：保留原始 system/task，两者之后发送一个有界的 User 数据帧和当前工具 offer，不再重放原生 assistant/tool 对话。数据按身体、最新 Context、原始规范化 Memory 查询结果、搜索、已接受候选、试演、正式结果及最后反馈选择最新槽位，去重后最多八项；未选择的历史不代表空值、健康或当前权限。最新拒绝结果和原始提议参数保留。原完整消息、时间、版本、时钟、来源、原始 Worker 回复与因果身份继续保存在完整日志，槽位和覆盖率从这些来源重算。完整 Reference 正文仍仅在精确范围覆盖完成后进入已审查的进度视图，没有把未知值填成成功。

条目保存可还原的消息头、精确规范 JSON 或原始 UTF-8 及消息摘要；未知格式、非规范空白与数值拼写保留原样。查询交付核验只接受 last 槽位，先验证所选消息摘要，再按既有可逆字典展开并逐值比较原始 Message；旧槽位不能冒充最新送达。新清单移除不再适用的旧历史摘要/笔记/上下文表声明，改为完整原日志与来源对计数/摘要绑定。当前 offer 去除旧 reading_notes_guidance，明确只可使用 schema 已声明参数。没有改变 schema、工具集合、Required/Named、生成参数、provider reasoning 选项、8k/2k 输入输出边界、24 次模型调用/250k 预留限额或设备执行权。旧 v9–v21 按各自版本继续回放。

八项新增行为测试覆盖真实 v21 原请求精确回放、最新拒绝输入 6,607 估算 tokens、完整原规范化 Memory、未知/非规范/数值原文、条目摘要篡改、来源派生覆盖率、槽位/说明替换拒绝及真实非 Reference 片段送达。既有实际 Worker/受控模型的七项交付测试也通过。首次完整 r15 检查保留为失败：2,504 passed / 2 failed / 61 groups；一处是旧摘要断言未适配，一处是非 Reference 字典未接入数据帧核验。修复后重跑，没有放宽 lint、来源比较或边界。测试开发中“真实片段必然压缩”的错误断言亦保留失败日志，改为检验精确来源和篡改拒绝。共享依赖缓存锁等待期间仅停止本次等待中的检查，使用已有 registry 的独立临时克隆离线重建；未复制凭据/配置、未变更依赖版本、未停止其他项目进程。

固定 r16 源码七阶段 exit 0，**2,507 tests / 61 groups / 零失败零忽略**；902 编译输入、1,345 全输入、13 crate 架构、四入口程序核对。十九项独立检查通过，包括旧 v21 的 11 次响应、未声明 notes 拒绝及未发布 Capacity 失败的冷回放。有限协调器四阶段均 exit 0，不能解释为真实 Supervisor 或学习任务成功。

真实普通目标仅新建一个任务：18.701976 秒，11 次请求/响应、11 次模型提议接受、10 次确认反馈、110,000 token 预留；Supervisor exit 2，无超时。Memory 查询为 `stopped-motion-v1 history reference planar dance`，仍未使用精确历史短语。第 4、6、8 轮公开搜索均返回 `public text research failed: Content`；模型把历史标签带进公开参考搜索，尚未取得 Reference。第 10 轮仍被提供 search_references 并提议第四次搜索；Worker 没有再次预留研究，Supervisor 以 `original research allowance exhausted` 结束，原提议保留待反馈状态，没有补造 ToolResult 或公共检索成功。

SDK 与只读 CLI 独立核验五个 Context、一项 Memory 的规范化交付；Evidence reads 为零。全部原生提议未携带未声明 notes 字段；最高报告输入 4,654 tokens。这只能说明本次输入未遇 Capacity，不能证明完整外部 Reference 的容量恢复或规划问题已经解决。外部 Reference、候选、试演、动作均为零，没有执行子记录可供验收。完整愿景、参考驱动反馈修订/迁移、视频、训练、更多身体及实机仍未完成。下一步应把原研究预留/剩余额度与当前工具提供、拒绝反馈衔接，同时继续处理模型对历史查询和公开参考检索的区分；不得提高或重置旧额度来掩盖失败。

限定证据：`learning-evidence-window22-acceptance.json`、`actual-v22-verification.json`、`actual-v22-diagnosis.json`、`actual-simulation-child-verification.json`、`development-verification.json`、`final-source-verification.json`，均位于 r16；r15 全量失败及各开发失败日志保留。Provider reasoning 仍未启用，旧版本事实不因新输入而改写。


### 2026-10-20：原研究额度与当前工具、拒绝反馈衔接通过，检索仍未完成

本次没有变更 window-v22 投影算法。仅在已批准的 Supervisor 非控制组合模块内增加私有研究实现/测试文件，并修改既有 Context/drive 代码。原始 limits 从 independently selected bootstrap 声明读取，已准备 Context 通过现有公开 SDK 完整验证后，重新打开 typed LearningContextArchive，使用 usage().searches 计算剩余额度；不按 JSON 数组位置推测控制规则，不使用旧/未准备 Context 填健康默认值。额度为零时只替换原本的 search_references 提供项为 cancel_task，不影响已有候选/试演阶段；实际工作仍由原 Worker budget.reserve 再次核准。无额度增加、退款、重置或新 authority。

研究预留改由现有有界原行通道读取；Evidence 模式在任何公开检索之前独占保存 research-NN.wire.json 与原 pin。grant/refusal 必须匹配原 model_calls、phase 和未完成状态；歧义、未知/矛盾结构不开始检索。明确拒绝保留完整原 UTF-8、摘要和 status，标注未开始公开检索、仅绑定调用者选择的进程、不认证生产者，不再直接丢弃最后提议的反馈。旧非 Evidence 模式仍保留原额度耗尽错误。正常检索成功与三字段 search_failed 格式不变。旧根、旧失败不补造反馈或改写计数。

另修复 Evidence instruction 早返回跳过原检索指引的问题：历史查询使用用户指定的字面短语，公开参考使用简短动作主题词，失败后简化；不硬编码参考、检索词、候选或动作，不改写原 bootstrap/user 字节。应用指引上界从800至1,100字节，完整请求仍受相同8k估算/报告输入与2k输出限制。原模型24次/250k、原搜索3次、原设备路径和安全链、provider选项、Required/Named、schema与依赖图均不变。

四项新增测试及既有学习组合共15项针对性测试通过。实际 Worker 受控测试读取原用量0/1/2/3，验证耗尽后不再提供搜索、强行过期提议仍获原拒绝、未启动检索、原行独占冷保存以及 source/flag/档案篡改拒绝。开发中修正了多余 raw-string 分隔符、160行测试函数；按测试生命周期拆成小函数，无 lint 放宽。原 JSON usage 是位置编码，已改用 typed archive 访问，未保留未经验证的索引控制规则。没有新增 crate、vendor、依赖边或公开 API。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r17/` 七阶段全部 exit0：**2,511 tests / 61 groups / 零失败零忽略**；904 编译输入/1,347 全输入、13 crate 架构及四入口程序核对。相对 r16 仅修改 learning_context.rs、learning_sim.rs，新增 learning_research.rs/learning_research_tests.rs。21项独立检查通过，新增 r16/v22 原失败冷回放与受控实际研究原行的 SDK/pin 核验。完整有限协调器五阶段全部exit0；额外真实研究核验确认每次原预留、模型调用、结果关联及用尽额度后不再提供搜索。完整记录不构成生产者认证。

一轮同一普通目标的真实任务：17.002713秒，11次请求/响应、11次提议接受、11次确认反馈、110,000 token预留，Supervisor exit2，无超时。公开查询依次为 `planar dance movement reference two targets pose`、`planar dance poses nonhome targets stop motion`、`planar dance choreography move stop motion body`，没有再混入历史记忆标签；三次均返回 `public text research failed: Content`，记录本身没有区分无仓库匹配、无合适完整 README 或其他 Content 原因，不能猜定是哪一种。Memory查询为 `stopped-motion-v1 history`，仍非精确历史标签。

第9轮 Context 携带原搜索用量3，第10轮只提供 cancel_task，模型取消并确认原 stopped/task_completed=false 反馈；没有第四个搜索提议/预留，亦没有未确认的最后搜索反馈。相较r16的 pending search，额度衔接与退出记录已验证；这不是完成原学习目标。SDK/只读CLI核验五个Context和一个Memory送达，Evidence read为零。最高报告输入4,732 tokens，无输入 Capacity。外部Reference、候选、试演、动作均零，无执行子记录。真实参考驱动闭环、完整Reference容量、反馈修订/学习/迁移、视频、训练、更多身体及实机仍未验收。

下一步需要提供有界而可区分的检索失败事实，让模型根据无结果/无可保留文档等情况调整查询；不能靠提高原额度、偷偷换参考、填候选或仅以取消/测试成功宣布学习完成。限定证据：research-allowance-acceptance.json、actual-research-verification.json、research-allowance-verification.json、actual-v22-verification.json、actual-v22-diagnosis.json、development-verification.json、final-source-verification.json，均在r17；此前r15失败、r16研究额度失败与开发日志继续保留。


### 2026-10-20：有界检索失败诊断通过，实际失败已区分为无候选与完整文档过大

在既有 model-adapter research 模块内新增普通实现/测试文件与具名公开 API：search_complete_observed、ResearchFailure/ResearchFailureKind/ResearchDiagnostics/ResearchStage。新接口仍使用同一个有界、无认证、HTTPS/公共IP固定目的地、无代理/重定向/重试的 client；单次原研究仅搜索一个仓库页，最多检查两个合法公开候选 README，响应最多65,536字节，完整参考最多4,096字节。没有改写模型查询、追加页或候选、回退到截断片段、提高原搜索/模型/任务额度或取得设备句柄。现有 search、search_complete 与 ResearchError 保持原实现/枚举行为；新 API 只在 Evidence 组合使用。

具名失败区分无效查询、传输失败、HTTP状态、响应过大、异常仓库页、当前页没有合法公开候选、原有限候选中没有完整可保留 README。版本1诊断保存阶段、原数值上限、客户端时间、HTTP状态/声明长度、完全读完时的实际字节与UTF-8摘要、API报告的total_count/incomplete_results，以及最多两项合法候选次序下的README失败类型。未观测字段保留null，不填零；读完非UTF8可有长度但没有UTF8摘要。失败对象不保存正文、查询、远程错误消息或凭据。新接口可在第一个候选传输/HTTP/保留失败时检查原有第二个候选，仍无额外研究预留。HTTP非成功状态优先于同一响应声明过大的分类，两项原始观察均保留。

Supervisor 记录 search_failed/actual_retrieval=false、可读reason及research_diagnostics，均通过既有完整日志和window-v22最新数据槽位送入下轮。这里 actual_retrieval=false 表示没有返回可用 FetchedLearningReference，不表示网络没有读到字节；诊断可明确报告已读完但不能保留的README。新诊断属于客户端报告，不认证生产者、不证明相关性或物理成功；原始HTTP响应未另行独立保存，不能把模型日志里的摘要当成远程事实认证。旧三字段失败、旧窗口及原失败记录不被新分类追溯改写。模型输入窗口算法、schema、Required/Named、provider选项与执行权均不变。

八项新增行为测试覆盖无请求的无效查询、原查询逐字保留、空/异常/私有或路径异常候选页、原两候选边界、完整第二文档与原URL/摘要、过大/空/无效UTF8/HTTP/传输分类、未知非零值、原文不泄漏及原保留限制。与既有测试共13项针对性测试通过；16个受控失败序列仅作为脚本化传输观察保存，不宣称真实网络或模型。开发期修正三项let-else/if-let静态检查问题，无lint放宽；没有新增依赖、crate、图边或后端。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r18/` 七阶段exit0：**2,519 tests / 61 groups / 零失败零忽略**；907编译输入、1,350全输入、13crate及四入口程序核对。相对r17修改research.rs、lib.rs和Supervisor learning_research.rs，新增research_observation.rs、research_observed.rs、research_observed_tests.rs。23项独立核验通过，新增旧r17/v22取消失败冷回放与16个诊断案例的独立检查。有限协调器六阶段exit0；这不等于实际任务成功。

一轮同一普通目标真实运行19.01087秒：11次请求/响应、11次提议接受、11次确认反馈、110,000 token预留，Supervisor exit2，无超时。第4轮查询 `planar dance reference body motion`、第6轮 `planar dance`，客户端均报告HTTP200、55字节已完整读完、当前页items=0/eligible=0、API报告total_count=0且incomplete_results=false；这仅描述这些返回页，不证明没有可用参考。第8轮查询 `expressive dance movement`，客户端报告total_count=4、返回/合法候选均2；两份README均HTTP200且完整读完，分别4,787与7,151字节，因超过原完整参考4,096字节上限而跳过，无截断参考。对应三份诊断与原模型提议逐值匹配，并全部进入下一次已接受规范化输入；原HTTP字节未独立保留，远程事实认证仍为false。只能观察到查询缩短，不能据此声称模型已理解、学会或完成任务。

最后仅提供cancel_task，模型取消且原stopped/task_completed=false反馈确认；没有第四次搜索。SDK/只读CLI核验Context5/Memory1送达，Evidence reads=0；Memory查询仍是 `stopped-motion-v1 history`，未使用精确标签。最高报告输入4,863 tokens，无输入Capacity。可用Reference、动作候选、试演、动作均零，执行子记录未评估。完整愿景、参考驱动创作/修订、经验复用/学习/迁移、视频、训练、更多身体及实机仍未完成。

下一步需让模型准确掌握该工具是有限仓库/README检索，而非泛网页检索，并根据这些已观察失败在原额度内选择可完整保留的参考；不能通过偷换参考、生成候选、回退截断正文或增加旧额度来制造成功。更大资料的支持应保持明确版本、资源边界和可核验完整性，不能把提高大小阈值本身当作学习证据。限定记录：research-diagnostics-acceptance.json、research-diagnostics-verification.json、actual-diagnostics-verification.json、actual-v22-diagnosis.json、actual-research-verification.json、final-source-verification.json，均位于r18。


### 2026-10-20：检索能力契约已送达，实际完整参考已读取，原始候选因输入8048而拒绝

新增既有research模块内的普通实现文件research_capabilities.rs，公开ResearchCapabilities/ResearchSourceScope和无I/O的ReadOnlyResearch::capabilities。版本1仅声明已配置GitHub公开仓库搜索/README范围、固定主机/端点、默认name/description/topics字段、README正文限定符in:readme，以及查询256字节、单页/两候选、65,536响应和4,096完整文档等原边界；arbitrary_url_fetching/connectivity_verified/execution_authority均false。其不是Domain Capability授权、当前连接验证或结果承诺。查询/候选常量与原两个请求路径、解析器及诊断复用，原线值未变。依据[GitHub官方说明](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories)核对默认字段与限定符，未改变实际查询、挑选仓库或预填动作。

Evidence初始上下文嵌入同一JSON契约，原bootstrap/user字节完整保留；明确仓库/README而非泛网页检索，以及参考动作思路不必具备当前身体的运动学，获取后再按能力改编。应用guide上界改为2,000字节，完整请求仍由相同8k估算/报告输入和2k输出约束；没有提高模型、研究、资料、任务额度或权限。现有工具schema、Required/Named、provider选项和window-v22投影算法未变。静态配置标记未验证连接，不从元数据生成可用或健康默认值；旧记录继续使用各自原始输入。

三项新增行为测试覆盖公开契约及原边界/线值一致性、消费者guide契约/原始字节保留、in:readme原样传递而非后端改写。既有研究15项、学习组合16项针对性测试和严格检查通过；受控诊断从16增至17例（新增限定符案例），不冒充真实HTTP。新文件仍在原adapter边界，无新crate、依赖、厂商或图边。

固定源码 `tmp/learning-evidence-v4-qualification-2026-10-20-r19/` 七阶段exit0，**2,522 tests/61 groups/零失败零忽略**；908编译输入/1,351全输入、13crate及四入口程序核对。25项独立检查通过，新增旧r18诊断失败的原样冷回放及公开SDK能力/受控消费者契约比较。完整有限协调器七阶段exit0；18份实际原始请求的user输入均保留同一契约。配置传递通过不等于模型理解、来源认证或任务成功。

一轮同一普通目标真实运行65.629058秒，18次请求/响应、17次提议接受、17次确认反馈、180,000预留，Supervisor exit2，无超时。查询依次为 `planar dance stopped motion robot choreography`、`dance choreography`、`holonomic robot move path in:readme`。前两次分别报告NoEligibleRepository和NoRetainableReadme；第三次由模型自行带限定符，取得并由Owner保留 `https://api.github.com/repos/Geonhee-LEE/mpc_ros/readme` 的完整3,148字节正文，truncated=false，正文digest为85cd87adbdd4855489a56de00f20abf86f87ccf12821a18b99f7482888331760。仅作为未认证公共参考文本，未引入ROS运行依赖、代码执行或设备权。

原reference.json记录3,467字节，7次read_evidence分别覆盖[0,512)、[512,1024)、[1024,1536)、[1536,2048)、[2048,2560)、[2560,3072)、[3072,3467)，最后窗口395字节。原始全文范围读取完成，前3,072字节有后续已接受响应；最后395字节之后第17轮原请求包含完整保留正文，但其原始模型响应报告input_tokens=8,048，超过原8,000限额，decision accepted=false/rejection=capacity。响应里的submit_dance_candidate含5个cues，但未释放提议给Owner、未编译/接纳候选，不能称为合格方案。原始response保留，第17轮ToolResult及第18轮Request均不存在。SDK/只读CLI对完整Context/Memory/Evidence规范化送达返回Binding/拒绝，不能以已读源文件或有原始响应替代最后片段送达证明。

原请求记录的本地估算为7,064 tokens、normalized_request_bytes=28,255，供应商报告比估算高984；不是未发布下一请求的未知估算。冷检查完整决策数据只有一份3,148字节完整正文（read_coverage保留文本），search条目已是content_included=false的精确源引用，没有发现重复完整参考正文。五个活跃结果条目仍包含消息包装和完整性字段，尚未压缩；不能把全文重复作为已证实原因。后续需要可还原地压缩包装/冗余元数据并检查估算边界，保留原文、时钟/版本/来源/状态与原8k/2k限制，不凭提高阈值或改写旧失败制造通过。

Memory查询仍为 `stopped-motion-v1 history`，未使用精确历史标签。实际有Context5、Memory1、Evidence7（Reference）原始回复，但全量送达核验未通过；候选、试演、动作均零，无执行子记录可评估。实际完整读取是实质进展，参考驱动试演/反馈修订/正式结果、经验复用/学习/迁移、视频、训练、更多身体及实机仍未验收，完整愿景未完成。

限定记录：research-capabilities-acceptance.json、research-capabilities-verification.json、actual-capabilities-verification.json、actual-v22-verification.json、actual-capacity-diagnosis.json、research-capabilities-doc-review.json、final-source-verification.json，均位于r19；此前诊断、额度失败和所有旧记录保持原样。


### 2026-10-28：window-v23 可逆包装压缩通过，真实检索失败与首次启动失败分别保留

在现有model-adapter的window模块内新增普通实现/测试文件brain_learning_compact_decision_state.rs及测试，新增真实r19原始输入fixture。新根使用版本23、bounded-exact-learning-state-v2；v22的选择、正文/读取进度、Memory原规范化结果、当前工具和旧回放算法保持可用。新投影先生成v22，再逐条核对完整已序列化header，只有role/tool-result类型、空Message/ToolResult metadata、无structured_content、重复call_id/name等形状逐值匹配且逆向还原完整Message相等时，才省略冗余包装。is_error、turn、call_id、原提议函数/参数、精确result或result_utf8均保留。额外metadata或不匹配header保留原v22完整包装；未知/非canonical/精确数字文本不改写。逐条摘要移入manifest的decision_entry_integrity；完整原消息、source-pairs及投影摘要仍由原journal重新计算。contains仅用于已通过完整闭合历史核验后的送达匹配，不独立认证数据帧。拒绝/历史/有效性/权限标志、原工具schema和安全执行路径不变。

四项新增测试验证正文/错误状态及metadata回退、v22不变/v23逆向还原、真实r19被拒输入精确旧回放及压缩、重封摘要后的正文/证明/混合包装篡改拒绝。原公开Context/Memory/Evidence送达测试转为v23并继续通过。真实r19记录有一份完整Reference正文，不虚构第二份：旧模型消息23,777字节，新22,533，减少1,244（约5.2%）；完整normalized request从28,255变27,796，本地估算7,064变6,949。manifest也被本地估算计入，因此局部估算下降只有115；这不是新provider token实测，不改变旧input8048拒绝、17接受/17反馈/最后395字节未被后续接受的事实。原8k估算/报告输入、2k输出、24次/250k预留、3次研究、4,096完整参考及512字节用户源读取要求保持。

冻结源码r20七阶段exit0，2,526 tests/61 groups/零失败零忽略；911编译输入、1,354全输入、13crate依赖图和四入口程序核对。26项独立检查通过，新增原r19/v22完整源读后8048拒绝的冷回放，旧v9–v22及历次研究失败不重分类。v22实现文件仅调整私有可见性以复用codec，无新crate、依赖、图边、厂商、设备权或control路径。开发期并行library测试的时序失败、codec空字段匹配问题及真实fixture断言失败保留在development-logs，不算最终验收；冻结源码后的全量通过才是验收记录。

初始有限协调器依次资格0/独立检查0/driver0/实际核验1，不能说协调器全绿。Supervisor在ReadOnlyResearch::new报Unavailable，0.025936秒、exit2、无模型root/请求；源码顺序确认这发生在Worker spawn和record::begin之前。driver的actual_provider_attempted=true只是尝试启动标志，非实际API调用证据；startup-failure-assessment.json明确修正解释，原文件不改写。Unavailable共同覆盖DNS、超时、HTTPS client setup，本次未分解具体原因，不声称已修复网络实现。

2026-10-28恢复执行前重新核对911编译输入均未变、Worker/Supervisor摘要相同；两个回放example文件缺失，恢复driver在任何任务/模型调用前因文件缺失失败，原日志亦保留。独立重建版本摘要不同，保存但不用于验收；从r19已固定archive恢复两份与r20期望完全相同的例程，随后四程序逐一摘要一致。同一ReadOnlyResearch::new只读preflight成功，无HTTP/provider/device操作，才使用同一原目标/参数做一次新任务，不通过反复重跑制造成功。初始r20失败不改绿；独立恢复目录learning-evidence-v4-live-start-recovery-2026-10-28-r20七个运行/核验阶段exit0，所有原进程和task-scoped子进程确认终止。

真实任务22.121897秒，11请求/响应、11提议接受、11确认反馈、110,000预留，Supervisor exit2且未超时。模型依次查询planar dance choreography、mobile robot dance choreography README、robot dance choreography，均未使用in:readme；不能把契约送达当作理解。前两次客户端报告HTTP200、55字节完整读取、items/eligible/reported_total均0；第三次报告total_count15、items/eligible2，原两个README均HTTP200且完整读完，32,849和5,738字节，超过原4,096而没有保留/截断。三份诊断逐值进入下轮已接受数据；原HTTP字节未另存，来源认证仍false。最后仅提供cancel_task并确认stopped/task_completed=false。Memory仍查询stopped-motion-v1 history而非精确标签。SDK/只读CLI核验Context5/Memory1送达，Evidence0；原始输入最大4,699，无input Capacity。Reference、候选、试演、动作均零，simulation-child结果evaluated=false，不是物理成功。相同预算的完整参考决策容量尚未由这次实际运行验证。

下一步继续让模型在已公布的有限仓库/README检索契约和原额度内取得可用完整参考，验证全源送达后的候选接纳、独立试演、真实反馈修订与正式执行；可检查工具schema本身是否清楚表达检索语义，不能硬编码参考、替模型造候选或反复调用直到成功。更大文档支持需明确版本与资源设计，不能拿提高上限替代学习。全愿景、经验复用/学习/迁移、视频、训练、更多身体和实机仍未完成。限定证据：r20/qualification.json、independent-checks.json、development-verification.json、startup-failure-assessment.json、owned-process-terminal-check.json、window23-acceptance.json、final-source-verification.json，以及恢复目录actual-v22-verification.json（兼容文件名，内容window_version23）、actual-v23-inspection.json、actual-diagnostics-verification.json、actual-capabilities-verification.json、restored-progress.json、restored-qualified-examples.json与current-revalidation.json。


### 2026-10-28：window-v24 原生工具查询契约通过，真实跨任务历史失败命中，参考仍因大小未取得

本轮发现先前初始guide虽包含GitHub/README契约，实际当前Search函数描述仍为泛化公开文本检索；v21的source-purpose覆盖也把ReadMemory更精确的literal/Expired语义替换为含糊的goal phrase。现于原window模块内增加普通query-contract实现/测试文件，以版本24复用v23全部消息/压缩/源进度，只替换当前SearchReferences和ReadMemory的description。公开ToolKind基础schema和旧v23算法不改，新根、当前tool摘要与query_contract配置摘要均由完整原journal重算。额外metadata/output schema、伪造说明、混合证明不能靠重新封摘要获得接受。非查询工具保留旧来源描述，函数资格/名称/参数schema/Required或Named、provider选项、执行权、8k/2k、24次/250k、3研究、4,096完整参考和512字节用户读取要求不变。原查询送到后端的路径未修改，没有自动加限定符、改写词、指定参考或生成候选。

Search说明从ReadOnlyResearch::capabilities派生原数字和字段，明确默认name/description/topics、in:readme才匹配README正文、裸README只是关键词、单页两候选、完整UTF8保留边界、失败不是全网无参考，以及repository size筛选为KB而非README长度保证。依据[GitHub官方仓库搜索说明](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories)重新核对；配置仍不证明连接或权限。Memory说明恢复完整字符串在body/tag中作literal substring、标识符本身与叙述词有别、明确用户literal不得扩写、cold Expired不证明关键词错误且每次重试仍计费。新初始guide保留原始bootstrap/user字节，只澄清同一查询含义。没有改Memory匹配器、后端、网络规则、原始成功/失败或来源认证。

两项新测试覆盖当前函数与公开配置一致、消息/工具schema/模型参数不变、有界输入，以及伪造说明/metadata/output schema/配置证明被拒绝。受控JSON仅为source-shaped/no-provider，不冒充真实任务。开发期有一次依赖build目录消失，随后在磁盘约2GB时停止本任务编译、保留已验收程序与日志、清理本任务可再生target缓存；使用独立tmp/window24-target、debug=0/incremental=0重新构建。另修正一项semicolon静态检查，无lint放宽。冻结r21源码七阶段exit0：2,528 tests/61 groups/零失败零忽略，913编译输入/1,356全输入、13crate及四入口程序核对。28项独立检查通过，新增原v23取消/启动失败冷回放与公开配置/受控当前函数对照；旧v9–v23失败来源均保留。没有新crate、依赖、图边或control改动。

单次真实运行30.388995秒，11请求/响应、11接受、11确认反馈、110,000预留，Supervisor exit2、无超时，最终cancel_task且task_completed=false。第2轮实际Memory参数为stopped-motion-v1，Owner health=Available，命中1条原failed Policy/DeadlineExceeded经验。独立检查原注册episode.pb的SHA等于record.sources digest、scope为同一principal3/robot77、source task/session不同于当前，保留created/retention/conditions/tags和失败正文；完整3,994字节规范化结果逐值进入Request3的Memory槽位，并有后续accepted Decision3。原caller_delivery_verified=false和producer_authenticated=false字段保持原样；独立后验送达通过不回写历史、也不证明学习/新动作/当前事实。公开SDK/只读CLI对Context5/Memory1完整查询送达通过，Evidence0。

三次实际查询均由模型自行带in:readme：planar dance choreography in:readme；dance choreography in:readme；dance movement choreography in:readme。三页客户端报告total_count48/2748/935、各返回/合法2候选。第1次README分别报告完整读16,226字节与声明238,045但未完整读取（超过65,536响应边界）；第2次完整读7,266/5,835；第3次声明135,508但未完整读取，以及完整读53,511。没有把未完整读取的字节数填零/算完整，也没有截断保留；全六候选均未成为原4,096以内的完整Reference。三份NoRetainableReadme诊断逐值进入下轮accepted数据，原HTTP正文未独立保存，远程事实认证仍false。最高报告input6,256，无Capacity；无Reference、Evidence read、candidate、trial、motion，子执行核验evaluated=false。带正向Memory后的完整参考容量仍未通过实际运行验证。

原有限协调器在verify-live-v22.py退出1，原因是辅助脚本仍断言v21的ReadMemory/Search旧说明；不能说协调器全绿。其公共SDK和只读CLI已通过，原失败日志/脚本hash不改。另存修正脚本以受控契约的完整description作精确比较，同时保留十一条purpose核验记录；第一份修正产物漏写purpose报告行，亦另存first文件/日志后补齐，最终修正主核验通过。后续research/diagnostics/capabilities/current-query-contract/simulation-children/inspection六项只读核验与额外正向Memory source核验通过，全程不追加模型调用。修正核验器不能改写实际任务的取消结果。

下一步需解决有限检索候选与完整文档保留边界的实际适配，证明全源送达、候选接纳、独立试演、真实反馈修订与正式执行；不能靠固定仓库、改写原查询、反复调用直到成功或只调高原额度替代。较大参考支持需要明确版本、句柄/读取/存储资源与完整性设计，仍不进入control。完整愿景中的经验复用效果/学习迁移、视频、训练、更多身体和实机均未完成。限定记录：r21/qualification.json、independent-checks.json、query-contract-verification.json、actual-query-contract-verification.json、actual-memory-hit-verification.json、actual-v22-verification.json（兼容文件名，version24）、actual-diagnostics-verification.json、post-qualification-progress.json（原失败）、post-repair-progress.json、verify-live-v24-repaired-final.log、query-contract-acceptance.json和final-source-verification.json。


### 2026-10-28：有界研究恢复建议通过，模型已根据大小拒绝收窄查询，参考仍未取得

在已认可research边界新增普通research_recovery实现/测试文件，公开ResearchRecoveryGuidance、ResearchRecoveryStrategy及纯方法ResearchFailure::recovery_guidance。建议由原failure kind和最多两项原README outcome派生：InvalidQuery为CorrectQuery；NoEligibleRepository为AdjustTopicOrField；只有NoRetainableReadme且观测到TooLargeForCompleteRetention/ResponseTooLarge时才为PreferSmallerRepositories；其余InspectFailureBeforeRetry。未知或未观测大小不填零、不解释为过大。建议版本1与observations分开，包含原4,096完整文档预算、可选size:<N语法和repository KB单位；N由模型选择，没有数值、URL、仓库或候选答案。readme_size_guaranteed/relevance_guaranteed=false，guidance_only=true；QueryPolicy/RetryPolicy/BudgetPolicy/ExecutionAuthority枚举分别固定PreserveModelQuery、ModelDecisionAndNewChargedAdmission、OriginalTaskOnly、None，不能组合成自动重试/新额度/权限。API不请求网络、不改failure diagnostics、查询或原error Display。

Evidence组合把research_recovery和原research_diagnostics一起记录为普通非可信结果。原call_id、journal摘要及下轮输入绑定来源；元数据不认证远程事实，也不判断当前额度可用。最后一次搜索后即使仍有建议，实际工具仍由原额度提供取消。旧search/search_complete/search_complete_observed请求与完整保留路径、旧ResearchError/诊断版本、capabilities、window-v24算法/描述、schema、8k/2k、24次/250k、3研究、两候选、65,536响应、4,096完整参考及512字节用户读取要求全部不变。没有追加页、候选、截断回退、自动重试、新vendor/crate/图边或control改动。[GitHub官方说明](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories)核对size为repository KB而非README字节上限；不能拿筛选器当作文件大小保证。

四项新增测试覆盖七种失败策略、无大小观察/非大小原因、混合与跨阶段观察、原diagnostics不变、纯建议/无选定查询/原预算，以及模型自选in:readme size:<4原样传递、完整小文档保留和同一筛选下仍拒绝过大文档。研究19项针对性测试及严格检查通过。最初struct过多bool静态检查失败保留，改为不可组合的策略枚举，无lint放宽。冻结r22七阶段exit0，2,532 tests/61 groups/零失败零忽略，915编译输入/1,358全输入、13crate、四入口程序核对。30项独立检查通过，新增原r21/v24失败冷回放（不追加新建议到旧记录）和两份受控建议核对；受控诊断增至18例。完整有限协调器十一阶段exit0，旧r21辅助核验失败仍保持原样。

仅一次新真实任务，21.704915秒，11请求/响应、11接受、11确认反馈、110,000预留，Supervisor exit2、无超时、最终cancel_task/task_completed=false。三次原查询：planar dance choreography in:readme；planar dance waypoint movement in:readme size:<200；planar dance waypoint in:readme size:<50。后两次size值由模型自行选择，后端没有改写或预填。三份建议均从原NoRetainableReadme/size outcome独立重算一致，完整进入下一次accepted数据；可观察查询调整，不证明理解/学习/完成。

三页均报告2个合法候选。第1次README完整读16,226字节，另一份声明238,045而未完整读取；第2次声明136,301/219,300均未完整读取；第3次完整读4,763，另一份声明381,435而未完整读取。未完整读的drained_bytes/digest保持null；没有把声明长度当实际读取长度。完整读者均超过4,096，其他超过原65,536响应边界，均未保留/截断。HTTP正文未独立保存，远程事实仍未认证。SDK/只读CLI核验Context5/Memory1送达，Evidence0；最高报告input6,322，无Capacity。Reference/candidate/trial/motion均零，子执行evaluated=false。筛选有效性、相关性、完整Reference容量与反馈创作/正式执行不由这些失败样本证明。

下一步继续在明确资源边界下取得可用完整资料，并核对参考送达后的候选、隔离试演、真实反馈修订与正式执行。若支持更大资料，需要有界文档句柄/存储/读取和版本设计，不能只调高阈值或把截断称为全文；也不能固定来源/候选或反复调用直到成功。完整愿景、经验复用效果/学习/迁移、视频、训练、更多身体和实机仍未完成。证据集中于r22/research-recovery-acceptance.json、research-recovery-verification.json、research-diagnostics-verification.json、actual-recovery-verification.json、actual-v22-verification.json（window24）、actual-diagnostics-verification.json、post-qualification-progress.json、owned-process-terminal-check.json与final-source-verification.json。


### 2026-10-28：独立完整文档 owner/摘要句柄/分片读取通过，相关性与学习任务接入仍未完成

先核对r19/r12已保留的3,148/3,701字节内容：均为Markdown原文，不是误收JSON元数据，未据此改写旧媒体类型。新增现有research模块内四个普通实现/测试文件；公开ResearchDocument、Metadata、Handle、Slice、Error、FetchFailure及两个固定上限，并增加ReadOnlyResearch::search_document。它复用同一已审查client/固定GitHub搜索与README端点、public-IP/HTTPS/无代理重定向重试、原query256字节/单页两候选/65,536响应上限，但在这个独立API中完整保留至65,536字节。没有把旧FetchedLearningReference的4,096阈值调高，没有改旧Search/Complete/Observed路径、原diagnostics v1、capabilities v1、window24、工具schema、24次/250k、8k/2k、原3研究/48查询或用户512读取要求，也未让Supervisor/Worker学习路径调用新API。没有新vendor/crate/依赖边或control改动；旧helper仅扩大模块内可见性以复用端点/分类/仓库校验，旧算法不变。

Document私有String持有完整正文，无Serialize/Clone，Debug只含metadata。可序列化metadata不含正文；版本1 handle为query、固定源URL、client UTC取回时间、字节数及content SHA的规范化identity摘要。它是内容/来源选择，不是授权或任务绑定，policy明确HistoricalUntrustedText、CallerMustBind、execution None。读取必须携带匹配handle及UTF8字节边界；单片1..4,096，错误/无进度字符窗口拒绝，EOF明确空且reaches_end=true。读取不请求网络、不刷新访问或物理状态，不证明模型消费。存储容量、任务范围、逐条账本和当前访问需调用方接入，当前没有任务内source registry/持久owner/许可或模型批量工具。完整文档超过旧引用上限时仍不能通过旧Reference.validate；不会因下载而成为已学习参考。

新FetchFailure保存有限客户端diagnostics版本2，complete-document上限65,536；旧Reference失败v1保持4,096。新failure不是旧ResearchFailure，不会获得旧4,096恢复建议。缺失HTTP和drained长度保留null，不保留远程错误正文；最多仍检查原两个候选，无隐藏重试/任意URL。新API错误只含具名类别/有界观察，不含正文或凭据。

九项新增测试及研究28项针对性测试通过；覆盖64KiB完整边界、超限/空/非UTF8/非法源拒绝、63,000字节多字节文本逐片精确重组、EOF/小窗口/中间字节/foreign handle拒绝、metadata/Debug无正文、原引用仍拒绝大文档、保留原query/URL/摘要、原第二候选、invalid query零请求、HTTP429/unknown/超限失败。修正doc-markdown、semicolon和空String静态检查问题，初始日志保留、无lint放宽。r23冻结源码七阶段exit0：2,541 tests/61 groups/零失败零忽略，919编译输入/1,362全输入、13crate与四入口程序核对。32独立检查通过，新增r22原失败/恢复反馈冷回放、完整受控文档/元数据/窗口核验、公共API外部编译及ResearchDocument不能进入Serde快照的E0277编译拒绝。受控样本不冒充网络或模型；旧v9–v24记录均保留。有限协调器四阶段全部exit0，本轮没有重复运行旧学习模型任务。

仅一次独立公开源QA、零凭据/零Kinetra模型调用/零Worker任务、无重试，1.897714秒。查询沿用旧模型原文planar dance choreography in:readme，选择实际https://api.github.com/repos/Yoonmoonsik/bg3dnd/readme，完整保留16,226字节，经32个至多512字节local窗口重组，body SHA=7e9582e7dadfcdc0d7c3deec83811bcdb725cf2798aa30ebb3fc7f22fb5b68e0，handle/meta/原文件/全部offset与returned/EOF独立核对一致。该body digest等于r22第一份已完整读取却因4,096保留限制被拒的响应；旧失败缺URL，不把新URL追溯当作旧来源证明。原HTTP生产者未另行认证。

完整读取所保留README后，人工QA明确不接受它作为当前实体运动/舞蹈参考：全文介绍Baldur's Gate3/DnD游戏模组，Choreography/Dance是游戏职业名称，Planar见于法术名，未识别出支持所需实体动作改编的步骤。document-relevance-review.json是本次人工源检查，不是已实现的自动语义门禁或通用分类器。下载/全文读取/关键词命中均不证明相关性；该资料未激活为Reference，没有task binding、模型送达、候选、试演、运动或学习证据。

下一步须在原可信任务链中增加明确版本的文档注册/来源绑定、相关性审阅与引用激活，再接通有界读取。可研究逐片计费的批量读取和有界阅读状态以保持原模型/查询额度，不能把整个64KiB正文塞进快照、直接加额度或拿摘要当全文。当前完整大文档source API只证明资料持有与读取，尚未完成该接入。完整愿景、真实模型参考创作/反馈修订、经验复用效果/学习迁移、视频、训练、更多身体和实机保持未完成。证据：r23/research-document-acceptance.json、research-document-verification.json、actual-document-verification.json、document-relevance-review.json、live-document-run.json、public-document/live原文件、qualification.json、independent-checks.json、post-qualification-progress.json、owned-process-terminal-check.json和final-source-verification.json。


### 2026-10-28：被拒超大资料已接入原任务归档与模型有限预览（r25）

本次仅在既有research和Supervisor context模块增加普通实现/测试文件，无新crate/vendor/依赖边。Evidence原研究先取得Worker收费reservation，随后保持原query、单页两候选及65,536 HTTP界；仅完整drained、UTF8有效且因旧4,096 Reference界而拒绝的原文可单独保存，保留原候选ordinal（含只保留第二候选的情形）。小Reference仍走旧完整校验和Worker Reference准入；失败/部分/非法原文不保存为完整source。原始failure/v1 diagnostics/recovery不改；actual_retrieval=false仍表示未获得可用学习Reference，不表示零HTTP字节或零私有归档。

Binding仅Evidence、有效model-call reservation ordinal1..24/candidate0..1/原deadline下允许保存。原task/session/principal、query/固定源URL/原取回UTC、完整长度/body摘要/handle、candidate/order与本地save time进入明确未认证的pin。原任务私有0700目录内create_new0600源与pin，源完整写入、fsync后有限冷读重算摘要，重复源不覆盖；最多原searches×2候选×2文件，超额/软链接目录拒绝。全文件操作经spawn_blocking在非control路径运行，前后验证原deadline。该绑定仅selected process/task association，不是HTTP producer/host writer认证。返回模型的是≤512字节UTF8前片、metadata和紧凑pin引用/摘要，完整body和完整pin留在原任务外部记录。明确incomplete/untrusted/not Reference/reference_activated=false/authority=false，无新增read_evidence来源、隐式额外读取、预算、重试、query替换或通用相关性审批。

ResearchDocument::restore_complete公开纯函数校验显式选中不可信历史归档的metadata/handle/完整正文，拒绝改动/多余/重复字段；不作网络/查询、不重定时间、无scope或执行权。其source_url为历史记录端点，不证明原实际生产者；metadata仍CallerMustBind/HistoricalUntrustedText/None，完整owner无Serialize/Clone，不进入一般快照。

八项新增行为测试通过，四项指定Rust检查、构建/示例/schema七gate均0；2,549 tests/61 groups，35独立检查和修复验收脚本后的有限协调器11阶段全0（原协调器在外部JSON顺序断言处失败，原脚本和失败日志均保留）。编译输入923、全输入1366，13crate图检查通过。外部SDK冷读r23真实16,226字节归档恢复原identity/time，改正文拒绝；整体owner Serialize继续E0277拒绝。旧v9–v24失败与r23真实源/负相关性审阅及旧四程序均保留。

仅一次原goal真实DeepSeek任务，11.704735秒、Supervisor exit2、timeout=False；attempt/accepted/feedback=6/6/5、reservation=60000、最高provider input=5757。新归档完整拒绝源0份，0个预览被独立确认进入随后accepted normalized input；原query与原候选HTTP全量摘要/长度、pin/task/candidate/preview/历史源/原model journal逐一核对。Context/Memory/Evidence读取数=3/1/0，reported candidates/trials/motions={'candidates': 0, 'trials': 0, 'motions': 0}，reported completed=False。源码/原四程序在全检查及本次真实任务间不变，未重跑直到成功。预览送达不是模型理解或参考相关性证明，更不是全文消费、试演或学习成功。

本次是原任务拒绝源的保存/有限预览接入；不是完整大文档Reference激活/全文任务读取，未完成一般语义相关性门禁、参考驱动改编/隔离试演/依据实际反馈修订/正式执行、经验复用效果/迁移、视频、训练、更多身体或实机。证据见tmp/learning-evidence-v4-qualification-2026-10-28-r25/rejected-source-preview-acceptance.json、controlled-preview-verification.json、actual-preview-verification.json、actual-v24-inspection.json及全量qualification/independent/source verification。

前一r24全量检查保留为失败：2,548通过/1失败。原始canonical command/World因果回放确认physical Completed，但反馈304,978,542ns超过原100,000,000ns而StaleFeedback拒绝，未刷新观察、未完成任务；墙钟调度延迟根因未证实。随后仅一次命名用例新复现通过，再启动本r25独立全量检查，无源码/策略/时效放宽、无r24模型任务。failed-checkpoint.json和所有原失败源/日志/归档持续保留，并在本轮独立冷验。

本次真实检索两候选声明238,045/443,825字节，均在原65,536响应界拒绝，完整正文/归档/预览均0；真实preview路径未被触发，不声明送达已证实。第6 accepted call为read_context：Worker在原100ms内Prepared，Supervisor整段往返过期，未交付本次Context feedback，CallerFailed带pending feedback关闭；整体normalized delivery=Binding/false、readonly CLI=2。此前一份stopped-motion历史Memory在随后accepted输入中与原文完全相同，独立核对通过；不等于整段上下文交付或学习成功。独立验收脚本曾把结构体字段顺序和排序JSON字符串比较误判；保留原失败，另建修正版按完整JSON值比较（不删字段），35个逻辑检查恢复通过，产品源码及策略不变。下一步应先处理原Context过期的有界拒绝/恢复，再验证真实preview路径及大文档任务读取与相关性/引用激活。


### 2026-10-28：Context调用方过期拒绝与原预算内有界恢复（r27）

此前实际失败显示Worker Prepared并不保证调用方整段往返及时。本次仅在显式Evidence模式将有效Prepared但原100ms往返过期转为learning-context-delivery-refusal-v1；不改Worker health或原wire。模型仅收到历史不可用拒绝、原task/session/context/query/status、wire摘要及调用方elapsed；packet、source body/handles不进入拒绝反馈，available/prepared_sources_usable/freshness/authority/delivery/authentication均false，墙钟独立认证false。原来源清空，下一次Context须重新计费；至多一次恢复机会，第二次拒绝只允许Cancel。无隐式重试/返还/加预算/改原时间/延长会话；旧非Evidence模式保留原过期行为。

闭合回放重建完整新投影并比对原字节摘要/范围/查询/model收费；elapsed不得小于100ms、不得超过原任务时长或原Decision至ToolResult记录区间。必须在随后accepted模型输入精确出现。计数中的Context拒绝不是已交付Prepared；拒绝会清除证据读取依据，新付费成功Context才可恢复。旧缺feedback的r25实际记录继续Binding/false，未被新代码追溯修复；原bootstrap及Prepared context-06是字节一致的回归fixture。新格式是结果数据版本1，window24/工具schema不改；原24calls/250k、8k/2k、3研究/48查询、4KiB Reference、64KiB独立source及512预览不变。无新crate/vendor/依赖边，core/runtime、Worker生产代码、device/control/safety代码无改动。

七项新增测试、七gate、2,556 tests/61 groups、39独立检查及13有限协调器阶段通过；编译输入930、全输入1373。受控调用方时钟+真实Worker证明第一次拒绝无可用来源、两次付费而非自动重试、成功新Context恢复或第二次失败取消；受控模型callback闭合原记录证明精确送达拒绝及恢复，错误读取被拒Context的SDK/CLI拒绝。受控替身与真正API实验分开记录；旧失败/旧四程序/源码快照全部保留。

仅一次原goal真实模型实验，对已选无执行器Supervisor在首次Context持久化时至多注入一次约150ms停顿；不向Worker发送信号，无新来源运动或预算增加。实际摘要（不能由gate通过替代）：{"accepted": 14, "caller_refusals": [{"execution_authority": false, "following_accepted_input": true, "new_charged_context_query": 2, "next_tool": "read_context", "observed_roundtrip_nanos": 178042792, "original_model_turn": 0, "prepared_context_delivered": false, "query_ordinal": 1, "source_time_refreshed": false}], "candidate_admitted": false, "controlled_fault_injections": 1, "fault_exercised_caller_expiry": true, "feedback": 14, "final_capacity_refused": true, "final_local_input_estimate": 7315, "final_provider_input_reported": 8215, "highest_reported_input_tokens": 8215, "model_attempts": 15, "previews_with_next_accepted_input": 1, "raw_candidate_cues": 3, "real_model_received_refusal_and_queried_again": true, "reference_read_bytes_with_next_accepted_response": 2048, "reference_record_read_bytes": 2241, "reference_retained": true, "rejected_source_archives": 1, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "reservation": 150000, "retained_small_reference_semantically_accepted": false, "seconds": 36.228768, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"error": "Binding", "verified": false}}。拒绝后新计费读取若被确认，仅证明这一有限恢复行为；不证明通用模型理解、参考相关性/全文学习、技能或实机成功。完整愿景继续未完成；资料相关性/正式激活、大文档有界任务读取、候选/隔离试演/实际反馈修订/正式验收、经验效果/迁移、视频/训练/更多身体/硬件仍须独立完成。证据见tmp/learning-evidence-v4-qualification-2026-10-28-r27/context-delivery-acceptance.json、context-delivery-verification.json、actual-context-delivery-verification.json、actual-v24-inspection.json及qualification/independent/source verification。

前一r26全量检查保留为失败：2,555通过/1失败，真正冷Memory停止查询前的无关运动seed因161,492,708ns旧反馈在原100,000,000ns界正确拒绝。仅该停止测试改用已有真实Worker发布的任务声明记忆、按原tag查询，无准备动作；真实Worker/冷源/原查询计费/停止/零运动/仓库不变断言保留，World/动作/目标验收源码及其测试不变。旧失败原件、冷回放、四程序及日志均保留；新准备数据经独立公开archive接口复核。

实际任务终点：最后响应提出3个cue，但provider input=8,215超过原8,000界；local estimate=7,315、normalized bytes=29,257，差900。原响应在准入前capacity拒绝，该turn无feedback；15次attempt/14accepted/14feedback、150k预约，候选/试演/运动均0。已保留Reference正文1,976字节、记录2,241字节；全文人工审阅为儿童艺术游戏介绍，dance/stop-motion仅列于艺术门类，没有支持该机器人cue的舞蹈步骤，未接受为动作学习资料。此为人工QA，不是语义门禁已实现；旧Worker按字节/来源规则保留Reference的原记录不改。2,241记录字节确经512片完整读取，但仅2,048有随后accepted响应；最后193字节片之后响应被capacity拒绝，整体normalized delivery仍Binding/false，不能称全文消费已证实。前缀中真实Context过期恢复和512拒绝源预览送达已独立确认，二者不等于任务或学习完成。下一步须保留原额度改善输入冗余/估算，并在候选创作前审查适用的参考资料。


### 2026-10-28：有界输入精确共享元数据（window25，r28）

在原window24决策数据上增加可逆的hex字节/元数据字符串/Task identity字典；原文、query、Memory、参数、原来源时间、当前offer、工具schema/options保留。未知或保留字段、无净字节收益退回旧原样frame；最多512原子/32task、深度及恢复体积有界，坏index/重复表项/循环task/改摘要或正权限/非规范表示拒绝。闭合回放仍从完整原journal独立重建请求，v1–24算法和旧证据不改。无新crate/依赖边或domain/control/device修改；8k/2k、24calls/250k、3研究/48查询、4KiB Reference、64KiB独立source、512预览和原token估算不改。

七工程gate、2,560 tests/61groups、0失败/0忽略；41独立检查通过。原r27超限请求精确可逆，受控请求29,257降至28,227字节，少1,030字节；不是provider配对token测量。编译输入934、全输入1377。旧8,215超8,000的拒绝、缺feedback、失败来源和源码快照均保留，不追溯补为成功。

仅一次原goal真实DeepSeek任务，结果：{"accepted": 12, "caller_expiry_and_new_paid_query_verified": true, "cancelled_without_completion": true, "feedback": 12, "highest_reported_input_tokens": 6381, "model_attempts": 12, "near_8000_capacity_resolution_proved": false, "paired_provider_token_savings_measured": false, "previews_with_next_accepted_input": 3, "rejected_source_archives": 3, "reported_status_maximum": {"candidates": 0, "motions": 0, "trials": 0}, "reported_task_completed": false, "requests_with_shared_metadata": 9, "reservation": 120000, "retained_reference": false, "seconds": 26.299823, "supervisor_exit": 2, "timed_out": false, "whole_normalized_delivery": {"available_slices": 0, "contexts": 6, "memory_reads": 1, "reads": 0, "verified": true}}。相同单次非actuator Supervisor停顿再次验证调用方过期拒绝及新计费Context，未向Worker发信号。12次原生响应均准入，整体normalized delivery冷验通过；3份超大源的有限预览进入随后accepted输入。三次原研究额度后仍无界内完整Reference，模型取消，候选/试演/运动/正式执行均0；此较短路径不证明旧近8k超限彻底解决，也不证明参考学习或完整愿景。

原诊断验收脚本直接比较字典引用与恢复数据而失败；原pin、脚本、协调器失败和日志均保留。另建4个带独立逆变换的只读检查版本，剩余8阶段通过，无产品源码修改或第二次模型任务；不将原协调器改成全绿。资料相关性/激活、大文档任务读取、参考创作/隔离试演/反馈修订/正式验收、经验效果/迁移、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-28-r28/shared-metadata-acceptance.json、shared-metadata-verification.json、prior-v24-verification.json、actual-v22-verification.json、recovered-verification.json及final-source-verification.json。


### 2026-10-29：原始目标观察、会话唤醒及资料读取实测（r33）

动作结算与目标验收分开：新任务在开始前以 origin v2 声明独立设备所有者观察；设备所有者在原始成功动作结算后实际重新采样，保留时间、版本、来源、有效期、原任务与子动作身份。目标日志保存独立观察编号及完整比较字段，回放仍须加入单独原始观察文件，并逐项重建比较。原动作反馈不改时间、不替换；原100ms门槛和新采样50ms有效期均保留；没有额外模型、查询或动作额度。旧 origin/progress v1 字节与验收规则保持，不能自动升级；新版便携进度归档携带完整观察来源。缺失、重复、外来、重新校验后更改的来源以及自身过期的新观察均拒绝。

会话空闲等待改为由原始输入和有界记忆完成队列的通知唤醒，仍从原队列取回结果；10ms后备轮询保留，动作控制tick不改。通知不是结果、预算或权限，原100ms过期和未完成IO额度保留规则不变。旧 r32 Context 实际耗时101,981,500ns的拒绝与246份原件、源码和四个程序保留，冷读确认仍为Expired。本轮保存的同名完整容量流程成功，Context=3,026,417ns；原始窄查询全文digest、确切历史记录、World来源因果回放及零读取者动作经公开SDK/只读CLI验证。此为不同运行的记录，不是配对性能测量，也不证明旧超时的具体阶段原因或硬实时保证。

七工程gate、依赖架构与协议生成检查通过；2,582 tests/61 groups，0失败/0忽略；50独立冷检查通过。编译输入947、全输入1390。原 r29 CLI启动失败、r30旧反馈过期、r31不支持版本旧断言、r32 Context超时及其原日志/来源/源码快照/精确程序均保留。r31版本测试修正为明确不支持的版本3，没有撤销旧版本兼容/禁止静默升级检查。

v5资料读取现在经过完整工程验收：独立保存的超大文档仍为未激活、不可信来源；任务内工具以已发现的handle、原搜索attempt/candidate、pin digest及有界字节窗口发起读取，每次消耗原模型/查询额度。Worker先登记原始100ms读预约，Supervisor在非控制IO路径冷读原文件，反馈及SDK回放要求确切原来源/字节/计费/下一次准入输入。4KiB Reference、64KiB完整独立文档、512-byte预览、24 calls/250k、8k/2k及48查询/3搜索均未扩大；读取不等于相关性、Reference激活、理解或学习。

仅一次真实DeepSeek任务：14.831022s，8次请求/响应/准入/反馈、80k预约，最高实际input=7,197。单次非执行器Supervisor停顿使首Context实际往返203,101,333ns，原拒绝进入随后准入输入，模型以新的付费查询2恢复；Worker未被暂停。1次原搜索保留16,226与25,005字节两份超大源及原pin/预览。第8次响应请求读取后者offset=512、maximum=512；原查询7在26,804,208ns取得[512,1024)原文并记录反馈，未激活Reference。随后本地Capacity使生成下一轮输入失败，没有第9次request/response；没有确切失败输入字节/token记录，不由上一轮7,197推断其数值。该512字节没有随后准入模型输入，全文及整体research normalized delivery均未证明；Context/Memory前缀送达已验证。候选、试演、动作、正式执行和学习成功均0，完整愿景未完成。

原只读协调器把research-read文件误纳入research搜索glob而失败，原脚本/pin/日志保持；首次恢复误覆盖旧辅助协调器触发pin拒绝，亦保留，并恢复其原字节。另名的限定搜索文件检查器及独立窗口逆变换检查器完成剩余10项只读核验，没有产品改动或第二次模型任务。下一步须从这份原始v5历史精确重建容量拒绝请求，保留原额度减少冗余表示，再完成资料适用性/激活、参考驱动候选/隔离试演/反馈修订/正式验收和经验效果；视频、训练、更多身体及实机仍独立未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r33/acceptance.json、qualification.json、independent-checks.json、new-goal-observation-verification.json、memory-capacity-wake-verification.json、actual-research-read-verification.json、recovered-verification-v33.json。


### 2026-10-29：资料阅读窗口 v26 实施，整体验收未通过（r34）

从 r33 原始8轮规范化请求/响应/工具回执精确重建未准入的下一轮输入：32,662 bytes / 8,166 estimated tokens，超过原8,000限制；这不是原任务第9次调用，也未新增预约。v26仅供明确声明的 v5 资料读取任务使用，旧1–25视图与v4根记录保持原算法。原预约以可逆字段及完整digest保留；已先送达的搜索诊断在随后付费原文读取后，可改为保留原journal digest、完整source metadata及attempt/candidate/pin的历史目录。当前原文字节保持，新增读取范围明确不表示理解、Reference激活或权限。未增加依赖、crate或控制路径；本轮仅11份模型适配层文件变更。

5项针对检查与实际Worker/受控模型回调检查通过。旧历史的受控v26下一输入为28,412 bytes / 7,103 estimated tokens；另13个受控窗口覆盖原25,005 bytes，最高7,606 estimated tokens，仍在原调用/预约/查询限额内。这些是未准入的离线表示检查，不是实际模型全文送达或学习证据；原r33仍为8次调用、未送达完整资料。

冻结950编译输入/1393全输入；构建、examples、schema生成、fmt、check、严格clippy及架构检查通过。完整61组测试为2,586通过、1失败、0忽略，故整体验收失败，未启动后续独立验收批次或真实API任务。失败为旧视觉流程 native_visual_live_ingress_controls_stop_owner_and_replay_original_history 的 WorldCandidate(Deadline)。9份原现场文件、完整失败日志、固定源码和四份精确入口程序保留；公开VisualAttemptArchive冷读确认原Rejected(Deadline)、原输出digest和无local-execution。原请求26,907,375ns、截止2,026,907,375ns、capture36,006,833ns、native completion78,455,542ns；capture至completion的42,448,709ns含其他工作，不能当作纯推理耗时。配置20ms native latency，但内部各阶段时间未记录，具体失败阶段与原因尚未证明，不扩大限制、不通过重试改写失败。下一步补齐原始阶段诊断并修复后重新冻结验证。完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r34/failed-checkpoint.json、qualification.json、original-failed-native-verification.json、original-failed-native-visual-sha256.json及final-source-verification.json。


### 2026-10-29：v26 阅读视图与视觉超时阶段通过工程核验，真实任务仍未完成（r35）

保留 r34 的原失败现场、固定源码、四份精确程序及全部3,469份原文件；公开协议冷读仍为原Rejected(Deadline)，不补写其内部时间或推断旧根因。现有Worker模型线程以私有类型记录Admission、AfterRetention、ManagedCompletion、NativeLatency、AfterDecode及原检查/调用区间，写入现有512-byte不可信诊断字段；不新增协议、依赖、crate、权限或控制等待。原20ms native latency与原请求期限保持。实际ONNX配受控读取延迟验证：模型调用外层原区间39,893,958ns超过20ms时保留16,384-byte完整输出与digest、拒绝World发布；独立冷读核对原区间/配置/期限/全部概率字节。该区间含模型管理和受控读取，不等于纯ONNX算子耗时；不证明旧随机延迟消除或普通宿主机具有硬实时保证。

七工程gate、架构与schema检查通过；2,588 tests/61 groups，0失败/0忽略；53独立冷检查通过。950编译输入/1393全输入冻结。v26明确仅用于v5任务；原r33全部3,903份文件保持。独立逆变换确认r33未准入输入8,166 estimated tokens，新受控视图7,103，原限额8,000；受控13窗口覆盖25,005 bytes，最高7,606。原r33仍只有8次调用、全文未送达，未续跑或新增原预约；受控表示检查不是模型理解或学习。

仅一次真实DeepSeek任务：26.41484s，14 requests/responses/accepted/feedback、140k预约、最高实际input7,235，无超时，Supervisor exit2/Capacity；没有attempt-14-request，确切未准入下一输入尚待重建。单次非执行器Supervisor停顿沿用原过期拒绝/新增付费Context恢复，Worker未被暂停。三次模型自主搜索后保留一份2,727-byte原文（3,029-byte Reference记录，无截断）；资料语义适用性与理解仍未证明。两次ReadEvidence使用错误32-byte来源摘要，原收费查询均SourceUnavailable；两份拒绝进入随后准入输入。第三次提案提供33个字节而被schema拒绝，没有对应evidence-14来源文件。独立核对当前原输入包含正确hex摘要，但current offer没有其完整原生数组；核验器不修正模型参数、不重查、不替换摘要。有效Reference读取片段0、候选/试演/动作/正式执行/学习成功0；没有read_research_document实际调用，此路径的空delivery成功不能当作全文送达。下一步从原记录重建此次Capacity并提供确切可复制的原生读取参数，再验证资料消费、适用性及参考驱动创作/修订/正式执行。

原只读协调器的query-contract检查仍断言窗口25而失败；第一次只读恢复的inspection同样断言25而失败。原脚本/pin/协调器/进度/失败日志均保留；另名v26检查器完成剩余8项只读核验，无产品改动或第二次模型任务。新增参数取证脚本最初错误期待不存在的worker_command_sent字段，原脚本及KeyError日志保留；另名v2依实际proposal_rejected、executed及独立来源文件核对通过，不编造该字段。完整愿景、真实资料学习、视频/训练/更多身体/实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r35/acceptance.json、native-deadline-stage-verification.json、research-window-v26-verification.json、original-r33-sdk-verification.json、actual-v22-verification.json、actual-native-selector-verification.json、recovered-verification-v35.json及final-source-verification.json。


### 2026-10-29：原生参考读取参数 v27，完整搜索文本与付费读取回执分别取证（r36）

从原 r35 14轮请求逐字重建未准入的下一输入：43,310 bytes / 10,829 estimated tokens，原限额8,000，未续跑任务或新增预约。主要增量是schema拒绝后历史Context恢复为包含源文档的完整包。v27仅用于新v5任务，沿用现有严格formatter把历史Context保留为原时间/版本/来源/有效期的元数据，原完整包留journal，并重建所选Message及完整来源digest；不把旧观察刷新或给予权限。当前offer提供原生read_evidence参数：原Context ID、index、确切32个整数摘要、经既有范围证明得到的下一未覆盖字节及512-byte上限。模型仍须自主提案；错误摘要/数组/窗口照旧拒绝，未自动修正或调用。最新Context拒绝或格式损坏时不退回旧prepared Context，未提供该工具时不提供读取参数。重新封装的摘要/Context/offset/上限替换仍被原journal重建拒绝。旧窗口1–26与v4保持原算法；不新增crate、依赖或控制路径。

旧r35历史的新受控表示30,489 bytes / 7,623 estimated tokens，原拒绝反馈保持，仍未预约/调用。实际Worker配受控source/model callback完成5个原收费窗口，完整2,142-byte测试Reference记录进入随后准入输入；公开SDK独立冷读及缺失/更改来源拒绝通过，这不是HTTP/真实模型理解或学习。七工程gate、架构与schema检查通过；2,593 tests/61 groups，0失败/0忽略；56独立冷核验通过。原r35全部4,085份文件及旧r33/r34记录、源码和精确程序不变。

仅一次真实DeepSeek任务：15.533248s，10 requests/responses/accepted/feedback、100k预约，最高实际input7,420；无超时，Supervisor exit2/Capacity。保留2,040-byte完整ChoreoMaster README（2,330-byte Reference记录，无截断）。独立对比原Worker文件、原search回执、字典逆变换后的frame及accepted响应，确认完整参考正文已随search进入原第8、9轮归一化模型输入；这不证明原始provider HTTP字节已另行记录、模型理解、资料语义适用性或学习。search成功包还包含rejected_source_inspection第五字段，未匹配旧四字段参考去重形状；下一输入重复数据需从原件继续重建，尚不将此推断为唯一Capacity原因。

第10次模型响应原样复制了当前offer的完整原生参数，Worker原查询Prepared并返回确切原文记录[0,512)，未改摘要、期限、预算或源文件，反馈已记录并准入。随后没有attempt-10-request；确切失败输入字节/token仍待重建。此最后付费读取片段无随后准入模型输入，公开整批付费读取delivery仍为Binding/false；不能因搜索正文已经送达而改写该拒绝，也不能把最后片段回执未送达说成模型完全没收到参考。取证字段original_roundtrip_ns为Worker completed-requested间隔，非Supervisor往返耗时。候选/试演/运动/正式执行/学习成功均0，没有read_research_document实际调用。完整愿景及视频/训练/更多身体/实机仍未完成。

15项顺序后续阶段全部结束，无新检查器失败或恢复重试，无第二次模型任务。下一步保持本次原任务及失败，重建首个有效读取后的Capacity，审查完整search/Context/reading-progress重复表示，并在后续任务中准确区分参考正文送达与特定读取通道的回执送达，再推进参考驱动候选、隔离试演、反馈修订、正式验收与经验效果。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r36/acceptance.json、native-selections-v27-verification.json、native-selector-model-verification.json、original-r35-sdk-verification.json、actual-native-selections-v27-verification.json、actual-first-literal-read-verification.json、actual-reference-text-delivery-verification.json及final-source-verification.json。


### 2026-10-29：v28 已送达替代来源目录与完整正文单份保留（r37）

原r36十轮请求逐一重建一致；首个有效付费读取后的未准入输入为33,091 bytes / 8,285 estimated tokens，原限额8,000，未续跑或新增预约。新v28仅用于新v5任务；不改变v4及旧窗口1–27算法、输入/输出/调用/查询/搜索额度、4KiB完整Reference或64KiB独立文档上限、原100ms期限及执行权限。首次搜索后的模型输入保留完整原search/preview数据；有随后完成的准入响应且后续原Context关联相同Reference和任务后，才把旧替代预览变为历史来源目录，保留原inspection digest、handle、attempt/candidate/pin、来源URL/原获取时间/长度及未激活/无权限声明。未知字段、外来任务或错误元数据身份不精简。全部原件留journal及原pin文件，目录不认证生产者、不自动读取或激活Reference。

部分读取期间完整主参考正文不变；只有既有严格阅读范围证明覆盖完整记录、且完整正文/URL/截断状态/Reference ID逐项一致，才把search中的第二份正文改为指向当前reading_progress完整正文的显式位置，保留一份全文与原元数据。所选Message、entry完整性、共享字典及封闭重放均从原件重建。原r36历史的新受控下一输入31,465 bytes / 7,867 estimated tokens；原首512 bytes后其余4个受控窗口覆盖2,330-byte同源记录，最高7,892估算，无新预约/API。此为未准入表示检查，不是旧任务模型消费或学习。

实际Worker配受控source/model callback同时验证首次search原文/inspection完整送达，以及5次原收费读取后在当前输入保留一份完整2,142-byte参考文本，8轮封闭记录和公开SDK冷读证明来源及随后准入输入；缺失/改变来源仍拒绝。新版本没有增加crate、依赖或控制路径。七工程gate、架构、schema检查通过；2,598 tests/61 groups，0失败/0忽略；59独立冷核验、16顺序后续阶段全部通过，无新验收检查器失败。原r36全部4,153份文件及旧r33/r34/r35记录、源码、精确程序保持。针对测试早期把完整read回执误当所选read-view作精确比较而失败，已按既有接口同时保留完整journal并比较经审查所选视图；另一受控fixture最初缺少由Supervisor补入的完整reference对象，原失败记录保留，修正为读取实际Worker保存的原Reference文件，不伪造来源或放宽产品验证。

仅一次真实DeepSeek任务：19.974975s，12 requests/responses/accepted/feedback、120k预约，最高实际input7,335；无超时，Supervisor exit2且明确取消而非完成。原三搜索结果为NoRetainableReadme、NoRetainableReadme、NoEligibleRepository；有界拒绝文档/预览仍为未激活来源，没有界内完整主Reference。模型未调用read_evidence或read_research_document，最后cancel_task明确task_completed=false；候选/试演/动作/正式执行/学习成功均0。Context/Memory等原结果的整批normalized delivery通过，空research-read delivery不表示文档全文消费。没有新Capacity错误，但本次没有实际走成功Reference目录/全文复用路径，不能据此声称真实近8k问题已完全解决。没有第二次模型任务或直到成功的重试。

下一步继续已批准的学习闭环：审查已完整保留文档的任务作用域阅读/适用性审查与Reference接入，以及真正参考驱动候选、隔离试演、反馈修订、正式验收与经验效果；不能把取消、已保存来源、候选编译或工程全绿当作学习完成。视频/训练/更多身体/实机及完整愿景仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r37/acceptance.json、retained-reference-v28-verification.json、retained-reference-model-verification.json、original-r36-sdk-verification.json、actual-retained-reference-v28-verification.json、actual-v22-verification.json及final-source-verification.json。

## 2026-10-29 r38：可独立核对的原文片段选择；尚未激活Reference

新增公开适配契约ResearchReferenceSelection及ResearchDocument::select_reference_excerpt/restore_reference_selection。调用方显式选择最多4096原UTF-8字节，记录完整原文handle、query、URL、原获取时间、完整长度/摘要与精确片段范围/内容；选择身份覆盖版本、完整来源元数据与片段。重开要求先恢复完整原文，片段之外的原文更改也拒绝。拒绝外来handle、空/纯空白、EOF、无效UTF-8窗口、超限、未知/重复字段、替换片段/范围/摘要/来源和伪造权限。只有Serialize、没有绕过完整源检查的Deserialize入口。

架构、schema、七工程gate全部通过；2,602 tests/61 groups，0失败/0忽略。四项新增行为测试覆盖上述边界。独立编译公开SDK程序，直接核对r37原真实检索留下的16,226与16,162-byte完整文档，从offset512选最多2048字节，保存选择、销毁owner、重新读取完整源并恢复选择，再逐字节对比与拒绝替换；原r37全部4,264份文件保持原摘要。历史文档仅用于离线核验，没有新的模型API、Worker查询、候选、试演或正式动作。

本次是显式资料选择的基础接口，不是完整Reference接入：task_binding仍CallerMustBind、execution_authority仍None；未改变旧Reference的4096-byte上限、未新增模型工具、未激活来源、不证明模型阅读/理解或动作相关性。没有为未接入的接口额外运行真实付费任务。r37取消及所有旧失败仍保留。下一步需把显式选择、任务作用域核对、原预算及明确Reference记录连到模型工具，再检验参考驱动候选、隔离试演、修订和正式执行。完整愿景、视频、训练、更多身体、实机仍未完成。证据：tmp/learning-evidence-v4-qualification-2026-10-29-r38/qualification.json、reference-selection-verification.json、final-source-verification.json。

## 2026-10-29 r41：显式来源选择接通，受控闭环通过；真实任务失败如实保留

新增局部v6 SelectedReference、LearningResearchSource/SelectedLearningReference、新模型工具select_research_reference及bounded-learning-context-v6，复用既有window28；旧v5不能获得新工具。来源/片段字段有闭合验证，实际适配器重开完整原文并验证私有任务pin。读之前在原Worker账本预约查询，owner保留最后原选择/ordinal/deadline，拒绝替换、重复或过期接纳。选择进Candidate阶段仍没有动作权限；领域Reference内容摘要是精确片段SHA，selection_id另行绑定完整来源与所选范围。完整Source不塞进worker状态，原4KiB Reference上限不放宽。新CLI选项需全部原父模式，15参数完整配置与超额拒绝有独立入口测试。

最终七工程gate、架构和schema检查通过；2,611 tests/61 groups，0失败/0忽略。受控模型/来源加实际Worker：一次已收费不可用回执后，另一次原收费查询接纳512-byte精确片段（完整受控源6,750bytes），产生测试候选，隔离试演与正式执行使用独立设备/执行/Episode身份。公开SDK独立重开6次模型准入/反馈、60k预约和2次选择（1次保留），并拒绝缺失/改pin/改owner时间等替换；6份原trial/formal Episode逐一由保存的独立CLI程序重开。另一个实际Supervisor/Worker私有IO测试拒绝外来任务pin且不退款，再在新原查询内保留正确片段，无动作。上述模型与来源为受控测试，不是HTTP、真实模型自主创作、语义理解或学习成功。

只运行一次真实DeepSeek任务，无故障注入、无超时、无第二任务：47.409353s，24 requests/responses/accepted/feedback，240k原预约，最大估算input7,410（原8,000上限、24调用/250k总上限不变）。原三次搜索在前两次无4KiB内完整文档后，第三次返回temyduwn/dance-choreography README；完整正文129bytes，是舞蹈版权/演出权智能合约简介，没有动作教学。Worker保存的Reference记录358bytes，第11次模型调用的原付费读取一次完整返回[0,358)，随后准入输入确含完整reading_progress正文，当前工具描述也明确提示已完整覆盖、重复读取不会增加内容。

随后12次原查询均因模型改错32-byte摘要而SourceUnavailable，最后一次模型返回摘要数组仅31项，触发schema拒绝而没有再收费读取或候选。模型未调用select_research_reference或read_research_document，候选提交/试演/正式动作/学习成功均0，最后已报告的Worker候选预算使用0。Supervisor退出2，原因是原模型预算耗尽。只读公开CLI核验通过：5个Context、13个证据读取（1次可用）、1次Memory，以及0次大文档读取/0次显式选择；零条选择的通过不证明新路径被真实模型采用。候选阶段实录offer为submit_dance_candidate/read_evidence/read_research_document，没有select_research_reference或cancel_task。完整读取和保留字节不能说明资料适用；提前自动保留小文档、缺少不适用后的重选/取消，以及重复读失败后的规划收敛，仍是明确缺口。

工程期间r39/r40资格验证在发现内容摘要/选择身份混用及完整入口参数上限问题后主动停止，原源码/精确程序/部分日志保持，未算作最终通过。初版验收脚本曾从错误层级读取估算token而写0，补充脚本又错误期待读取schema拒绝附带候选status；原报告、脚本及KeyError保留，另存v2脚本从input_budget严格重算7,410并核对最后实际Worker快照，未改模型/Worker原记录或新增API。最终证据指向actual-reference-verification-v2.json与actual-input-budget-verification.json。

旧r38/r39/r40全部文件保持原摘要，完整愿景及视频/训练/更多身体/实机仍未完成。下一步应补明确的适用性审查和重选/取消入口，不能将旧失败改写成学习或通过延长预算代替解决。证据目录tmp/learning-evidence-v4-qualification-2026-10-29-r41/：qualification.json、controlled-selected-reference-verification.json、actual-reference-verification-v2.json、actual-input-budget-verification.json、actual-public-cli.log、final-source-verification.json及原始工程/真实任务记录。


## 2026-10-29 r42：未激活资料、显式审查与真实容量失败

在既有crate内新增bounded-learning-context-v7（保留window28）。显式--learning-reference-review需既有reference-selection/document/evidence/context/recovery和record配置，完整参数上限16，旧模式各自边界不变。新模式保留完整小文档和大文档为待审查来源，不因完整取回自动进入Candidate；当前工具始终保留cancel_task选项。LearningReferenceReview封闭字段包含原LearningResearchRead选择、每项最多512 UTF-8字节的quoted_text/movement_idea/body_adaptation。适配器重新打开完整来源及任务pin，先收费再IO，Worker独立验证原查询/期限和字面引文，存储原模型声明及semantic_relevance_verified=false；错误引文不退款、不激活Reference。旧v6未审查选择不能绕过v7，v6也不接受v7工具。完整小文档进入Worker的字节覆盖标记按真实范围计算，不等于模型理解。没有新crate、供应商依赖、依赖边或控制等待。

原4KiB参考片段、64KiB来源、8k输入、模型/查询/搜索/试演限额及原期限保持。资料范围、完整内容摘要、片段digest和独立selection_id分别校验；模型无设备句柄或执行权限。公开SDK重开核对原预约、完整源/pin、原owner回执及随后准入输入，缺失或篡改仍拒绝。受控模型六轮60k：错误引文付费拒绝，另一次付费正确审查后，实际Worker完成参考关联候选、隔离试演和正式执行；六份原Episode以保存的精确程序独立重开。另核验小来源不自动激活、原位取消，以及完整小来源显式审查。以上是受控模型/来源的行为证据，不是真实模型自主学习。

冻结966编译输入、1409全部输入；构建、examples、schema、fmt、check、严格clippy、架构及完整61组测试通过：2,623通过，0失败/忽略。四份精确入口程序在后续取证前保存。当前只读入口核验原r41失败任务，保留全部3,756份文件不变，不改写旧结果。

仅一次真实DeepSeek任务：13.268292s、Supervisor exit2/Capacity，无超时、无注入故障。7份request/response/accepted decision/accepted feedback，原记录预约70k，实际estimated input依次2596/3445/4182/5109/5438/6972/7874。工具依次read_context、discover_capabilities、read_memory、read_context、search_references、read_context、read_research_document。搜索保持Reference阶段、reference_retained=false，真实模型读取第5次来源获取中的candidate1：25,005-byte完整dancingstickfigures README，原pin/handle/摘要不变；原查询ordinal6，确切范围[512,1536)，1,024 bytes、未到末尾。该片段包含设置/运行说明及演化算法介绍，不执行其中命令，不据此认定运动教学适用性。

最后read反馈已记录/准入，但没有attempt-07-request；这1,024字节读取回执没有随后准入模型输入。此前搜索预览已经进入模型，不能把预览送达和新付费读取回执送达混为一谈。公开SDK泛历史核验通过7/7/70k，使用完整原查询+pin+原文的整批研究读取核验仍为Binding；携带原独立context-robot 77的当前只读CLI同样严格拒绝。没有review_research_reference、没有Reference激活、候选/试演/运动/正式执行/学习成功均0。真实v7审查提交路径尚未被此次任务实际走到。确切未准入下一输入字节/token和具体增量来源尚未重建，不能以最后准入7874推定确切超额或唯一原因。下一步基于原记录重建v7输入、审查同源正文/目录的重复表示及工具说明，保持原8k、原来源、期限和预算，不追加调用覆盖失败。

独立取证脚本的初版遗漏Rust trait import而编译拒绝；下一版误排除了实际Context .pb档案；再下一版CLI缺少独立context-robot而提前拒绝。原脚本、编译/CLI日志和修复说明均保留，另名v4核验通过；未改生产代码、来源或追加API。模型55份文件、原Worker16份文件及完整副本保持。完整愿景、真实参考驱动创作/修订/正式执行/跨任务经验效果、视频/训练/更多身体/实机仍未完成。

证据：tmp/learning-evidence-v4-qualification-2026-10-29-r42/qualification.json、controlled-reference-review-verification.json、actual-reference-review-verification.json、actual-original-inventories.json、original-r41-verification.json、actual-audit-repairs.json、acceptance.json和final-source-verification.json。


## 2026-10-29 r43：精确重建 r42 Capacity 与 v29 付费来源目录

保留r42全部3,690份文件，原七轮request/response/accepted decision/accepted feedback与fixture逐项绑定。纯表示重建七份原输入分别10,381/13,779/16,727/20,434/21,751/27,883/31,494 bytes，逐字匹配；未准入下一输入35,654 bytes / 8,914 estimated tokens，原限额8,000，没有新预约/API或恢复原任务。泛历史SDK核验仍7/7/70k；原最后付费读取无下一接收，当前SDK和保存的只读CLI继续严格Binding。不能把原失败改写为完成。

新HistoryMode::LearningReviewedSources与窗口29仅用于新bounded-learning-context-v7；新根声明v29，旧v7/v28根仍按原v28算法重放，其他模式不得使用v29。既有window模块内增加普通实现/测试/fixture，无新crate、目录、依赖、协议或控制路径。完整搜索首次送达不变；只有已送达后、同任务后续付费read_research_document成功、原选择与候选的metadata/handle/source_attempt/candidate_index/pin逐项一致，才将历史search中的诊断/预览转成paid-review-source-owners-v1目录。目录保留全部原文metadata、原获取时间、来源URL/长度/完整摘要、候选索引和pin、原preview和完整回执摘要、历史status及获取失败kind/stage/时间。完整原搜索、诊断、预览和私有文档仍在原journal；新目录不表示认证、理解、Reference激活或当前权限。未知字段、错误身份、跨任务、错误预览边界、正向权限或来源不匹配时不精简。

当前付费读取的确切文字、范围、原收费查询和期限不变。来源目录和工具说明明确选择器来自原research_review.candidate_previews或该目录；原静态描述不再误称v7来源只在rejected_source_inspection，原模式描述保持。新search说明区分64KiB完整私有来源与未激活参考，不再误称v7只能保留4KiB。工具名称、schema、eligibility、调用/预约/查询/搜索/试演上限、4KiB参考片段、原8k输入和期限均不变。新根及每份模型输入的工具描述/当前offer摘要都从原记录重建，篡改拒绝；引文审查仍只证明字面成员关系，不证明适用性。

相同旧输入在新受控视图中31,612 bytes / 7,903 estimated tokens；原当前1,024-byte正文和原任务首两消息逐字不变。独立检查两份完整私有文档、每份pin/preview/metadata/摘要，以及可逆收费回执与所有原字节；这是未准入离线表示证据，没有新预约/模型理解或学习。5项新增行为测试覆盖原七轮重建、当前正文不变、冷重建/改描述拒绝、首次搜索不精简、未知/跨任务/错误来源保留。早期针对检查暴露新模式未进入offer描述分支、v29未加入next-message匹配、测试误调用不可Clone的BrainRecord，以及函数规模/布尔表达式lint；均在冻结前修正，原失败日志保留。没有放宽校验或屏蔽lint。

冻结969编译输入、1412全输入；七工程检查、架构/schema及61组完整测试全部通过：2,628通过，0失败/忽略。保存四份精确入口程序；受控审查拒绝后另一次收费正确审查、候选、实际Worker隔离试演与正式执行，以及六份原Episode的独立冷重开继续通过。该受控模型/来源成功不代替真实模型自主学习。

仅一次真实DeepSeek任务：61.331236s、Supervisor exit2，明确original model budget exhausted before verified dance completion；无Capacity、无超时、无注入故障。24份request/response/accepted decision/accepted feedback、原记录预约240k，最高estimated input7,746。原模型上限24次，不能因250k预约额度尚有余量而增加调用。模型自主搜索两次，三份完整来源保留：16,226-byte bg3dnd README、16,162-byte mocapr README、2,826-byte sesame-robot-micro README；完整来源不认证动作教学适用性。

真实窗口29目录确实进入原请求7和10–23（零基序号），此次走到了新的表示路径；不据此声称一切容量场景均已解决。原15次有效付费读取均返回available=true，100ms原期限保持；14份完整投影回执经原文/pin及逆变换逐字核对进入随后准入模型输入。mocapr付费文字仅[512,1024)共512 bytes；sesame-robot-micro在随后已准入输入中累计覆盖完整[0,2826)，但覆盖是字节事实，不是理解、适用性或参考激活。第14轮原read提案带不匹配来源选择和全零pin，被proposal_rejected/executed=false，未产生Worker读取预约；核验器不替换或修正参数。随后模型仍反复读取已覆盖范围，未用剩余第三次搜索，也未提交review_research_reference或cancel_task。

最后原读取[0,640)已记录反馈，却没有attempt-24-request，故整批research-read delivery以完整15份原查询+pin+完整文档调用公开SDK仍Binding；携带原独立context-robot 77的当前只读CLI同样拒绝。不能删掉最后读取凑全绿，也不能因整批拒绝而否认此前14份已送达。原Worker33份文件及副本、模型174份文件、旧r42全部原件保持。Reference激活/审查/候选/试演/运动/正式执行/学习成功均0；没有第二次模型任务。

下一步应从原24轮进一步核对有界窗口对已读资料的保留、合并范围/下一未覆盖字节、完整覆盖后的明确决策，以及资料不适用时的重选/取消。不能由字节覆盖推定模型理解，也不能将重复读取归因于未经证明的单一原因。保持原调用/输入/查询预算、期限、来源与失败，推进真实参考驱动创作、试演反馈修订、正式验收和跨任务经验效果。视频、训练、更多身体、实机和完整愿景仍未完成。

证据：tmp/learning-evidence-v4-qualification-2026-10-29-r43/qualification.json、original-r42-capacity.json、review-catalog-verification.json、controlled-reference-review-verification.json、original-r42-verification.json、actual-reference-review-verification.json、actual-original-inventories.json、acceptance.json和final-source-verification.json。


## 2026-10-29 r44：原文保留、合并范围与报告用量拒绝

原r43任务曾送达一份2,826-byte资料全文，随后仍重复读取。旧窗口只留下最近一次读取的文字及未合并范围。新v7根声明window30，既有window1–29及旧v7根按其原算法重放，不改原Task/User消息、来源时间、期限、预算或权限。既有model/window内增加普通实现、精确快照codec、行为测试和原记录fixture，无新crate、目录、依赖或控制路径。

读取进度从原search预览、原scope/pin/handle/metadata、原收费查询和字节片段推导，最多6份来源，每份最多64KiB缓冲、最多原24轮；有界工作均在非控制模型线程。重叠字节冲突、外来scope、错误摘要、未知结构或缺口不被解释为完整。合并当前可用范围和已有随后接纳响应的范围，明确next_uncovered_offset。最近检查来源只保留最多4096字节、包含当前窗口的连续UTF-8原文；大文档可完整覆盖而只保留部分文字，二者分别表达。整体字节完整时验证原完整摘要，不赋予语义理解、认证、Reference激活、freshness或执行权限。

当前付费读取的常量envelope、重复metadata和重复文字可表示为exact-paid-document-window-v1，并由目录/原文位置精确恢复；完整selected摘要、原收费回执、原时间、原选择及status保留。公开冷核验先重建整个闭合输入，再核对精确当前读取，修改正文/metadata或插入正向权限字段仍拒绝。无read_evidence当前offer时省略其空读取提示，保留原Context状态事实；原工具名称/schema/选择仍保持。重复纠错schema仅在完整已知形状匹配时转为原期望名称和原结果摘要，作用域明确为原请求，完整schema留journal，当前native schema保持，不制造执行或退款。未知形状保持原件。工具说明提醒根据合并范围决定阅读、审查、重选或取消，不强迫任何选择。

新7项测试覆盖原24轮重建与25份新表示、缺口和此前送达范围、字节冲突和完整摘要、UTF-8上限及早期重读不下溢、纠错schema作用域、快照逆变换/篡改拒绝、实际Worker三次收费读取与完整文字保持/取消。公开SDK对最后受控生命周期独立确认6次接纳、60k预约、3份读取均进入随后接纳输入，原source/pin缺失或更改拒绝；无动作，无真实HTTP模型。既有审查/候选/隔离试演/正式执行受控模型检查及六份原Episode重开继续通过。

旧r43全部原请求逐字重建，新25份受控视图最高7,749 estimated tokens，原上限8,000。原2,826字节正文在完整可用后持续逐字保留。原15份收费回执在新视图可无损恢复，包括最后未准入尾部的纯表示检查；这不是恢复旧任务、补发旧请求或原整批delivery成功。独立核对原完整文档/pin/摘要与所有片段。早期表示超出原8k检查已保留失败，随后减少重复说明和重复schema，未扩大预算、截断当前文字或删改来源。修复了大段UTF-8早期重读的边界风险，并由测试覆盖。Clippy转换和测试函数规模问题在冻结前修正，无生产lint豁免。

冻结973编译输入、1416全输入；七工程检查、架构/schema及61组完整测试全部通过：2,635通过、0失败/忽略。四份精确入口程序在后续取证前保存，生产代码之后保持不变。旧r43仍24次调用耗尽、无审查/候选/动作；当前SDK和只读CLI继续对其最后读取无随后接纳响应返回Binding，未改写旧失败。

仅一次真实DeepSeek任务：20.525859s，Supervisor exit2/Capacity；无超时、无注入、无第二次模型任务。10份request/response、100k记录预约，前9份Decision/ToolResultDecision接纳，第10份Decision明确accepted=false/rejection=capacity，无其工具回执。最高normalized估算输入7,910，最后request31,638 bytes；最后模型报告input8,287、output335，超过原max_reported_input_tokens=8,000。BrainConversation::accept_at在接纳提案前检查该报告用量，原限额保持。此为响应报告用量拒绝，不是尚未构造或未发送下一请求的本地估算拒绝；不能混为同一种Capacity或修改报告用量以绕过检查。

本次保存完整16,226-byte bg3dnd README。实际收费读取依次[512,1536)、[1536,2560)、[2560,3584)，各1024 bytes，无重复读取；加原预览在新输入保留[0,3584)的确切原文，尚未覆盖全文。三份结果分别出现在原第8/9/10次请求中并返回模型响应；仅前两份的随后响应被接纳，第三份随后响应被报告用量上限拒绝。因此公开SDK以完整3份原查询/pin/原文检查仍Binding，当前只读CLI同样严格拒绝；不能说第三份结果没有进入请求/没有返回模型响应，也不能将整批说成送达通过。

原第10次响应首次返回review_research_reference：原selection为candidate0/source_attempt5、offset2560/maximum_bytes1024；quoted_text为游戏README的Common Actions列表，模型解释为底座侧移/返回等动作想法。原引文129字节，确切在完整源offset1549，即前一已读窗口[1536,2560)内，不在提案所选[2560,3584)内。body_adaptation224字节、movement_idea221字节均在形状上限内，但本次提案在报告用量检查处被拒绝，尚未经过真正的选择/引文接纳。没有reference-query或reference-retain原预约，不能把离线引文检查写成运行时已发生的引用拒绝。原资料是游戏规则/动作名，动作教学语义适用性仍未证明，不以文字中的Dodge/Topple就认定已学会舞蹈。

原model70份文件、Worker18份文件及完整副本保持。Reference激活、候选、试演、运动、正式执行、学习成功均0。取证脚本初版错误假定引文属于所选窗口而断言失败；原脚本/pin/日志保留，另名v2改为核验并报告真实不匹配，没有修正提案、原文或追加模型调用。下一步同时处理估算与报告用量的余量、精确可复制的保留文字审查选择参数，以及真正的资料适用性决策；保持原8k/24次预算、原来源、期限、安全链和失败。真实参考驱动创作/修订/正式执行、经验效果、视频/训练/更多身体/实机与完整愿景仍未完成。

证据：tmp/learning-evidence-v4-qualification-2026-10-29-r44/qualification.json、document-progress-verification.json、public-sdk-verification.json、controlled-reference-review-verification.json、actual-document-progress-verification.json、actual-audit-repair.json、actual-original-inventories.json、acceptance.json和final-source-verification.json。


## 2026-10-29 r45：原引文窗口问题的精确参数与报告余量边界

从原r44十份请求逐字重建，保留原10份响应、第10份accepted=false/capacity、原报告input8,287/output335及最后无工具回执。原quoted_text在完整源offset1549，而原选择[2560,3584)不含该引文；没有修正原提案、扩大8k额度或恢复原任务。新独立任务的保留片段[0,3584)确实包含它，假设性选择校验仅证明字面成员关系，不是原任务已审查或学习。新增测试用原报告值复现接纳前Capacity，拒绝后无pending提案或消息推进。

新HistoryMode::LearningReviewArguments/window31仅供新bounded-learning-context-v7根。历史window1–30按原算法重放；v5/v6等模式不能声称v31。既有window模块内新增普通实现、测试与原记录fixture，无新crate、目录、依赖边、协议、权限或设备路径。继承v30原文/范围/快照，当前offer仅在提供review工具且已有有效原来源、scope、pin和收费读取时，生成完整原生retained_reference_selection六字段，覆盖当前精确UTF-8保留范围（不超过原4096 bytes）。模型可将其复制到review参数的selection，再自行提供literal quoted_text、movement_idea和body_adaptation；该提示不发调用、不收费、不激活Reference、不刷新来源时间、不认证适用性或赋权。未提供review、最新回执损坏/摘要不匹配或没有有效资料时不发布模板；损坏回执不会被解释为可用来源，保留文字也不宣称当前可读或已获权限。篡改模板并重算offer摘要仍被原消息重建拒绝。

Supervisor新v7指导精简重复叙述，保留原完整任务和用户文字、Context要求、来源不可信/未激活、原预算/期限/两次纠错、取消边界、身体坐标/单位/两非零目标/零终态/持续时间，以及试演—修订—正式执行边界。任务和用户字节不变；原上下文4,932 bytes，新3,166。生产指导输出与模型侧fixture逐字核对；同源未准入新表示30,183 bytes/7,547 estimated tokens，原估算与报告上限均8,000，output上限2,000，工具schema、选择与generation/provider options不变。估算不是tokenizer；此检查不能保证实际服务报告不会超限。

新增4项行为测试覆盖原十份请求重建、精确模板/原错误与假设正确选择、原报告接纳前拒绝、未提供工具/坏来源不发布以及重算摘要的篡改拒绝、生产指导原文与约束一致性。冻结976编译输入、1419全部输入；七工程检查、架构/schema与完整61组测试通过：2,639通过、0失败/忽略。四份精确入口程序保存。当前SDK对受控实际Worker三次收费读取及随后接纳输入、既有审查/候选/隔离试演/正式执行和六Episode独立重开继续通过；这些受控成功不证明真实自主学习。当前SDK和只读CLI对原r44仍维持9份接纳/100k记录预约及最后读取缺乏随后接纳的Binding，原3,806份文件不变。

仅一次真实DeepSeek任务：24.479241s、Supervisor exit2，明确original learning task cancelled without a completion claim；无注入故障、无外层超时、无第二次模型任务。12份request/response/accepted decision/accepted feedback，120k记录预约；最高estimated input5,472、reported input5,356。模型三次自主搜索的query原样保留：stopped-motion-v1 planar dance movement reference in:readme；planar dance movement sequence steps in:readme；planar dance movement sequence steps size:<200 in:readme。第一项把Memory标识加入public搜索，返回NoEligibleRepository（原页reported_total_count0）；不能推定全球无资料。

第二/三项返回NoRetainableReadme，原有限候选的README HTTP响应declared_bytes分别[512000,136301]、[136301,219300]，均超过原65536响应界限，未完整drain、无正文摘要或可保留文档。这些是HTTP响应声明长度，不等于已解码README正文长度；size:<200是仓库KB条件，不保证README/响应大小。没有截断前缀充当完整来源。三次reference_retained=false、无preview/私有文档，Phase保持Reference。未调用read_research_document或review_research_reference，当前offer也未发布新模板；不能据此声称真实模板或近8k报告余量已验证。

第6次原Context调用Worker health为Prepared，但caller_observed_roundtrip190,027,083ns超过原100,000,000ns，监督端记录OriginalRoundtripExpired并拒绝Prepared来源送达。没有注入延迟，具体耗时阶段/原因未证明。模型第7次以原预算中新收费Context获取恢复，旧来源/期限/额度未刷新；拒绝与恢复均进入随后接纳输入。原查询与壁钟证据分开，不将Caller拒绝说成Worker未准备数据。三搜索耗尽且无来源后模型选择cancel_task，原stopped=true/task_completed=false；不是候选、试演、正式完成或学习。

当前公开SDK与只读CLI独立核对12/12/120k历史，6次Context结果（含caller拒绝）及1次直接Memory、0份证据/文档读取和0次参考选择的来源关联。模型84份原文件、Worker24份文件与副本保持。候选、试演、舞蹈运动、正式执行、学习成功均0。新模板与余量的真实成功仍待有资料的任务验证。下一步审查搜索词与Memory/身体限制的分离、有限候选的资料可用性反馈及模型查询决策，在原查询/搜索/调用/大小/期限界限内继续实际来源审查、动作创作、试演修订、正式执行与经验效果。不得靠自动改写查询、加预算、放大文档限制或重试到成功覆盖此次取消。视频/训练/更多身体/实机及完整愿景仍未完成。

证据：tmp/learning-evidence-v4-qualification-2026-10-29-r45/qualification.json、review-arguments-verification.json、public-sdk-verification.json、controlled-reference-review-verification.json、actual-review-arguments-verification.json、actual-original-inventories.json、acceptance.json和final-source-verification.json。


### 2026-10-29 r46：原始观察驱动的搜索决策 v32

新v7根使用window32，旧1–31窗口保持。仅当前提供search_references时，给出原Memory请求、原公共查询、精确子串关系及有限页面/候选结果的可重建决策数据；这些是提示，不自动改写、重试、挑选仓库或增加权限。未知/畸形最新结果不回退到更早失败，未知声明字节保持未知；已有候选资料时提示检查、阅读和审查，不把旧4KiB失败当成没有资料。原8k输入、搜索/调用/期限及控制安全路径不变，无新crate或依赖。旧r45十二轮逐字重建，受控新视图最高5,680估算tokens，未恢复原任务。

七工程检查、架构/schema及2,643项测试通过；公开SDK核对三次受控收费读取、受控审查及六Episode冷重开通过。一次真实DeepSeek任务17.962518s、11次接纳/110k记录预约、最高估算5,550/报告5,397；三次搜索均零条，随后取消，无资料/审查/候选/试演/动作。虽已送达新提示，查询仍混入缩短的历史词和身体约束，不能宣称搜索策略改善、真实模板路径、近8k报告余量或学习成功。下一步处理搜索词与实际检索字段选择，再验真参考驱动创作/试演/修订/正式执行及跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r46及tmp/learning-evidence-v4-qualification-2026-10-29-r46/acceptance.json。

独立证据与边界：

- 固定编译输入979份、完整快照1,422份；qualification.json、architecture-result.json与test-summary.json记录七检查、架构/schema和2,643 tests/61 groups，0失败/忽略。prequalification-clippy.log保留初次格式规范拒绝，修正后prequalification-clippy-v2.log通过；冻结后的生产输入未再修改。review-arguments-verification.log保留检查早于指导fixture生成的FileNotFoundError，原程序不变，fixture生成后的v2日志通过。
- research-decision-verification.json逐文件比较旧r45原任务、12组请求/响应/决策/回执，并独立重算12个受控新输入；原generation、tool_choice、provider_options、schema与头两条消息不变，未调用服务/预约。单元测试覆盖畸形最新诊断不回退、未知长度不改成0、重封摘要仍拒绝修改决策、已有资料不强制重新搜索。v32每次由原始反馈重建当前提示与摘要，旧根保持原算法。
- review-arguments-verification.json继续核对旧r44的8,287报告超限拒绝与引文窗口错误；受控表示7,547估算并非真实报告余量证明。public-sdk-verification.json验证当前三次收费资料读取及旧r45原取消历史；旧r45只读CLI exit0核对6 Context/1 Memory/0资料读取。controlled-reference-review-verification.json核对真实Worker受控审查、候选、隔离试演与正式执行，6份Episode逐份冷重开；受控模型/fixture不能算真实AI学习。
- actual-research-decision-verification.json：真实任务11请求/响应/接纳决策/接纳回执，110k记录预约。原查询依次为stopped-motion planar dance choreography、planar dance choreography、planar dance choreography movement。三页均HTTP200、reported_total_count/returned_items/eligible_public_candidates皆0，无README请求和资料保留。只读SDK与CLI核对11/11历史、5 Context和1 Memory，0资料读取/参考选择；0 caller拒绝、0超时/Capacity，终态stationary/stopped true、task_completed false。第4/6/8次原输入均含新的决策数据，但它只记录精确字符串关系，不声称识别语义近似的历史词；短历史词和planar约束仍被模型带入查询，检索改善未证实。本检查不追加模型调用。
- GitHub字段语义依据官方文档：https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories 及 https://docs.github.com/en/rest/search/search?apiVersion=2022-11-28#search-repositories 。当前后端原样发送q，不设sort；默认匹配字段name/description/topics，in:readme可换字段，size以仓库KB计而非README字节。此事实仅指导模型自行决策，不构成来源适用性或执行授权。
- actual-original-inventories.json固定实际模型77文件、原Worker21文件及其独立副本；保留旧r45整个3,770文件清单、旧失败和全部当前日志。最终摘要在final-source-verification.json；学习、近限报告余量、真实审查/执行、跨任务效果和完整愿景均不标完成。

最终封存初版的密钥形状规则把task-文件名内部的sk-子串误判，未生成通过摘要；原helper与pin保留。seal-checkpoint-v2.py增加独立前缀边界后复核，结果以最终摘要为准；未修改生产输入、模型或Worker证据。


### 2026-10-29 r47：原查询字段与关键词交集 v33

新v7根使用window33，旧1–32窗口保持原算法。仅当前提供search_references、最新诊断可识别且没有待检查候选资料时，给出最多三次原搜索的字段和简单关键词交集关系。仅识别ASCII字母数字及明确in:readme/in:name,description选择；引号、连字符、布尔操作、其他限定符和非ASCII文本保持opaque，既不拒绝也不改写原查询。只有原报告total_count=0、incomplete_results=false且HTTP200完整取回的页面支持零结果比较；字段相同并增加正向词的严格扩展标出原尝试号，不据此断言当前网络或全球无资料。无自动重试、新工具、预算、权限、crate或依赖边。

七工程检查、架构/schema及2,648项测试/61组通过。旧r46十一轮逐字重建，受控新视图最高5,801估算tokens。独立SDK核对受控收费读取/审查和六份试演/正式Episode冷重开通过。一次真实DeepSeek任务28.207959s，12请求/响应、11接纳决策/回执、120k记录预约。第三次查询dance choreography in:readme取回两份完整候选README（7,266与5,835 bytes），首份读取4,096 bytes；下一请求估算7,725但供应商报告8,166，超过原8,000，响应拒绝，所提第二次读取未执行。该原文进入下一请求但无随后接纳响应，整批delivery仍严格Binding；无审查、候选或动作。资料取回不证明适用性、理解或学习。下一步解决原文阅读后的报告输入余量，再验证精确审查、创作/试演/修订/正式执行与跨任务效果；视频、训练、多身体与实机仍在完整目标内。完整愿景未完成。见模型投影审计r47及tmp/learning-evidence-v4-qualification-2026-10-29-r47/acceptance.json。

独立证据与失败保留：

- 固定编译输入982份、完整快照1,425份。qualification.json、test-summary.json、architecture-result.json记录全部七工程检查、13 crate架构/schema和2,648测试通过。初次定向测试暴露测试可见性错误；第二版捕获连字符被错误识别为简单词，修正后5项定向测试及scope-clippy-v2.log通过。旧失败日志均保留，冻结后不改生产输入。
- search-scope-verification.json逐字比较旧r46十一轮原任务/请求/响应/决策/回执，独立重算全部新输入预算。原schema、generation、tool_choice、provider_options和头两条消息不变。原第三次planar dance choreography movement是同字段第二次零结果查询的严格词集扩展；这是词面关系，不认证后续结果。首次独立检查早于全量测试刷新fixture，读取到旧预检文件缺少新字段，被拒绝；search-scope-verification-v2.log在全量fixture刷新后通过，未修改旧原件。另有重新封摘要仍拒绝捏造比较、不完整页面不支持零结果断言和未知语法opaque的测试。
- 官方接口对多关键词的说明见 https://docs.github.com/en/rest/search/search?apiVersion=2022-11-28 （查询例说明同时含两个词）；字段范围见 https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories 。后端仍原样发送q，同一GitHub端点、单页两候选及原响应上限；没有使用聊天搜索作为生产服务。提示让模型自己选择题词和字段，不提供硬编码仓库或动作答案。
- actual-search-scope-verification.json核对实际原查询：dance reference planar motion in:readme（两候选HTTP声明512,000/353,887，均超响应限）；dance planar motion（原页零条）；dance choreography in:readme（完整保留两份候选）。两份原README来自Bailando和vision-demos；完整文件/pin/摘要/原URL/字节数独立一致，但它们是研究软件说明，不以标题认证动作教程或适用性。非隔离实验，不能据此因果认定新提示改善搜索质量。
- 原第10号零起始调用实际收费读取首候选[512,4608)的4,096 bytes。其确切文字在第11号输入的read_coverage/retained_text中，原精确selection也提供于当前offer；返回的第二次读取提案选择[4608,7266)，但报告输入8,166>8,000在owner调用前拒绝，无第二次研究读取预约/回执。最高原估算7,725、最高报告8,166。无超时、取消或追加任务；结束为CallerFailed/Capacity。SDK核对11接纳决策、11回执、120k预约；付费读取因无随后接纳响应，verify_learning_research_document_results与只读CLI保持Binding，不能称为完整消费或真实选择模板使用成功。
- 初版独立核验错误地在JSON转义后的整体字符串里找未转义原文，断言失败；verify-actual-search-scope-v2.py改为解析原输入的read_coverage/retained_text再逐字核对，通过。原helper、日志、SDK核验和只读CLI拒绝均保留；无生产修改或重跑模型。actual-original-inventories.json固定模型86文件、Worker22文件及独立副本，旧r46整个3,771文件保持；终态/程序/源快照封存见final-source-verification.json。
- 公开SDK受控三次资料读取和受控审查/六Episode继续通过；真实任务0审查/候选/试演/动作，语义理解、学习、报告余量和完整愿景均未完成。下一步必须解决具体输入表示与真实报告开销，保持原8k和其它预算，不能抬限或追加调用覆盖失败。


### 2026-10-29 r48：完整原文独立消息 v34

新v7根使用window34，旧1–33窗口保持原算法。实际收费资料读取形成有效阅读进度后，把保留片段的全部确切UTF-8字节放入独立的有界User资料消息（最多4,096 bytes）；frame以明确索引指向它，仍标记历史/不可信/无执行权限。重复document handle复用原有十六进制字典，slot用原turn定位同一原call_id；恢复后必须通过旧frame摘要及规范重编码逐值核对。原文、记忆、身体能力、时间、来源和原工具schema均保留。消费核验先恢复并移除该资料消息，再执行原核验，避免把资料内的JSON当作另一份上下文。无新工具、权限、crate或依赖，原8k输入及其它限额不变。

七工程检查、架构/schema及2,651项测试/61组通过，受控SDK三次收费读取与六Episode冷重开继续通过。旧r47十二份输入逐字重建，原失败输入的新表示为30,731 bytes/7,683估算tokens（旧30,898/7,725）；8,166报告与原拒绝保持，离线变化不证明真实报告余量。一次真实DeepSeek任务29.236008s、12请求/响应、11接纳决策/回执、120k记录预约，取回四份完整候选；实际读取vision-demos的4,096 bytes进入独立消息。下一响应报告8,139>8,000，读取提案拒绝、无第二次读取执行；SDK/只读CLI整批delivery仍Binding。无审查/候选/试演/动作，资料适用性与学习未证实。下一步联动有界读取窗口、源文字保留和实际输入余量，保持每次当前读取完整送达及旧拒绝，不抬限或追加调用覆盖失败。创作/修订/正式执行、跨任务效果、视频、训练、多身体与实机仍在完整愿景内；目标未完成。见模型投影审计r48及tmp/learning-evidence-v4-qualification-2026-10-29-r48/acceptance.json。

独立证据与边界：

- 固定编译输入985份、完整快照1,428份；qualification.json、architecture-result.json、test-summary.json记录全部七工程检查、13 crate架构/schema及2,651 tests/61 groups，0失败/忽略。初次slice摘要Sized编译错误、重复attach和字典规范还原拒绝、严格检查函数规模/分号拒绝均保留原日志；修正后定向测试和literal-clippy-v3.log通过，冻结后不改生产输入。
- literal-source-verification.json逐字比较旧r47十二份原请求/响应和已有回执，原末次8,166报告超限拒绝、缺少第二次读取回执均保持。独立恢复slot原call_id、handle字面值、完整源文字和原hex表，与旧frame逐值相同；头两条消息、tools/schema、generation、tool_choice、provider_options保持，未恢复原任务/预约/调用供应商。修改源字节、角色、遗漏消息和slot指针不能通过原来源恢复或闭合历史核验。
- public-sdk-verification.json核对三次当前受控实际Worker收费读取和随后接纳输入，也验证旧r47的一次4,096-byte读取因无随后接纳响应仍严格Binding；旧只读CLI也拒绝。controlled-reference-review-verification.json继续冷核对受控审查、隔离试演与正式执行六份原Episode，不能据此声明真实AI理解或学习。
- actual-literal-source-verification.json：原公共查询依次stopped-motion-v1 in:readme、stopped-motion dance choreography planar motion、dance choreography in:readme。第一和第三查询各完整取回两份候选（velocity 5,132、grbl 7,346、Bailando 7,266、vision-demos 5,835 bytes），第二页零条；均不是仅由项目标题认证的动作教程。实际选择第三次搜索的candidate1，读取[512,4608)共4,096 bytes。确切原文在第11号零起始请求的第3号资料消息中，frame还原对应源pin/元数据；该请求估算7,701、报告8,139，响应按原8,000限额拒绝。其[4608,5835)第二次读取提案1,227 bytes未调度，无新查询预约/回执。
- 公开SDK核对11接纳决策、11确认回执、120k原预约；当前独立文字消息确实出现于原规范化请求，但没有随后接纳响应，故整批研究读取消费仍Binding，非完整模型消费或理解证明。原r47与本次来源、查询和选定候选不同，不能从8,166到8,139因果归功于新表示。报告输入余量问题未解决。没有新审查、参考激活、候选、试演、正式动作、取消或超时；终态CallerFailed/Capacity。
- actual-original-inventories.json固定模型90文件、Worker22文件及独立副本。旧r47整个3,794文件保持，四个原入口程序/保存副本、源快照和核验helper在final-source-verification.json封存。完整愿景与真实学习仍false；下一步应在原限额内协调读取大小和文字保留，不可仅在估算器上抬限或把响应拒绝当作读取成功。


### 2026-10-29 r49：当前读取与保留窗口联动 v35

新v7根使用window35，旧1–34窗口保持原算法。当前研究读取schema/实际接纳/闭合历史校验统一限制每次1,024 bytes；全局协议和旧任务仍可读4,096 bytes。新任务保留最多2,048 bytes连续原文，并要求当前完整读取全部包含在内，不能为省空间截断当前回执；较早文字在原日志和此前送达范围中区分保留。当前审查selection覆盖实际保留片段，审查工具原4KiB上限保持。超大读取提案在派发前变成非执行更正，模型/查询/时间/8k输入等原预算不增加；schema修改后重新封摘要仍不能放宽上限。

七工程检查、架构/schema及2,656项测试/61组通过。独立SDK确认两次受控模型决定中的超大读取没有付费研究查询，真实Worker无读取预约；受控三次合法读取的全部字节分别进入后续接纳输入，当前2,048-byte片段可审查，六Episode继续冷重开。一次真实DeepSeek任务19.547479s、9请求/响应、8接纳决策/回执、90k记录预约。模型按1,024-byte新上限请求，但两次填错source_attempt及pin_sha256，均SourceUnavailable；两次均未获得可用读取片段，保留窗口未实测。下一响应报告8,015>原8,000，第三次读取未派发。无审查/候选/试演/动作，完整愿景与学习未完成。下一步简化模型的来源接口，让可信程序按任务内资源标识解析和校验来源元数据，不再要求模型手动组装来源编号/校验值；保留全部失败和原限额，再验证真实参考驱动创作/修订/正式执行及跨任务效果、视频、训练、多身体和实机。见模型投影审计r49及tmp/learning-evidence-v4-qualification-2026-10-29-r49/acceptance.json。

证据、配置与失败边界：

- 固定编译输入989份、完整快照1,432份。qualification.json、architecture-result.json与test-summary.json记录七工程检查、13 crate架构/schema及2,656 tests/61 groups，0失败/忽略。初次检查暴露Value路径/旧测试参数遗漏；严格检查暴露函数规模、测试模块后项目和文档格式问题；原日志保留，read-budget-clippy-v4.log及最终全量检查通过，冻结后未改生产输入。
- read-budget-verification.json逐字核对旧r48十二轮全部已有记录，构造派发前十一份新视图。原任务/User、生成参数、provider_options、tool_choice及其它工具schema不变；仅研究读取max从当前4KiB收窄到1KiB。原r48已接纳4KiB读取不能套用新规则恢复，原8,139报告拒绝与第二次读取未执行保持。新模型更正显示正确1KiB schema，未静默改写4KiB提案，也未退还预算。
- read-budget-controls-verification.json：公开SDK独立重开超大读取更正/取消的2次接纳决定、20k模型预约，研究读取0；实际Worker证据无research-read文件。受控原2,680-byte完整来源三次读取分别完整送达，当前片段[632,2680)共2,048 bytes，当前whole-text标记false；此前送达范围[0,2048)保留，当前完整回执仍含于片段，UTF-8边界和不可截断当前读取有测试。当前审查选择offset632/maximum2048，审查schema仍4096，故1KiB限制没有误用于审查。公开SDK及六份受控试演/正式Episode独立冷核验通过；受控API/资料不能算真实学习。
- 旧r48独立SDK探针首次超过本地60s程序上限，subprocess已终止并保留public-progress-verification.log；确认无残留进程后，verify-public-progress-v2.py只把离线检查等待上限增至300s，未改任何模型/任务期限或生产源码，随后通过。以public-sdk-verification.json原proof为准，原r48为11接纳/120k预约且1次付费可用读取无随后接纳，SDK和只读CLI保持Binding。新任务无时间预算扩张。
- actual-read-budget-verification.json：唯一实际查询stopped-motion-v1 in:readme，完整保留velocity 5,132 bytes、grbl 7,346 bytes，原搜索model_attempt=5。实际第6/7号零起始读取提案分别声称source_attempt6/7（第三次提案为8），handle匹配候选，但两个pin_sha256也都不等于原pin；都是错误的来源参数，未自动修复或回退。两次原查询均收费且返回SourceUnavailable；最高caller roundtrip17,133,500ns，小于原100ms限额。第三次提案的响应报告8,015>8,000（估算7,702），在执行前拒绝，无第三次读取预约/回执。终态CallerFailed/Capacity，无超时或新调用。
- SDK核对8接纳决定、8确认回执和90k预约；整批研究反馈关联为Binding，错误source锚点与最后缺少接纳响应均不算成功消费。未出现独立原文消息或retained_reference_selection：实际仅验证模型遵守1KiB参数，未验证2KiB保留/输入余量/审查/学习。初版独立审计错误假设pin与原件一致而断言失败；verify-actual-read-budget-v2.py逐项记录pin不匹配、handle匹配和编号错误，原helper/日志保留，无API重跑或生产修补。
- actual-original-inventories.json固定模型65文件、Worker17文件及独立副本，旧r48整个3,794文件保持。所有程序、编译快照、核验helper、当前实际原件及受控拒绝Owner副本封存见final-source-verification.json。下一步应将来源完整性参数留在可信解析边界，由模型选择任务内来源资源；不能降低源锚点校验、猜测编号、抬输入限额或把否定回执称作阅读成功。完整愿景仍active/false。


### 2026-10-29 r50 — task-local source-handle resolution

New v7 tasks use window36. The model selects only `document_handle`, `offset`
and `maximum_bytes` for research reads and review selections. The non-control
model adapter resolves original search attempt, candidate and pin digest from
at most six original task-bound search previews. Unknown handles and extra
private provenance fields are rejected before an owner query. The original
pin/document reopening, typed domain contracts, paid query ledger and owner
checks still apply. This resolution authenticates neither web text nor its
meaning. Original native model responses retain their three fields; derived
historical arguments and source-pair hashes are explicitly marked as a
resolution projection. A missing/refused newest Context does not fall back to
an older source scope. Versions1–35 remain reconstructible.

The original r49 nine model inputs reconstruct exactly, including its invented
source/pin values and8015-token refusal. The new pre-read comparison binds the
selected handle to original search5 and the original pin, without resuming the
old task. Controlled tests bind three1024-byte paid reads to subsequent accepted
inputs, retain2048 exact bytes from a2680-byte source and reject oversized reads
before owner research IO. A separate controlled three-field review is resolved
to the original typed source, checks literal quote membership, and proceeds
through isolated trial and formal simulation; its six original Episodes are
independently reopened. These controlled runs are not real-model learning.

Qualification: 2659 tests in 61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture graph and protocol
schema checks pass. The992 compiled inputs and1435 frozen files, four live and
saved entry programs, previous r48/r49 records and this task's originals are
separately pinned in `tmp/learning-evidence-v4-qualification-2026-10-29-r50/`.

Exactly one new real DeepSeek task ran: 24 model requests,
24 accepted decisions,
240000 recorded reserved tokens,
17 paid research reads and17 available slices;
0 reference-retained outcomes and0 formal-verified outcomes.
The process returned2 after51.976199s
(timeout=False). General closed-history verification passes;
source-read association is recorded as
`{"delivered_available_slices":17,"reads":17,"verified":true}`
and public CLI replay returned0.
The complete real-model outcome, source hashes and all refusals remain in
`actual-source-handles-verification.json`; successful provenance is not a
claim of useful-source understanding, cross-task learning or full completion.

Original1024 read/2048 retained-byte limits,8000 input-token admission,
24 model-call limit and250000 token reservation ceiling remain. No new crate,
dependency edge, video/training backend, body, device authority or physical
hardware acceptance is introduced. The full vision goal remains active.

The r50 real-task diagnosis is narrower than overall task success:17 paid slices
are independently bound to17 subsequent accepted model inputs; the highest
reported input was7072/8000, with no input-capacity refusal. The task consumed
all24 calls/240000 recorded reservations after repeated reads. Its final review
omitted `movement_idea` and `body_adaptation` and added top-level `offset` and
`maximum_bytes`; it was recorded as an unexecuted schema rejection before any
reference-query reservation. Its purported quote was also absent from the
complete original source, while the actual2048-byte current source message
exactly matched the chosen native range. This latter comparison is an offline
diagnosis, not the cause asserted by the original schema gate. No actual
reference activation, candidate, trial or formal execution occurred. The next
work is bounded review-decision/proposal generation from the delivered source,
without repairing the old malformed response or continuing its exhausted task.
The first offline verifier wrongly treated a new Context protobuf as an
Episode; the original Encoding failure is retained. Its v2 selects the six
original trial/formal cue Episodes explicitly and passes; no task was rerun.


### 2026-10-29 r52 — explicit provider strict-tool encoding

New v7 tasks use window37. Inspection of the installed Runifold0.10.1 codec
showed that a strict declaration in the original domain schema did not set a
ToolSpec provider metadata flag; that path encoded function `strict:false`.
New requests explicitly set the selected provider's strict flag. DeepSeek uses
its documented `https://api.deepseek.com/beta/` endpoint; OpenAI retains its
Responses endpoint. The adapter uses the same original provider credential,
HTTPS-only/no-redirect/no-retry transport and task budgets. Missing strict
transport or provider rejection never falls back to non-strict requests.
The provider contract is reconstructed from original roots during closed
history verification; changed endpoint/strict flags or wire schemas are refused.

DeepSeek's strict subset does not support string minLength/maxLength or array
minItems/maxItems. These four keywords are omitted only from its wire-schema
view. The original global/local schemas, typed argument parser, source/pin and
quote checks, candidate bounds, owner safety and budgets remain enforced.
This does not claim the provider enforces omitted bounds, semantic relevance,
source truth or physical success. Provider/schema reference:
[DeepSeek tool calls](https://api-docs.deepseek.com/guides/tool_calls/), observed
2026-10-29. No new crate, vendor dependency, dependency edge or execution
permission was introduced. Versions1–36 retain their original representations.

Controlled native HTTP captures verify `/beta/chat/completions`, strict flags
on every offered function, a200 response and a400 error without lax fallback.
All24 original r50 inputs, seventeen original paid-read outcomes and the final
malformed review remain immutable. Offline reconstruction adds no API call or
reservation and does not repair that proposal. An initial r51 precheck caught
a missing default-selector update: private strict tests passed, but the default
v7 constructor still selected36. Its partial qualification was intentionally
stopped for that verified wiring defect; all four known owned processes were
confirmed terminal. Original partial logs and source are preserved. The r52
production default now selects37, and the tests assert that default directly.

Qualification: 2664 tests/61 groups, zero failed/ignored;
format/check/strict clippy/all-target tests, architecture and schema gates pass.
The995 compiled inputs and1438 frozen files, four entry programs and original
r48–r51 checkpoints are pinned independently in
`tmp/learning-evidence-v4-qualification-2026-10-29-r52/`.

One real DeepSeek task was attempted after qualification: 16
recorded requests, 16 native responses,
16 accepted decisions and
160000 recorded reservations. It produced 8
paid research reads/8 available slices; highest reported input
was7385. Process exit=2,
elapsed=37.269473s, timeout=False.
All normalized requests declare strict Beta encoding. Observed native calls
contain their required top-level fields without extra fields:
`True`
(None means there was no native tool response, not a success).
General public SDK history verification passes; source-read association is
`{"delivered_available_slices":8,"reads":8,"verified":true}`,
reference association is
`{"paid_selections":1,"retained":1,"verified":true}`,
and public CLI replay returns2.
The actual outcome is separate from the controlled HTTP tests; provider
availability, task completion, useful-source understanding and learning are not
inferred from an encoded strict flag. Full-vision completion remains unproven.

The next work follows the actual provider/task outcome: resolve any strict API
compatibility failure or continue bounded useful-source review, creation,
trial/revision/formal simulation and cross-task effects. Video, training,
additional bodies and physical hardware remain separate required work.

The real strict-mode task confirms all16 native responses have the required
fields without extras. Eight paid source slices and one paid quote-bound
reference commitment independently verify. The task then fails before model
request17 is recorded: Candidate-phase `read_evidence` selector construction
tries to decode the relocated/packed literal-source frame without restoring it,
so shared-frame integrity refuses the request. This is a renderer/frontier
failure, not an input-token refusal or completed candidate. Full-context public
CLI replay refuses Binding because the final captured Context has no next
accepted model input; the separate read/reference associations still pass.

A scratch-only source probe exactly reconstructs all16 original requests and
reproduces InvalidResponse. Restoring the literal-source representation before
native selector frame decoding in that isolated copy constructs the next view
at7237 estimated tokens under the original8000 limit. No API, reservation,
Worker, task continuation, policy action or live source change occurred. Original
compiler failures in the diagnostic probe are retained with its later successful
versions. This counterfactual is not a qualified production fix or new execution.
The next implementation is that reversible restoration plus a behavioral
post-review Context-to-Candidate/read_evidence regression.

The committed quotation is an example that loads and plays an external VMD
animation. The actual VMD/video motion was not retrieved by this README-only
research path. Its literal integrity and generic planar adaptation do not prove
learning concrete dance movements. Useful motion evidence and grounded
creation/trial/revision/formal execution remain required, as do cross-task
learning and the rest of the full vision.


### 2026-10-29 r54 — evidence selectors after literal-source restoration

The native Context evidence selector now restores and verifies the reversible
literal-source representation before decoding the shared frame. This fixes the
real r52 transition from a reviewed research reference through a fresh Context
to a Candidate offer containing `read_evidence`. The unchanged source, scope,
SHA, quote, typed argument, actor and safety checks still apply. No profile,
crate, dependency, model budget or execution permission was added. Existing
accepted representations retain their original encodings.

The regression exactly reconstructs r52's16 original model inputs, then builds
the previously refused Candidate/read_evidence/cancel request at7237 estimated
tokens under the original8000 limit. Its native512-byte evidence selection
matches the captured Context's actual reference source index and digest.
Changed source bytes and rehashed forged selector offers are rejected. This is
an offline view test, not resuming r52. A fresh controlled Worker additionally
captures Context after reference commitment, offers all three Candidate choices,
then records isolated trial and formal execution. Eight controlled model
responses/80000 reservations and the six original cue Episodes are independently
reopened; controlled sources and model responses are not actual learning.

Qualification: 2667 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture graph and
protocol schema gates pass. All998 compiled inputs,1441 frozen files and four
live/saved entry programs are separately pinned. Previous r48–r53 archives,
including r51's intentionally stopped check, remain unchanged.

One new real DeepSeek task ran after qualification: 24 recorded
requests, 24 accepted decisions,
240000 recorded reservations,
18 paid research reads. Process exit=2,
elapsed=53.065439s, timeout=False.
The separate public SDK reports source-read association
`{"error":"Binding","verified":false}`
and reference association
`{"paid_selections":0,"retained":0,"verified":true}`;
full-context CLI replay exit=2.
The complete outcome, candidate/trial/formal checks and material limits are in
`tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-strict-tools-diagnosis.json`.

Next: Expose the remaining original budget and a bounded reference-review decision clearly, and investigate repeated requests for source spans already supplied in the current model input. Preserve valid rereads of omitted historical text, source rejection, search and cancellation; never auto-approve source relevance, fabricate movement claims, widen budgets or resume the exhausted task. Then qualify a new implementation before one fresh bounded task.
A literal quote, reference commitment, generated candidate, stopped device or
successful simulation does not by itself prove source understanding, learned
movement, cross-task transfer or the full vision. Video, training, more bodies,
real hardware and other unmet vision requirements remain active work.


Additional r54 limits: the prior r53 full qualification failed one positive
memory-evidence preparation test because its real 141.053418 ms read exceeded
the unchanged 100 ms deadline. That original expiry and failed qualification
are preserved. The test setup now permits at most one new, separately charged
identical query after Expired, with a distinct ID, next ordinal, original limits
and original duration. It neither changes Worker production code nor repairs
an expired result; a second expiry remains a failure.

The real r54 task used all 24 calls, including 18 available reads of candidate0
from search5. Its 512-byte preview and first five paid reads covered the entire
5132-byte document by attempt10. The remaining 13 reads revisited those bytes;
attempt16 exactly repeated attempt15. Maximum reported input was
7492/8000, with no input-capacity refusal.
There were zero reviews, candidates, trials or formal executions. The final
read has no subsequent model request: whole-history source-read association
and full-context CLI replay remain Binding, not successful acceptance.
This real task never reached the post-review branch; that repair is supported
by the preserved r52 regression and the separate controlled Worker flow only.
See `tmp/learning-evidence-v4-qualification-2026-10-29-r54/actual-read-loop-diagnosis.json`.


### 2026-10-29 r55 — bounded current research decisions

The new-task model view is version38. The current research offer now exposes
original document byte coverage, the exact source span retained in this input,
and the original model-call limit, used count and balance at the last owner
receipt. The receipt is historical, not a current allowance or refreshed lease;
unknown evidence stays unknown. A latest Context is checked before using its
original limits. A newer Context usage receipt takes precedence over an older
status receipt. Each current call still costs one original reservation.

The model is told to assess the text already present, review only a useful
literal movement passage with its own idea and body adaptation, or inspect a
different candidate, search movement topics or cancel. Rereading omitted older
bytes remains possible and charged. No model action, quotation, relevance,
new search, movement candidate or completion is automatically supplied. The
unchanged typed parser, pinned-source owner, quote, trial, authority and both
safety gates continue to decide acceptance. This is a non-control projection
within existing crates: no new dependency, actuator access or budget.

A frozen regression exactly reconstructs all24 original r54 provider inputs
under their original version37, then rederives all24 new version38 views under
the same8000 estimated-input limit. Seventeen paid-read decision points check
original coverage, exact retained span and original24-call balance. A forged,
rehashed balance is rejected. The last view still retains an exact substring
of the original5132-byte document. This offline test neither resumes the old
exhausted task nor reserves another call. Version1–37 remain read-only original
encodings. The new default additionally passes the real controlled Worker
reference/Context/Candidate/trial/formal recording and public SDK verification;
its six original simulation cue Episodes are independently reopened. Controlled
sources and model responses do not prove autonomous learning.

Qualification: 2668 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1001 compiled inputs and
1444 frozen inputs, four live/saved entry programs, all helper
sources and old r48–r54 evidence are independently pinned and checked.

Exactly one fresh real DeepSeek task ran: 11 recorded requests,
11 accepted decisions, 110000
reserved tokens and 4 paid source reads. Its process exit
was 2 after 25.466113s, with timeout
False. Recorded positive outcome counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
The independent source-read association reports
`{"delivered_available_slices":4,"reads":4,"verified":true}`; source-review
association reports `{"error":"Binding","verified":false}`.
The full-context public CLI replay exits 2.
These scopes remain separate; a recording or source match is not success.

Actual details and next action:
`tmp/learning-evidence-v4-qualification-2026-10-29-r55/actual-strict-tools-diagnosis.json`.
Next: Implement a versioned reversible representation for exact duplicate review arguments and retained source text, with original frame/source digest validation and tamper tests. Reconstruct all11 r55 inputs and its refused next Context at8117/8000; the scratch lossless representation restores identical original JSON and estimates7348, but is not an accepted production codec. Preserve this failed task and all original limits, then qualify before one fresh real task toward source-grounded candidate trial/revision/formal execution and cross-task effects.
The full vision remains active: useful source-grounded creation, feedback-driven
revision, measured cross-task effects, video, training, more bodies, actual
hardware and other unmet requirements require their own implementation and
acceptance. Finite simulation and tool success do not establish general learning.


The actual r55 run made four consecutive nonoverlapping source reads, then
committed one literal review. Its quoted text is a storyboard prompt example
about standing, spinning and dancing; no measured movement/video payload was
retrieved, and the body adaptation remains model interpretation. All four paid
read deliveries verify independently. The final review has no later accepted
model input: full review association and full-context CLI replay correctly
remain Binding. There is no candidate, trial, formal action or task success.

A pure offline source-copy probe reconstructs all11 original provider inputs
exactly. The next ReadContext representation builds, but the unchanged complete
normalized-request estimate is8117/8000, so no twelfth API request is recorded.
The packed review entry repeats model_review arguments and source text already
present in the same entry/input. A separate scratch JSON experiment references
only these equal copies, restores the identical full original JSON and estimates
7348. This is a lossless counterfactual, not an implemented/accepted codec,
resumed task, allowance extension or model execution. Original source/scope,
quote and frame digests must still be validated by any production implementation.
Both old version37 helper assertion failures and their version38 successors are
retained; the full production qualification passed on unchanged frozen sources.


### 2026-10-30 r58 — reversible exact review duplicates

New tasks use model-view version39. A successful review entry may reference its
own equal proposed arguments instead of repeating model_review. If its selected
reference content exactly equals the retained literal-source message, it may
reference that same message's bytes, length and SHA. The frame records a bounded
list of affected original turns and the original packed-frame digest. Expansion
checks marker fields, original turn uniqueness, entry type, successful reference
receipt, source bytes and digests before restoring the existing literal/shared
frame. Source and authority metadata remain unchanged. Missing equality leaves
the original values literal. This adds no call, permission, source lookup,
dependency, crate, lease, automatic proposal or control-path work.

A frozen regression reconstructs all11 actual r55 inputs exactly under their
original version38. Its previously refused next ReadContext remains8117/8000
under that old codec. Version39 constructs the same decision at7390/8000 and
expands to identical original messages. Independent code restores the complete
old packed frame and verifies its digest and original source bytes. Tampered
source bytes, marker flags, duplicate turns and changed movement descriptions
are refused even after resealing the outer projected-message hash. Version1–38
recordings retain their encodings and limits; the old exhausted/failed task is
not resumed. Earlier r55's7348 estimate was scratch JSON only;7390 is the
qualified production representation including codec metadata.

The new default also runs through a controlled real Worker reference review,
fresh Context, three-choice Candidate offer, isolated trial and formal execution.
The public SDK reopens its8 decisions/80000 original reservations and all6 cue
Episodes. These controlled model/source responses are not actual learning.

Qualification: 2670 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema checks pass. 1004 compiled inputs,
1447 frozen inputs, all4 live/saved entry programs, helper sources
and old r48–r57 archives are independently pinned and verified.

Exactly one new real DeepSeek task ran: 7 recorded requests,
7 accepted decisions, 70000
reserved tokens and 0 paid source reads. Process exit=
2, elapsed=14.014957s, timeout=False.
Recorded positive counters: {"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":0,"reads":0,"verified":true}`.
Independent review association:
`{"paid_selections":0,"retained":0,"verified":true}`.
Full-context public CLI replay exit=0.
These distinct scopes are not interchangeable with task success or learning.

Actual details and material limits:
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/actual-strict-tools-diagnosis.json`.
Next: Expose original bounded search and model-call balances in the current Search/Cancel offer after no retainable document, using a validated typed original Context archive rather than positional JSON counters. Distinguish reported oversized responses from global source absence, clarify existing finite query-recovery choices, preserve the model-selected exact query and cancellation option, and add frozen r58 regression/tamper coverage. Do not resume this cancelled task, widen old budgets, automatically rewrite queries, fabricate source relevance or retry the provider; qualify a meaningful implementation before one fresh task toward grounded candidate/trial/revision/formal execution and cross-task effects.
The full vision remains active. Source-grounded creation, isolated trial and
feedback revision, exact passing-revision formal execution, measured cross-task
effects, video, training, more bodies and actual hardware require their own
implementation and acceptance. A reference, source match, stopped device or
finite simulation does not prove general learning or the whole vision.


The failed r56 whole qualification (two tests) and failed r57 whole qualification
(one test), their exact original caller/Worker source copies and the unchanged
r56 exact-test rechecks remain preserved. Both failures involved positive test
preparation assuming a timely Context delivery. The owner Prepared replies in
r56 completed after47.132959 ms and34.107334 ms, within their original100 ms
query windows; caller delivery was refused. The exact caller elapsed values
were not recorded and are not invented here. These failed whole checks are not
reclassified as passes.

After repeated evidence-mode preparation failure, only the research allowance
test fixture changed. It follows the already-existing evidence retry contract:
keep the expired receipt, reserve one new original model call and query, use a
new Context identity/ordinal and the unchanged100 ms duration, and require a
fresh Ready result. Missing sources, other refusals and a second expiry still
fail. There is no retry loop or production deadline/budget change. All other
1003 compiled inputs match r57; production source is unchanged. The subsequent
r58 complete check and independent evidence checks stand on their own.

This qualified run retained 0 actual test-preparation recovery pairs.
An unobserved branch is not claimed as exercised. Separate controlled caller
clock tests use actual Worker queries to verify one new paid recovery and
cancellation after a second refusal; their controlled timing does not prove
ordinary-host latency. See
`tmp/learning-evidence-v4-qualification-2026-10-29-r58/context-preparation-verification.json`
and `failed-r56-verification.json` in the same directory.


Actual r58 outcome: seven accepted model calls/70000 recorded reservations in
14.014957 seconds, one public search, then cancellation and reported stationary
Stop with task_completed=false. The exact original query was
`planar dance choreography body movement sequence in:readme`. The adapter
reported two HTTP200 candidate responses with declared lengths512000 and379829
bytes, both above its unchanged65536-byte response cap; neither was fully
drained or retained as a source. No document was read or reviewed, and no
candidate, trial or formal movement was produced. One failed finite search does
not establish global absence of useful material, and model internal reasons
for cancellation are not inferred.

A separate cold probe decodes the original versioned Context archive through
its typed protocol API, validates its digest and original declaration, and
finds3 original search admissions with1 used:2 remained at that last Context.
The same receipt reports24 model calls with6 used:18 remained before the final
cancel call. These are historical balances; the task is now cancelled and none
is a current allowance or permission to resume it. Its final offer contained
only search_references/cancel_task; the review-gated research_choice overlay
was absent. Raw sizes/outcomes and query guidance were present, but no explicit
remaining-search balance was visible there. The public SDK and full-context CLI
verify the complete cancelled history (CLI exit0), not task success.

The real run therefore did not exercise successful-review duplicate expansion;
that repair is supported by exact r55 reconstruction and the separately
controlled Worker history. Next work is a versioned current Search/Cancel
balance and finite-recovery view derived from a validated typed archive, with
original failure/scope tests. Keep the exact model-selected query, old budgets
and cancellation outcome; never auto-rewrite, auto-retry or fabricate relevance.
See `actual-research-cancellation-diagnosis.json` and
`actual-original-search-budget-verification.json` in the r58 evidence directory.


### 2026-10-30 r59 — typed original research balances and finite recovery

New tasks use model-view version40. When Search is offered without Review, the
current offer exposes original search/model-call limits, used counts and checked
remainders at the latest valid Reference Context. Context ID, source task/session,
assembly time, archive version and complete original archive SHA accompany them.
The balances remain historical, unauthenticated producer assertions, not current
allowances, observation renewal or permission to resume a cancelled task. Missing,
malformed or newer refused Context produces unknown budget rather than falling
back to an older valid Context or manufacturing healthy zero usage.

The existing protocol archive now supports reopening an exact canonical body
against the whole original archive SHA. It reconstructs the same version1 envelope
and delegates to existing bounded canonical/domain validation; existing encoding
bytes remain unchanged. Capacity, altered digest, noncanonical and invalid usage
are rejected. This adds an API within the existing codec, not a protocol version,
new crate/dependency, producer authentication, source access or execution permit.
The adapter obtains counters from this typed archive rather than interpreting
positional JSON arrays. Existing local safety, scope and owner checks remain.

The new recovery view distinguishes an unsuccessful finite retrieval from global
source absence. It offers model-selected topic/field changes and explains the
existing repository-size qualifier's units/limits while preserving the exact
model-selected query, original budgets and cancellation option. No query rewrite,
retrieval, extra admission or retry runs automatically. Data/model work remains
outside control; Agents/models still own no device or actuator handle.

A frozen regression reconstructs all7 actual r58 model inputs exactly as version39.
Before its final cancellation, the typed original archive reports search3/used1/
remaining2 and model24/used6/remaining18. Version40 exposes these in the previously
missing Search/Cancel view at6596/8000
estimated input tokens. The exact query and old search/cancel schemas remain.
Tampered/rehashed offer balances and queries, changed packet bytes/digest, and a
newer unavailable Context cannot substitute false or stale information. The old
cancelled task is not resumed. A separate cold SDK probe decodes the original
archive, binds its declaration and verifies exact new body restoration. Older
profiles1–39 retain their original representations.

The version40 default also passes the controlled real Worker reference review,
fresh Context, Candidate/read_evidence/cancel offer, isolated trial and formal
execution history. Its8 controlled decisions/80000 reservations and6 original cue
Episodes are independently reopened. Controlled models/sources are not evidence
of actual autonomous learning. Earlier r56/r57 failed qualifications and the r58
qualified test-preparation correction remain unchanged; current Context delivery
and that retry fixture retain their original production limits and implementation.

Qualification: 2675 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1007 compiled inputs,
1450 frozen inputs and4 live/saved entry programs are pinned, as are all
helper sources and original r48–r58 archives (including failed checks).

Exactly one new real DeepSeek task ran: 17 recorded requests,
17 accepted decisions, 170000
recorded reservations and 4 paid source reads. Process
exit=2, elapsed=43.090178s,
timeout=False. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":4,"reads":4,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes are reported separately from task success, source understanding
and learned movement. Details:
`tmp/learning-evidence-v4-qualification-2026-10-30-r59/actual-strict-tools-diagnosis.json`.
Next: Implement a bounded reversible representation of the post-read_evidence candidate frontier, preserving exact evidence bytes, source identity, original task allowances and safety gates. Regress all17 original inputs and the8514/8000 refused frontier offline before a separately qualified fresh task; never resume or retry this exhausted task. Then require grounded candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects.

The full vision remains active: genuinely grounded creation, feedback revision,
exact passing-revision formal execution, measured cross-task effects, video,
training, more bodies, actual hardware and other unmet requirements still need
their own implementation and acceptance. Finite task/tool success is not AGI.


r59 actual frontier supplement: all17 original normalized inputs are exactly
reconstructed by an offline append-only source-copy probe, with zero new model
calls/reservations or execution. The next Candidate/read_evidence/cancel request
constructs successfully but measures34055 normalized bytes and8514 estimated
tokens against the unchanged8000 limit, and is never admitted. The final evidence
read returns512/4213 bytes of Reference JSON beginning with embedded document
text; there is no next accepted input proving delivery. Full-context public CLI
replay remains Binding; independent source-read/review associations pass within
their separate scopes. The quote concerns Rythm.js CSS translateX shake settings;
the proposed mobile-base mapping is model interpretation, not measured movement,
video understanding, training or physical learning. No candidate, trial or formal
execution occurred. Preserve this failed boundary and all original artifacts.
See actual-frontier-capacity-diagnosis.json in the r59 qualification directory.


### 2026-10-30 r60 — lossless evidence pairs and typed reviewed-reference read progress

New tasks use model-view version41. Repeated historical field/value pairs are
represented by at most64 indexed pairs with an explicit format legend. A byte-exact
Reference JSON prefix may refer to the existing bounded literal source message;
UTF-8 boundaries and JSON escaping are preserved. Restoration rejects unknown or
duplicate references, collisions, invalid lengths, altered source text, excess
depth and changed original frame SHA. The resulting historical messages restore
exactly before existing literal/shared-metadata decoding and source checks. This
is reversible model representation, not dropped evidence, payload authorization,
source authentication, current observation, extra budget or physical authority.
Only a representation strictly smaller than its original is retained.

The frozen regression reconstructs all17 original r59 requests exactly as version40.
Its next Candidate/read_evidence/cancel request remains an original refused
8514/8000 input. Version41 admits the corresponding offline view at
7925/8000 estimated tokens with unchanged tools,
task allowances and source selections. An independent decoder restores the exact
original frame, literal JSON prefix and all historical messages against original
r59 files/digests. No old task is resumed and no model call/reservation occurs in
this regression. Capacity remains a real limit, not a guaranteed task headroom.

The earlier read-progress parser only accepted legacy FetchedLearningReference
JSON. A reviewed excerpt instead carries SelectedLearningReference and a typed
LearningReferenceReview inside its retained envelope. Version41 separately checks
those types, exact quote membership, source/document identity, original Context,
manifest, query charges, time bounds and returned UTF-8 range. It then derives the
next native selector from the contiguous returned prefix: the original r59 next
offer advertised offset0 after512 returned bytes; the new offer advertises512.
The original512-byte read and all old offers remain untouched. Complete returned
ranges are not model consumption, understanding, an untruncated external source
or permission. Versions1–40 retain their recorded representations and legacy
progress interpretation. No worker/device/control path, crate, dependency or
protocol version changes.

Qualification: 2680 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1010 compiled and1453 frozen
inputs, four live/saved entry programs, verification sources, original r48–r59
archives and earlier failed qualifications are pinned. Controlled Worker review,
fresh Context, candidate/trial/formal history and six separate original cue
Episodes are independently checked; controlled models are not real learning.

Exactly one new bounded real DeepSeek task: 20 recorded requests,
20 accepted decisions and
200000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
52.258220s. Recorded positive outcome counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 1, "task_completed": 0, "trial_passed": 0}.
Independent read association:
`{"delivered_available_slices":2,"reads":2,"verified":true}`.
Independent review association:
`{"paid_selections":1,"retained":1,"verified":true}`.
Full-context public CLI replay exit=2.
These scopes remain separate from semantic source usefulness, autonomous learning,
model understanding, formal simulation and physical success. Original records,
including failures or missing next-input evidence, remain intact.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r60/actual-strict-tools-diagnosis.json.
Next: Repair the Candidate decision view so original validated reviewed-reference identity, completed returned ranges and distinct artifact/excerpt/source digest roles remain explicit after reading; supply no candidate/query or new allowance. Independently isolate and repair the full Context/evidence SDK and public CLI Binding failure without rewriting old results. Regress the20 original r60 inputs, cancellation and all source/identity substitutions, then separately qualify a fresh bounded task. Continue useful movement grounding, model-created candidate, isolated trial/revision, exact passing-revision formal execution and measured cross-task effects; never resume cancelled r60.

The full vision stays active. Grounded creative motion, real feedback revision,
exact passing-revision formal execution, measurable cross-task effects, video,
training, more bodies, real cameras and physical hardware require their own
implementation and acceptance. A finite task is not an AGI acceptance test.


r60 actual outcome supplement: the one real task ended after20 accepted decisions
and200000 reserved tokens,52.258220s, without timeout. It performed one search,
two pinned source reads, one quoted review, eight available Reference-record reads,
one refused read and explicit cancellation. The8 slices exactly cover3964 bytes,
with original offsets0,512,1024,1536,2048,2560,3072,3584; every next offered native
selector advances correctly and no further native read is listed after complete
coverage. Original bytes, record SHA and all next model inputs are preserved.
This actual branch no longer terminates at the first evidence-capacity boundary.

The source is Bailando README prose about temporal coherence; the triangle/zigzag
mobile-base adaptation is a model interpretation, not measured movement, a new
policy or proof of understanding. After full record coverage the model proposed
a foreign source digest (matching neither the retained record, selected excerpt
nor complete external document digest). The owner returned SourceUnavailable
with no evidence/motion; the model then cancelled. stopped=true, stationary=true,
task_completed=false. Its internal reason and the foreign digest's origin are
not established. No candidate, isolated trial or formal execution occurred.

The selected excerpt identity is literal in input09 and once in a later slice,
but is absent as a literal reference_id in current Candidate offers after full
coverage; source_stage also becomes unknown after the first read. This is an
observed presentation gap, not proof of why the model cancelled. Repair must
preserve independently validated identity and digest roles without manufacturing
candidate cues, query choices, source usefulness, authority or additional budget.

Closed model/source-read/source-review SDK checks pass within their separate
scopes. Full Context/evidence public CLI replay remains Binding. A separate cold
public SDK probe using all4 original Contexts,9 original evidence outcomes and1
Memory outcome also returns Binding. Exact returned-byte/next-selector checks do
not establish that complete delivery/association contract. The failure remains
unresolved and unmodified for the next implementation; this is not full end-to-end
acceptance. Earlier offline helper assumptions about the foreign digest and cancel
schema, and the first standalone probe build failure, remain retained with their
corrected helper versions; none caused a provider retry or changed original data.

See actual-reference-progress-verification.json, actual-reference-identity-diagnosis.json
and actual-context-delivery-verification.json in the r60 qualification directory.


### 2026-10-30 r61 — complete-reply delivery proof and retained Candidate identity

The r60 binding failure is isolated in an append-only frozen-source inspection:
all8 prepared evidence replies are present exactly in their next accepted input,
but the old checker selects an optional compact projection absent from that input.
Bounded source windows intentionally retain complete replies for unsupported
progress formats. The corrected read_evidence delivery check accepts either the
exact original full reply or its exact reversible compact view, with unchanged
source checks, call identity and next-response acceptance. It does not add this
fallback to Context/Memory, accept partial fields, rewrite records or resume tasks.
The diagnostic's raw Context rows are not interpreted as Context API failures:
that public path first derives the distinct Context decision projection.

All146 original r60 model files are byte-exact in the regression fixture. Original
root profile41,20 decisions and200000 historical reserved tokens remain unchanged.
The full public SDK now verifies4 Contexts,9 evidence outcomes,8 available slices
and1 Memory outcome. An independent cold public SDK probe and new qualified public
CLI reopen those same cancelled originals; CLI exit=0.
The old r60 SDK/CLI Binding outcomes remain preserved, and cancellation is still
not success, understanding, new model work or physical execution. Changed content
and foreign call identity continue to fail delivery proof.

New tasks use model-view version42. The current source stage is derived from the
newest checksum/domain-validated historical Context rather than a collapsed
history frame. Candidate offers expose the typed reviewed excerpt's reference_id,
a distinct Context-record SHA, original byte extent and checked returned ranges.
The selected source is parsed through shared closed typed selection/review
validation, including literal quote membership, trust flags and query/retention
bounds. Missing, changed or newer refused Context cannot substitute stale identity.
Returned record coverage is not model understanding, current source access,
complete external-document selection, a renewed allowance or execution authority.
No candidate cues or query are supplied; original tools and schemas are unchanged.
Research-document selector guidance is omitted only from Candidate offers where
those tools are absent; exact native Context selectors remain.

The regression reconstructs all20 original r60 profile41 requests exactly. Each
new profile42 historical message and tool set is unchanged; only current guidance
and its versioned checksums differ. All20 current inputs remain within the original
8000 limit, with maximum7987 estimated
tokens. The older r59 first-evidence frontier also retains identity within the
same bound at7940 estimated tokens. Resealed identity
or artifact-digest substitutions, changed materials and newest refused Context
are rejected or explicitly unknown. Earlier scoped capacity/static-check failures
remain retained. Older1–41 views retain their exact recorded representations.

Qualification: 2685 tests/61 groups, zero failed or ignored;
format, workspace check, strict clippy, all-target tests, architecture metadata
and protocol schema gates pass. 1015 compiled and1458 frozen
inputs, four live/saved entry programs, helpers and original r48–r60 archives are
pinned. Controlled Worker review/candidate/trial/formal and6 separate original cue
Episodes are independently verified. No crate, dependency, protocol version,
worker/device owner, control, authority or safety-path change is introduced.

Exactly one fresh bounded real DeepSeek task: 12 recorded requests,
12 accepted decisions and
120000 recorded reserved tokens. Process exit
2, timeout=False, elapsed
27.779979s. Recorded positive counters:
{"candidate_accepted": 0, "formal_verified": 0, "reference_retained": 0, "task_completed": 0, "trial_passed": 0}.
Independent source-read association:
`{"delivered_available_slices":3,"reads":3,"verified":true}`.
Independent source-review association:
`{"paid_selections":1,"retained":0,"verified":true}`.
Full Context public CLI exit=0.
Actual results and limitations remain separate from source usefulness, model
understanding, learning, trial, formal execution and physical acceptance.
Actual diagnosis: tmp/learning-evidence-v4-qualification-2026-10-30-r61/actual-strict-tools-diagnosis.json.
Next: Implement a bounded current-tool and nonexecuting correction view that fits the original8000 limit after a schema rejection, while preserving complete native arguments, source bytes, feedback and replay. Make exact literal quotation (including Markdown) and the existing512 UTF-8 byte review bounds explicit; do not shorten/normalize a model quote, change a source/query, supply candidate cues, renew budgets or weaken membership. Regress all12 original r61 inputs and the8143-token refused frontier, plus previous Candidate identity/full-delivery controls. Then separately qualify one fresh task toward useful movement-source review, model-created candidate, isolated trial/revision, exact passing-revision formal execution and cross-task effects. Never resume ended r61.

The full embodied-intelligence vision remains active. Source-grounded creative
motion, feedback revision, exact passing-revision formal execution, measured
cross-task effects, video/training, additional bodies, cameras and real hardware
still need their respective implementation and acceptance. A finite success
cannot establish AGI or the complete vision.


r61 actual outcome supplement: the one new real task ended after12 accepted
model decisions/120000 reserved tokens,27.779979s, process exit2 and no timeout.
Three pinned source reads and one paid rejected reference review are independently
associated with their original model inputs. The actual full Context public CLI
now exits0 and verifies4 Contexts,0 Context-evidence reads and1 direct Memory read,
as well as3 research reads and1 unretained review. No retained reference,
candidate, trial, formal execution or learning result occurred. The new Candidate
identity branch is exercised by frozen regressions and controlled Worker history,
but this real task never reached that branch.

The first review's287-byte quote omits Markdown emphasis present in the original
selected source and is not a literal member. A diagnostic Markdown-removal check
matches the phrase, but source/quote bytes were never normalized or replaced;
the owner correctly returns QuotedTextNotInSelectedSource. The cited passage
concerns Evolution Strategies, while the motion adaptation is unexecuted model
interpretation, not measured choreography or a learned policy.

After the required new Context, the model submits another review with647 quoted
UTF-8 bytes against the existing512-byte limit. The tool name IS currently offered;
its parameters are invalid. The local nonexecuting schema correction is retained,
and no corresponding owner review query is dispatched. The generic correction
reason does not establish an unavailable/unknown tool. Other review text remains
within512 bytes. This distinction corrects an earlier live commentary inference.

An append-only frozen-source probe reconstructs all12 original requests exactly,
with no provider calls, reservations or execution. The next request constructs,
but is32570 normalized bytes/8143 estimated tokens against the unchanged8000
limit and is not admitted or sent. Its original rejected arguments and full
expected-tool schema feedback remain intact. This later correction frontier was
not covered by the earlier first-read/Candidate regressions. Source membership,
quote limits, task allowance and refusal outcomes must not be weakened to fit.

Next: keep current-tool/review-correction guidance bounded and explicit about
literal Markdown-inclusive quotation and512 UTF-8 bytes; omit irrelevant tool
hints or use a declared verifiable representation without dropping original
records. Do not auto-shortcut quotes, choose sources/queries, supply candidate
cues or resume this ended task. Require a fresh qualified task for any subsequent
real model attempt, then genuine candidate/trial/revision/formal/transfer evidence.
See actual-review-rejection-verification.json and actual-frontier-diagnosis.json
in the r61 qualification directory.


### 2026-10-30 r62：逐字审阅纠错与新的证据读取容量失败

本轮默认视图为43。非执行的本地参数拒绝仍保存完整原生参数和原始反馈；模型视图中的重复工具约束用原工具名、schema SHA及整帧SHA作可逆引用。仅匹配原始完整约束时压缩，恢复后逐消息核对。当前审阅提示明确逐字保留Markdown与标点、引文/想法/身体改编各为1..512个UTF-8字节。最新本地拒绝也进入纠错提示；不会回退采用更早错误，不会截断或规范化模型引文，不会续期或增加预算。

原r61的88个模型文件及12次原始输入逐一匹配；原下一次输入8143/8000，新视图为7953/8000。完整历史及工具约束准确恢复。篡改工具名、重复回合、重封校验值或伪造字节数均被行为测试拒绝。全工作区61组2688项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；公开SDK、独立命令入口及六段受控仿真Episode离线回放通过。这些是工程及受控证据，不证明真实任务已完成。

固定代码后只运行一次新的真实DeepSeek任务，原24次调用和250000预留上限保持不变。实际21次请求、21次决策和21次反馈，210000预留，49.719428秒，进程退出2且未超时。三次搜索、七次原生资料读取后，序号17的审阅调用保留了2048字节的Bailando README段落，121字节引文逐字匹配；语义相关性仍未验证。资料包含特征提取、指标评估、训练及演示生成说明，不是已提取的动作轨迹、视频理解、训练结果或舞蹈执行证据。

随后序号18的Context包含3924字节的审阅参考记录，序号19、20的调用按0、512偏移各读取512字节证据。下一次输入可构造，但32308规范化字节估算为8077，超过原8000限制，模型调用前拒绝。冻结代码的独立附加诊断逐一重建21次原始输入，未产生新预留或供应商调用，未恢复已结束任务。公开SDK核验21次决策、原始资料读取和审阅关联通过；完整Context公开命令入口退出2并返回Binding拒绝。独立完整SDK及原始解码器诊断显示，序号20的最后证据回执没有后续已接受的请求/响应，不能证明该段已被模型消费；原require_next约束正确拒绝，不补造消费记录或放宽校验。封存助手v1错误预期CLI退出0而失败，原脚本和失败日志保留，v2按实际拒绝事实记录。实际走到了候选阶段的来源身份提示，但没有提交类型化候选、没有试演、正式执行、新动作或学习成果。

证据目录：`tmp/learning-evidence-v4-qualification-2026-10-30-r62/`，含`review-correction-verification.json`、`actual-strict-tools-verification.json`及`actual-evidence-frontier-verification.json`。下一步修复后续证据读取历史的容量，并核对完整任务剩余预算；保留原文、原生参数、来源和失败结果。目标继续为参考驱动的自主候选、隔离试演、反馈修正、准确版本正式执行及跨任务效果；视频、训练、更多身体、相机和实机仍需独立实施与验收。整体愿景保持未完成。


### 2026-10-30 r63：候选调用预算、逐字片段复用与新的容量边界

本轮默认视图为44，新增候选阶段的历史原始调用余额。最新类型化Context与原始调用序列必须一致；异常或失效Context不回退到旧余额，不补足次数。无失败情况下，候选→Context→试演→Context→正式执行至少需要五次调用；提示是历史信息，不授予权限，也不保证试演成功。原r62进入候选时剩五次，额外读取后只剩三次；新提示明确显示这一差额。

历史证据片段仅在与现有原文JSON转义表示的对应字节范围完全相同、原偏移一致时使用可逆引用。记录仍保留完整原生参数、反馈与资料；全帧校验、UTF-8边界、长度/偏移上限、重复字段及篡改检查不放宽。原r62的157个模型文件、21次原始输入和终止位置保持不变；新表示将旧8077/8000输入降至7987/8000。旧任务没有复活，最后一段没有后续已接受输入这一事实保持不变。

全工作区61组2691项测试零失败、零跳过，格式、编译、严格Clippy、协议及架构检查通过；1021个编译输入、1464个冻结输入和四个运行入口核对一致。公开SDK、独立命令入口、受控六段Episode及新预算/片段原始记录核验通过。独立验收曾因漏复制一个辅助脚本而停止；原失败日志保留，补齐已封存版本并核对引用依赖后，仅继续未完成检查。没有修改生产代码或重新运行真实任务。

固定代码后只运行一次新的真实DeepSeek任务：17次请求、17次决策和17次反馈，170000预留，45.339187秒，退出2且未超时。一次搜索、六次资料读取后，序号12的审阅调用保留2048字节README摘录；引文逐字匹配，但语义相关性未验证。摘录讨论遗传算法的基因、编码、适应度及选择，不能当作已提取的舞蹈轨迹、视频理解或训练结果。

序号13的Context包含4042字节参考记录；序号14、15、16的证据读取偏移分别为0、1024、2048，读取1024、1024、512字节。新调用预算分别显示剩余10、9、8次。下一次输入仍剩七次调用，但32176规范化字节估算为8045，超过原8000限制，在新供应商调用前被拒绝。冻结代码的只读诊断逐一重建17次原始输入，无新增模型调用、预留或执行。

真实资料读取和审阅的公开SDK核验通过；完整Context公开命令入口退出2并返回Binding。原始解码器诊断确认四次Context和前两段证据准确进入后续已接受输入，最后一段没有下一次请求/响应，不能宣称已消费。另核对到：模型提出的movement_idea和body_adaptation在序号13输入仍可见，进入候选阶段的14至16输入后不可见。模型继续读取的内部原因未知，不能据此推断其动机。

本轮没有类型化候选、试演、正式执行、新动作或学习证据。下一步保留有来源的原始审阅想法与身体改编作为候选工作材料，并在原预算内处理参考记录跨越原文字节范围后的容量；需明确区分模型解释、源资料及当前授权，不能通过截断、补写候选或续期制造成功。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r63/`中的`candidate-budget-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-budget-verification.json`及`review-working-material-visibility.json`。原始检查助手v1错误假定第三段也是1024字节，失败脚本和日志保留；v2绑定实际512字节及其原始范围。完整愿景、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r64：候选工作材料、可逆字节表与真实取消

本轮默认视图为45。仅在最新类型化Context与原始审阅调用、资料身份逐项一致且当前提供候选工具时，显示模型原来的movement_idea和body_adaptation；明确标为模型解释，不是源资料、候选或执行权限。历史字节表采用有界、可逆的四字节到五符号表示，原文及原生参数不变，恢复整帧校验不放宽。当前提示根部的execution_authority:false覆盖整份提示；仅省略其下完全相同的重复false，工具契约、访问和新鲜度字段保持不变。

原r63的127个模型文件、17次原始输入及8045/8000终止位置逐一重建；新输入为31933规范化字节、7984/8000，完整历史可精确恢复。工作材料与原始模型调用及Context一致；改动字节表、重封伪造工作材料或提供失效最新Context均被拒绝。旧任务没有重启，原最后一段未证明消费这一事实保持。全工作区61组2695项测试零失败、零跳过，格式、编译、严格Clippy、协议和架构检查通过；1025个编译输入、1468个冻结输入及四个运行入口参与封存核对。公开SDK、命令入口及六段受控仿真记录独立核验通过。这些受控结果不代表真实任务已创作或学会动作。

固定代码后只运行一次新的真实DeepSeek任务。实际10次请求、10次决策、10次反馈，100000预留，17.121559秒，进程退出2且未超时。序号4搜索后，序号6、7、8读取同一README的512、1536、2560偏移，各1024字节；序号9调用原生空参数cancel_task，回执stopped=true、stationary=true、task_completed=false。最大估算输入7489/8000，取消输入7481/8000；这次没有容量拒绝。没有审阅、类型化候选、试演、正式执行或新运动，因此真实任务未进入新增候选工作材料路径。

公开SDK核验10次决策/反馈、三段实际资料交付及零次审阅关联；完整Context命令入口退出0，核对三次Context与一次直接Memory查询。此处是本轮取消历史的完整记录核验，不是任务成功、物理真值或学习证明。74个原始模型文件、18个原始Worker文件及独立副本保持不变。当前后端仍仅覆盖GitHub仓库/README；这次读取包括配置和进化算法介绍，不能作为已提取的动作轨迹或训练结果。

取消时搜索、读取、审阅和取消工具仍全部提供，原三次搜索仅使用一次，仍有两次未用；原24次模型调用未耗尽。模型没有给出可观察的取消原因，不能据此推断其动机。检查到现有搜索余额提示仅在“提供搜索且不提供审阅”时显示；这次两者同时可用，当前提示没有明确列出原搜索余额。这是提示覆盖缺口，不能宣称已经解释或修复真实取消。下一步在既有边界内，为参考阶段的可选搜索补齐有来源的历史原额度和有限来源范围提示，不选择模型的查询、来源或动作，不强制继续，不放宽取消、原预算或最新Context校验。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r64/`中的`candidate-material-verification.json`、`actual-strict-tools-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-options-verification.json`。完整愿景、可用动作资料、参考驱动候选、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r65：参考阶段搜索余额与真实证据读取预算失败

本轮默认视图为46。在参考阶段同时提供搜索与审阅时，新增原始最新类型化Context的历史搜索余额、Context身份、归档SHA与组装时间，并声明当前仅覆盖GitHub仓库/README及原单页/两候选配置。提示不验证当前权限、可用性或语义，不更新额度，不替模型选择查询或限制取消。失效或错误的最新Context保持未知，不回退采用更早余额。旧45及更早记录仍按原版本重开，原生工具契约和历史消息保持。

原r64的74个模型文件、10次原始输入和原取消结果精确核对；新最高估算7680/8000，取消前输入7673/8000，原7481/8000取消输入未被改写。重封伪造余额、无效及被拒绝最新Context均被拒绝。全工作区61组2697项测试零失败、零跳过，模型适配模块393项通过；格式、编译、严格Clippy、协议、架构及独立验收通过。1028个编译输入、1471个冻结输入与四个运行入口参与封存核对。受控试演/正式执行记录不等于真实模型已学会动作。

固定代码后只运行一次新的真实DeepSeek任务：21次请求、21次决策、21次反馈，210000预留，62.183192秒，退出2且未超时。实际三次搜索、三次资料读取、一次审阅；新增搜索余额提示出现在两次输入中，原始审阅想法与身体改编出现在五次候选阶段输入中。模型选择这些工具的内部原因未知，不能由单次任务归因于提示变化。原三次搜索及24次模型调用限制未增加。

序号14审阅保留RoboMimic_Deploy README的2048字节片段（偏移1536，完整文档6898字节）。98字节引文逐字匹配“Charleston dance routine”表格行；原模型想法和身体改编有来源关联，但表格标题及部署介绍不是已提取的动作轨迹、视频理解、训练结果或语义理解证据。序号15的Context包含3801字节参考记录。序号16至20按0、512、1024、1536、2048偏移各读取512字节证据；五次候选输入中都保留原始工作材料，并显示原剩余调用8、7、6、5、4及无失败至少五次的完成路径。没有类型化候选、试演、正式执行、新运动或学习成果。

下一次输入可构造，32555规范化字节估算为8139，超过原8000，在新供应商调用前被拒绝；此时剩三次调用，已少于候选→Context→试演→Context→正式执行的名义五次。冻结副本逐一重建21次原始输入，没有新预留、供应商调用或执行。最后片段跨越可复用的原文JSON前缀进入记录元数据，原来源、偏移及完整反馈不改写。

公开SDK核验21次决策/反馈、三段实际资料读取和一次审阅关联。完整Context SDK与公开命令入口均保留Binding拒绝；原始解码器观察确认七次Context与前四段证据准确进入后续已接受输入，最后序号20没有下一次请求/响应，不能宣称已消费；也不据这次提前拒绝另行宣称完整Memory来源核验。159个原始模型文件、42个原始Worker文件及副本保持不变。

首轮离线核验因300秒观察上限停止，原脚本和失败日志保留；确认进程已终止后，仅用同一固定程序在900秒只读观察上限下重新核验，原真实任务期限、调用和预算完全不变，没有重跑供应商。完整交付诊断首轮缺少源码副本而编译停止，失败脚本/日志保留；从本轮冻结源码补齐副本，仅增加两处观察日志，原require_next与校验逻辑保持。

另核对到：证据工具上限4096字节，原示例及模型本次选择均为512。整份3801字节记录的无损尺寸原型保留原始LF，但当前原型仍大于8000；它使用构造回执，仅是非执行尺寸测算，不能作为有效请求、消费或执行证明。下一步先明确参考记录包装与当前创作材料的角色，并对照真实Worker契约证明完整包装读取不是候选提交前提；继续研究有界表示与完整路径调用成本，不能增加原预算、补写模型动作或复活旧任务。

证据：`tmp/learning-evidence-v4-qualification-2026-10-30-r65/`中的`reference-alternatives-verification.json`、`actual-strict-tools-verification.json`、`actual-reference-alternatives-verification.json`、`actual-candidate-material-verification.json`及`actual-reference-budget-path-verification.json`。完整愿景、可用动作资料、参考驱动创作、反馈修正、跨任务效果、视频、训练、更多身体、相机与实机继续保持未完成。


### 2026-10-30 r67：引用包装角色与真实资料读取容量拒绝

默认视图47仅替换候选当前offer中的一条说明：完整引用记录包装读取不是候选提交的前提。必须先有最新有效类型化Candidate Context与原始审阅匹配；完整来源、模型原始movement_idea/body_adaptation、工具及历史消息保持。原r65的159个模型文件和21次输入逐一重建，新输入最大7992/8000；原8139超限终止与新视图的超限拒绝均保持。重封伪造提示、更晚无效/错误Context及未提供候选工具的情况不能取得新提示或权限。受控实际Worker的八步契约、逐字引文拒绝、原始候选、隔离试演、精确修订正式执行及六段记录冷回放通过，未调用真实供应商。

r66首次完整验收2698通过、1失败、零跳过：原生视觉成功路径实际原生入口142605042、返回180592583，耗时37987541纳秒，超过原20000000上限；原请求期限2079930167未耗尽。原始类型化结果为NativeLatency/Deadline，保留完整输出、九个原文件及副本，没有发布或运动。r67只改变vision_tests.rs：成功路径在原生启动前声明100毫秒非实时测试部署并从原归档核对配置；默认20毫秒与独立延迟拒绝函数原文不变，其他1030编译输入不变。两条路径专项验证通过，重新完整61组2699项零失败、零跳过；格式、编译、严格Clippy、协议和架构通过，1031编译输入、1474冻结输入及四个运行入口参与核验。

第一版独立Memory准备核验把测试文件也纳入Worker生产输入逐字比较而停止；没有调用供应商。原脚本、失败日志、已通过证明和哈希保留。版本化核验只为该cfg(test)文件核对已审阅的完整diff、原20毫秒拒绝原文、专项与完整测试；其他Worker文件仍逐字一致。只继续未完成的核验，没有重跑已结束真实任务。全部独立检查通过后才启动唯一一次真实DeepSeek任务。

真实任务36.434276秒，进程退出2但未超时。16次原始请求、响应、接受决策及反馈，160000预留。序号4搜索“planar dance choreography movement sequence in:readme”；序号6至12读取同一资料的512、1536、2560、3584、4608、5632、6656偏移，各1024字节。序号13搜索“planar dance movement poses sequence choreography”，14读取Context，15再读原来源7680偏移1024字节。来源为https://api.github.com/repos/vaanibhatnagar/dancingstickfigures/readme，完整25005字节，SHA256为a2d65846e73e98e821a8105445383d3904d5084f9dc4ebbb2d06910a898949bc。README资料不等于提取的动作轨迹或学习结果；模型内部选择原因未知。

冻结副本逐一精确重建16次原输入。原Reference阶段的搜索、读取、审阅、取消四工具不变；下一输入32792规范化字节估算8198，超过原8000，未发送第17次请求/响应，未增加预留。此时原24次调用仍剩8次。只读诊断不创建候选、执行、许可或新任务。窗口的当前搜索余额提示出现9次；候选阶段新引用角色提示出现0次，不能称本次真实任务验证了它的使用效果。

公开SDK核验16次决策/反馈及160000预留。八次资料读取的完整交付关联为Binding，零次审阅关联；命令入口退出2/Binding。对同一冻结源码仅追加诊断main及require_next两条观察日志，原校验不变：序号6至12均有下一请求/响应且exact=true，序号15没有下一请求或响应，不能声称末段已消费，也不从这次提前拒绝推出完整Memory来源验收。116个原始模型文件、26个原始Worker文件及独立副本保持不变。没有审阅、类型化候选、试演、正式执行、新运动或学习成果。

下一步从这16次原记录测算历史资料的有界引用表示，减少重复原文在后续输入中的占用，保留当前需要的实际资料与精确来源和冷回放；不增加原预算、不补写模型动作、不重启旧任务。证据为本目录对应r67检查点的reference-role-verification.json、failed-r66-verification.json、native-test-profile-repair.json、actual-strict-tools-verification.json、actual-reference-role-verification.json及actual-reference-capacity-path-verification.json。全愿景继续未完成。


### 2026-10-30 r69：空搜索原始引用、连接关闭测试修复与真实取消

默认模型视图48仅为有原日志关联的历史空搜索页生成摘要。必须是Reference阶段、完整读取的HTTP200页，eligible/returned/total均零且非incomplete，没有候选预览、资料获取、参考激活或执行权限；保存原工具结果SHA、消息对回合、原时间、状态与计数。其余失败、不完整、非空或缺字段结果保持原文。当前逐字资料、当前offer和原生工具不变。冷恢复从已核验原始日志重建准确的47视图，再执行原有交付检查；后续请求、响应及已接受决策仍是必需条件。篡改摘要后重封校验值或缺失原日志均不能替代原记录。

受控检查逐一重建r67的116个文件和16次原始输入；旧终止输入8198/8000保留，新表示为31552规范化字节、估算7888/8000。受控重投影记录核验16次决策/反馈、四次Context与一次Memory，缺少下一响应的尾部仍拒绝；没有供应商调用、预留或旧任务恢复。这不是新的真实任务成功证据。

r68首次全量检查2702通过、1失败、零跳过，未调用供应商。失败位于transport_world.rs的既有停止/取消测试：非法请求可先被拒绝并关闭socket，macOS随后对测试端shutdown返回NotConnected，原expect导致失败。r69只修改该cfg(test)矩阵，相对r68其他1033个编译输入逐字不变；有效draining仍要求EOF和成功，五个非法case先等待原处理结束，再严格要求ProtocolState；仅允许已断开连接的NotConnected收尾，其他关闭错误仍失败。专项四项、严格Clippy和格式通过；全量中五条拒绝均实际覆盖NotConnected。生产逻辑、权限、期限、依赖方向均不改动。继承的视觉测试配置证明明确注明本轮另有这一测试文件差异；旧版本与原r68失败日志、固定快照完整保留。

r69全量61组2703项零失败、零跳过，构建、格式、编译、严格Clippy、协议和架构通过。1034个编译输入、1477个冻结输入及四个运行入口核对一致；公开SDK、原始来源、历史预算、完整交付、六段受控Episode冷回放与两次失败保留的独立核验通过。

固定代码后只运行一次真实DeepSeek任务：23次原请求、响应、接受决策及反馈，230000预留，52.817681秒，退出2且未超时，最后原生调用cancel_task。原24次调用、250000预留、8000输入限制不变；实际输入最大7677，没有新的容量拒绝。序号4搜索“dance choreography movement sequence in:readme”报告467条、返回两候选，但README响应声明135508与308383字节，均超过原65536响应上限，被保留为ResponseTooLarge拒绝。序号6搜索“dance”，完整保存SandDance的7646字节README与PerlDancer/Dancer2的8370字节README。二者分别介绍数据可视化与Web框架，不能按名字当作运动指导。序号17搜索“planar dance movement choreography body motion”返回完整零结果页。

十二次资料读取全部指向SandDance：序号8至14按512、1536、2560、3584、4608、5632、6656偏移读取，前六次各1024字节、最后990字节。序号15、16、19、20、21再次读取5598或6622起的既有范围。序号15至17、19至22的当前选择提示均显示available_ranges=[0,7646]与next_uncovered_offset=null；序号18仅查询Context，没有这一当前选择提示。前述范围覆盖不是完整原文同时展示、完整文档消费、语义理解或动作学习证明。模型内部选择原因未知。只读补充诊断首版错误假定早期documents一定是数组，第二版错误假定首读已有进度，第三版错误假定Context专用输入也带该提示；各版本与失败证据保留，v4分别按原始512字节预览、实际读取回执及实际可见输入核对，没有修改原任务。

公开SDK核验23次决策/反馈及全部12段资料后续交付，零次审阅；完整公开命令入口退出0，核验五次Context、一次Memory及十二段资料关联，complete_document_consumption和semantic_relevance仍为false。新空搜索摘要在序号18至22五个实际输入出现，逐项绑定序号17原反馈；原生参数、状态、时间、预算和原日志保持。165个原始模型文件、33个原始Worker文件与副本不变。没有审阅参考、类型化候选、试演、正式执行、新运动或学习成果，取消不改写为任务完成。

证据目录：tmp/learning-evidence-v4-qualification-2026-10-30-r69/，包括search-outcome-verification.json、failed-r68-verification.json、transport-test-repair.json、actual-strict-tools-verification.json、actual-search-outcome-verification.json和actual-reading-pattern-verification.json。下一步根据已见的范围覆盖与重复读取，核对参考阶段资料选择及完成路径的调用成本提示，保留有用来源、逐字审阅、隔离试演、反馈修正、准确版本正式执行和跨任务效果的目标；不续期、不补写模型动作、不复活已取消任务。视频、训练、更多身体、相机与实机仍需独立实施和验收，整体愿景保持未完成。
