# 0.11 第十一检查点：Context 查询协议、因果帧与独立记录

本批延续已认可的原任务上下文路径，为请求、完整响应和明确拒绝提供封闭协议、Agent 帧适配与独立历史记录。它没有接通 Worker 的可信当前数据捕获、生产 IO 服务或模型工具，不能作为完整查询路由、token 预算或 B9 真实跨任务模型使用验收。

## 封闭请求与完整响应

ContextQueryRequest v1 仅包含原 ContextId、完整原 TaskDeclaration 和原请求时间。调用者不能指定 principal/robot scope、文件路径、身体/技能、控制 frame、confidence、scene profile 或数据后端。ContextId 转为同一非零原因果 header correlation；实际 scope/profile 由原 AgentTaskBinding 与可信入口提供。

ContextQueryResponse v1 保存完整原请求、原共享查询 ordinal、原本地测量等待样本及完整 ContextArchive v1。嵌套归档保留目标、原进度/计数、原观察/来源/版本/有效性、最近回执、历史查询与 Memory 来源，Archive freshness 永远为 Historical。响应关联必须满足原完整任务/ContextId、已计查询范围、开放阶段及原任务/100 ms 子步骤双期限。领域构造与字节重开均不能恢复 owner、许可、当前观察或预算。

请求/完整响应/拒绝的实际 Protobuf body 仍至多 64 KiB，包含全部嵌套 envelope 和原请求信息。合法 ContextArchive 自身放得下，但完整响应放不下时仍拒绝；不截掉历史、来源或观察冒充成功，也不提高通用帧容量。编码前检查 encoded_len，解码前检查原 bytes 大小。

strict decode → 原 DTO 再编码与原 bytes 比较 → 领域构造 → 完整领域再次编码比较，拒绝未知/重复字段、非规范 varint、版本/enum/shape、嵌套 declaration 或 archive 的额外信息、身份/时钟/charge 替换、损坏 digest。Protobuf 自动丢弃的字段不能被无声接受。

## 原任务预约与因果拒绝

Agent begin_request 核对独立原声明和可信接收时间，用原请求时间预约共享查询与 ContextId，并在实际接收时验证原预约。网络迟到不能把请求期限改成接收时间；已经计入的 charge 保留在拒绝中。外来或倒退时钟不能编造可比较的拒绝时间。

finish_request 消费原单次预约，继续执行上一检查点的实例 lineage、scope/profile、原任务/本地墙钟与源视图核对。完整响应编码之后仍核对同一原 monotonic deadline。等待样本是原本地测量值，采样后编码也受原截止约束，不把墙钟 duration 伪装为源 observed_at 或跨 epoch 翻译。

Binding、Expired、Closed、Exhausted、ProfileChanged、Capacity、Invalid 七类拒绝保留原请求/因果 ID/拒绝时间，可带已计共享 ordinal 和原实际等待。无 admission 时不能附带 wait，零或超过原 queries 的 charge 拒绝。已经收费的容量/迟到/停止/配置改变失败均不退款。拒绝不等于物理失败、停稳或目标成功。

## 帧与独立历史记录

通用 body 仍 64 KiB。新的 Context 三类 MessageKind 为 37/38/39，private frame minor 从 1.42 更新至 **1.43**，按既有 exact-match 拒绝旧 peer，不能隐式接受不能保存新证据的旧版本。既有 Memory body/Archive、ContextArchive v1、Episode v3 的字节结构及版本不变；Agent schema digest 更新，生成文件使用原固定 protoc 35.1。旧证据文件和此前固定源码均不改写。

AgentFrameReader/Writer 接入严格 codec，header correlation 必须等于 body 原 ContextId。错误 cause 在写字节或推进序号之前拒绝；Memory/Context 共用同一个已委托 writer 与 sequence，不重建 writer 重置去重。普通技能 service 没有原任务 Context owner 时明确拒绝这三类帧，不进入技能/控制执行；后续专用可信路由仍须接入。

