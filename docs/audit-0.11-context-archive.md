# 0.11 第九检查点：上下文独立归档与完整字节界限

本检查点继续实现已认可的 ContextPacket 方案，保存完整有界原决策数据并支持独立历史重开。它不代表供应商上下文/token 限制、可信模型路由、最新仓库或真实跨任务模型使用已完成。固定源码资格已完成，最终结果见下方完整记录。

## 独立版本与实际容量

ContextArchive v1 独立于 MemoryArchive v1、Memory 查询记录 v1、Episode v3 和现有私有帧版本。完整记录为 8 字节 magic、4 字节 version、4 字节 body length、32 字节 SHA-256 与封闭 JSON body。**完整记录实际最多 64 KiB**，body 上限提前预留全部 48 字节 envelope；合法领域值仍可能因实际编码过大而拒绝，不能丢弃一部分字段冒充成功。

checksum 绑定 magic/version/length 与全部 body，decode_with_digest 另外返回全部原记录字节的完整 SHA-256 供后续因果引用。摘要只证明完整性，不证明认证、独立来源、最新仓库或耐久提交。read_from 最多读取完整上限加一个 sentinel；write_to 写入并 flush，原子发布、sync 和生产副本保留政策仍属于外部非控制适配。

## 完整历史数据

保存原 TaskDeclaration 全部目标、限制和身份，ContextId/逻辑作用域/组装时刻，原 applicability 与 retention anchor，控制 frame、精确 confidence bits、scene revision，原 phase、累计八类用量、访问目标、journal 数和原活动计划。活动计划保存原技能 revision、原 invocation/root/child/intent/capability、非空原时间窗口和完整原 World selection，拒绝 reserved entity/source/frame/version。

Motion、Joint、Gripper 三类反馈保留标量、设备身份标识、source/version 和原时间；标识不等于设备 handle 或执行权限。Motion 原位姿和速度 frame 分别保留，不推导变换。World selection 保留原完整 geometry/source/time/confidence/version/scene。能力保存 device-free requirements、原 evaluation/status/reason 与完整原 health/lifecycle/mode/configuration/validity。bulk 四类只保存 handle 与 metadata，包括原长度、shape、摘要和可选 frame；不访问或复制图像、音频、点云、张量载荷。

最近回执保存原来源、原分类及独立 recorded_at/settled_at/adopted_at。历史查询保留原条件、retention、cause/schema/完整摘要、时间、原 charge 和 loaded/checked generation；query 的原任务/作用域由完整外层身份绑定。历史/Contradicted 正文与全部排除原因保留原分类；Excluded slot 的类型根本没有正文或源载荷字段。显式未查询、无查询不可用及已查询不可用分开，不伪造 generation。

## 严格重建与历史边界

JSON 字段封闭，拒绝未知/重复字段和非规范表示。对象 key 显式递归排序，确保规范与依赖 feature 无关；完整数组计数由 bounded DTO 在解码时限制。字段版本、闭合 enum、原身份/时间/计数/来源关系由领域构造器复核。再次从重建的领域数据编码必须与原 body 完全一致：额外 Protobuf 字段、重复字段、伪造观察/能力状态或原字段被规范化均不能偷偷通过。

原机器人/World/能力/bulk 的观察判断显式保存，并根据原组装时刻重建核对。ContextArchive 的 freshness 永远是 Historical，即使原记录某项在原组装时刻是 Current。recorded_packet 仅访问原历史断言，不创建 live owner，不刷新 observed_at、不延长 valid_until、不恢复权限或重置预算。后续决策必须由可信原任务流程再次获取最新独立观察、仓库及来源；本 codec 不代替这个检查。

能力领域增加 from_recorded 窄重建接口，保留原 evaluation/status/evidence；检查原时钟、健康/到期优先级、未知能力无 evidence，以及 unavailable reason 的结构一致性，不制造设备地址或重新评价时间。它不证明原 descriptor 或来源认证，当前使用仍需受委托的可信 discovery。原 Memory DTO 只扩大 crate 内部复用可见性，不改变既有序列化字段、版本或公开 API。

## 行为证据

十项 protocol 归档测试覆盖完整数据往返、三类反馈/四类 bulk、原坐标/时间/计数、checksum/version/length/truncation/trailing、未知/重复/非规范/伪造 assessment 拒绝、超计数和外来 scope/过期任务/回执倒序/超预算、全部不可用/排除原因及流 IO 错误。合法八条最大历史含最多来源和正文，经实际编码得到 Capacity 拒绝；完整 decode/read 超限也拒绝。

另有原活动计划时间窗口/World 来源零值拒绝测试。两个领域行为测试覆盖全部能力原状态/六类 unavailable reason 的重建，以及缺 evidence、错健康、错到期、错配置和原 evaluation 时间拒绝。现有 Agent 原来源测试增加测试专用 create_new/0600 文件写入、flush、sync、关闭和独立重开，核对完整 Context SHA 和原 Memory 查询 SHA，随后再次用已保存 Episode A 的独立投影核验原经验。任务 B 没有 World/机器人观察、动作或供应商调用，原 A 时间、B 身份和原累计额度均保持；这仅证明历史保存与来源复查，不代表 B9 模型使用。

## 工程资格

macOS 项目内固定源码完成 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy 和全目标 test 七阶段，全部退出 0。**2,058 项测试 / 54 组，0 失败、0 忽略**；本批新增 13 项行为测试，并扩展已保存 Episode A→B Context 的实际文件冷重开与独立来源核验。实际配置 ONNX Runtime 与公共回放入口；13-crate 架构元数据通过。

当前与固定源码的完整编译输入集合均为 697 项，逐 SHA 一致；项目内固定源码 1,078 项完整输入在资格期间未变，七份日志摘要一致。本批改变 14 项编译输入，Cargo/依赖声明未变。见[资格记录](../tmp/context-archive-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/context-archive-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/context-archive-qualification-2026-10-08/test.log)和[检查点摘要](../tmp/context-archive-qualification-2026-10-08/checkpoint-summary.json)。实际归档损坏/权限错误下的 Worker 停止组合再次通过，两个原日志标记核对。

中断前的未完成全仓运行未计为通过。原临时进程及临时源码目录已不存在；此前上下文基础检查点的完整日志和输入摘要仍保存在项目内，不宣称其临时源码备份当前仍存在。本轮改用项目内固定源码、后台进程和逐阶段持久记录，完整重新执行七阶段。[被中断的构建记录](../tmp/context-archive-qualification-2026-10-08/interrupted-before-worker-build-completed/worker-build.log)另行保留。局部构造器名称、来源检查参数和严格 Clippy 问题均在最终资格之前修正，没有删除测试或放宽检查。

实现位于已认可的现有 core/protocol 边界：普通辅助文件分离完整快照 DTO、观察/能力/bulk 转换、历史/回执转换与归档 envelope，没有新增 crate、依赖或依赖边。测试文件超过 500 行仍只承载同一归档公共接口的行为夹具，未因此机械拆业务模块。

## 后续验收

接入可信只读 context/memory 路由、非控制 IO 与模型工具，保存引用与 Episode/原 Task 的原因果关系；完成当前最新仓库/来源与迟到传输校验。8k 输入/2k 输出/100k 原任务累计 token、供应商必要续接仍须实际计量与验证。Context/query 副本完整删除保留是 B6，实际当前观察纠错及新 revision 是 B5，真实 A→B 模型使用是 B9，供应商续接是 B10；完整 B8 尚未完成。本轮没有新增真实 API、实机、相机、Linux/最低 Rust 或 excluded native workspace 运行资格。全愿景目标继续进行。
