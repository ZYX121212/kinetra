# 0.11 第四十四检查点：完整 Task 进度来源字节与独立回放

日期：2026-10-14。完整愿景尚未完成；本轮实现完整原来源归档、独立根/全文件摘要核验、普通 Worker 只读回放。自动生产发布、Memory 查询/Context 当前来源接入及真实模型读取进度仍待完成。

## 完整字节边界

既有 protocol Task 归档职责内新增 `TaskProgressArchive`，使用现有 SHA-256，不增加 crate、第三方依赖、依赖边或 Protobuf/live Agent schema。独立离线格式 magic=KTPROG1\0、version=1；固定 header 包含准确 body length 和覆盖 header/body 的 checksum，完整原文件再独立计算 source digest。body 保存完整原 TaskTransitionArchive（内含原 TaskOriginArchive）及每个完整 WorldEpisodeArchive 原字节。物理 children 按 execution ID 严格递增，禁止重复 execution/physical Episode 与外来 runtime/generation；不按新目录发现的同名文件推断关联。

完整归档上限 64 MiB、children 上限 32，并受原任务 motion ceiling 进一步约束；原 Task prefix 2 MiB、World child 原组件上限和 event 数上限继续生效。所有解析检查固定长度、checksum、准确 extent 和 component bounds，拒绝缺失/尾随字节、未知版本、恶意长度与计数。无限输入只读取上限加一 sentinel 后拒绝。写入/flush 错误保留，编码/flush 不被称作持久发布或认证。

结构合法并不证明 progress：Task 记录仍是 opaque KTR1 codec 原 payload，缺少或多余物理 children 仅能经独立 Task/World/physical 重建判定。64 MiB 是拒绝边界，不承诺任意最大任务/传感器源都可塞入，也不复制原大归档到模型 snapshot。

## 独立回放入口

既有 Worker transition replay 复用同一完整 canonical byte comparison，捕获的 TaskReplayRecord 只在原 codec payload 每个字段匹配后保留。`progress_source` 严格比较独立 source whole digest/schema/task、独立原 TaskOriginArchive 完整 bytes，使用可信原仿真 profile/configuration 重放所有 World/physical children，再重建全部 Task 记录及目标事实。最后用原任务与 sealed outcomes 构造 Task Memory 事实投影，不由文件中的 phase/成功文本制造结果。

只读入口：`kinetra-worker --task-progress-source-replay ROOT BUNDLE EXPECTED_SHA256 ROBOT_ID`。ROOT 与 SHA-256 必须来自独立可信原记录；ROBOT_ID 由可信入口显式配置，checksum 不认证用户或机器人。入口读取有界文件，只输出历史事实，保留原时间、期限和预算，不创建设备/执行器、不发布仓库、不重启任务。现有完整结束回放、世界/经验来源和模型工具保持原接口。

## 行为验证

两个 protocol 测试验证原 prefix/全文件 digest/准确 extent/读写重开、opaque codec 不能宣称进度，以及 resealed 未知版本、超计数、恶意 component 长度、checksum、无限 reader 和 write/flush 错误。

四个 Worker provider=none 测试使用实际持久 Sim 原三个动作、原 GoalAccepted 和完整 World/physical event bytes；完整字节回放重建 Completed/最终返回，冷重开私有 0600 文件并调用同一只读入口，owner 的版本/原 journal 不变。有效 checksum 但少/多物理结果、第一次访问后伪造 Completed、使用旧 whole digest 替换物理集合、重复/逆序 children、同 task identity 的外来 runtime root 均拒绝。另通过 initial/current 两份真实完整 source bytes 的独立重建生成 revision 2，保持原 ID、creation、retention、exact two sources；不授予权限。

固定源码七阶段全部通过：Worker/supervisor 构建、独立回放入口构建、协议生成一致性、格式、全工作区检查、严格 Clippy、全工作区测试。2,235 项测试 / 58 组，零失败、零忽略；13 crate 架构检查通过。固定全源码 1,175 个输入，其中 758 个编译/架构输入；六个既有文件变化，新增三个既有职责内普通源码/测试文件。无 crate、依赖边、第三方依赖或 Protobuf/live schema 变化。

最终六个完整字节行为标记与既有 Task 进度/更新行为由日志独立复核。实际 Sim 样本保留于资格目录，包含 557,817 byte 完整归档、独立 origin 和 whole SHA-256。额外独立脚本验证 header/全部 nested checksums、原 origin bytes、全部目标/home/七项限额、15 条 KTR1 原序列/clock/操作与 goal flags、三 child 的 runtime/generation/身份及原事件计数；再复制到独立目录，运行实际 Worker 二进制。完整进度回放 exit 0，错误 digest、错误 root 文件与额外参数各 exit 2，源文件字节均未改变。Protobuf ClockKind 的 Simulation=3 与 KTR1 的 Simulation=2 是不同编码；独立脚本按原 schema/codec 分别验证，没有改写来源来统一枚举。

当前源码/二进制与冻结编译输入、七阶段日志和架构摘要一致。原真实 DeepSeek H 模型、物理和 Task Memory/Context/规划关联记录也以当前构建/独立根回放，三个 gate 全部通过，原字节不变。上述离线核验均无新 API 或动作，不构成真实模型已读取本轮 progress 的证据。

资格目录：`tmp/task-memory-progress-bytes-qualification-2026-10-14/`；总核验 `independent-verification.json`，全量资格 `qualification.json`，实际来源与可执行入口核验 `progress-source-byte-verification.json`，CLI 原输出 `progress-cli.log`。总核验将完整字节 reader/cold reopen 标为 true，将自动进度发布与 live progress query 明确保留为 false。

## 必须继续完成

当前新增的是独立回放入口，不是 live Memory query source adapter。完整档案的可信 producer/私有目录登记、first/current 两源当前可用性与全 root equality 复查、meaningful progress 触发的原子版本发布、旧 query/Context 引用撤回、不可发布容量降级，以及真实模型读后决策尚未接通。不能把这里的私有文件冷重开等同查询服务已经集成，不能把独立回放叫作新执行。Task/Knowledge 全覆盖、生命周期、学习、OpenAI/GPT、实机/相机及其余愿景仍未完成。


后续 current-source 集成还须保持独立根的含义：不能把当前 bundle 自报的 origin 当作独立 expected root。first source 的 whole digest 核对后，其原 origin 才可作为绑定起点；current source 必须与该完整 origin bytes（包括 runtime/generation）一致，再构建有界版本更新 witness。当前 Memory Task 查询仍走 declaration reader 及原 4 KiB TaskOrigin 上限，尚未添加新归档 magic 分流与两源 composite 核验；不能因为只读离线入口通过就声称原服务能查询新格式。