ContextQueryArchive v1 独立保存 response 或 refusal。完整记录为 magic/version/kind/length/digest/body，完整上限 49 + 64 KiB。checksum 绑定原 metadata 与 body；decode_with_digest 另返回完整记录 SHA，便于以后连接原 Task、Context/Memory query 与 Episode。读至多上限加一 sentinel，write_to 写入并 flush；sync/原子发布/生产 retention 仍由外部非控制适配负责。checksum 不代表认证、独立来源或耐久提交。

## 行为证据

新增七项 protocol 行为测试覆盖完整三类 wire/独立记录与 digest/Historical、unknown/duplicate/noncanonical/version/zero cause 拒绝、原声明/cause/charge/wait/损坏嵌套拒绝、全部七类 refusal 与 optional charge/wait、原时钟/期限、完整 record envelope/kind/checksum/截断/尾部/实际上限及 IO read/write/flush 故障。

原 ContextArchive 组增加一项真实编码容量测试：在合法八条历史和完整来源边界内找到仍可放入 ContextArchive 的最大正文，再测量整个响应，确认额外请求/envelope 使完整响应 Capacity 拒绝，八条历史保持完整。

Agent 增加七项行为测试：三类 frame cause/sequence/完整 packet/query record，原声明替换与原因果重复，不续期的迟到接收与原 charge，停止/profile 改变/墙钟迟到的收费拒绝，写者和读者的错 header cause，unknown bytes/旧 minor 拒绝，以及合法超大历史在完整 facade 中 Capacity 拒绝并保留原 Memory/Context 额度和独立 Stop。

实际已保存 Episode A→B 夹具改用 ContextQueryRequest/Response，并新增 ContextQueryArchive 的 create_new/0600 写入、flush/sync、关闭和独立冷重开。原 Context 文件冷重开、Memory query SHA、原 Episode A 来源复查仍执行。B 没有当前 World/机器人观察、动作或 provider 调用；这证明历史因果数据经过新路径，不证明真实 B9 模型使用。

## 工程资格

macOS 项目内固定源码完整执行 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy 与全目标 test 七阶段，全部退出 0。**2,080 项测试 / 56 组，0 失败、0 忽略**；本批新增 15 项行为测试并扩展原 Episode A→B 夹具。实际 ONNX Runtime 与公共回放入口已配置。13-crate 架构元数据检查通过。

固定源码共 1,089 项完整输入，资格期间逐 SHA 不变；当前与固定源码的 706 项编译输入集合逐 SHA 一致，七份日志摘要一致。本批改变 23 项编译输入，其中七项普通实现/测试新文件；Cargo/依赖声明未变。见[资格记录](../tmp/context-wire-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/context-wire-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/context-wire-qualification-2026-10-08/test.log)和[检查点摘要](../tmp/context-wire-qualification-2026-10-08/checkpoint-summary.json)。归档损坏/权限错误两类实际故障下，Worker 停稳、原任务保持和原 child 独立重开的原日志标记再次通过。

Agent schema SHA-256 为 `e64e9427de7a822a1e76e6f30e50935656a38839ede14145448040eb1ada1568`。生成 bootstrap 先完成旧生成入口编译，再以原固定 protoc 35.1 生成当前 DTO；最终逐字节重新生成检查通过，此前固定源码逐 SHA 确认未改写。局部 namespace/API、容量边界夹具和严格 Clippy 问题均在最终资格前修正，没有删除行为测试或放宽检查。

现有 protocol Agent/recording 与 Agent task/frame 内普通实现文件承载对应职责，不新增 crate、依赖或依赖边，supervisor 不获得 runtime 依赖。原 runtime Context 预约增加原 monotonic start 的只读测量，不改变存储/传输格式。测试目录辅助文件仅用于同一只读协议行为夹具。

## 后续范围

继续在 Worker 接入原任务可信 Context/Memory 路由、当前 robot/World/能力/回执与最新 store/source 捕获，接通固定槽非控制 IO、交付前复核与模型工具。输入 8k/输出 2k/原任务 100k token、生产 query/context 副本完整保留删除、当前真实观察纠错、实际 A→B 模型使用及供应商续接仍需独立证据。完整愿景保持实施中。
