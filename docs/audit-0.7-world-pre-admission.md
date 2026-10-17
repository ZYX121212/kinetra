# World 入场前准备与实际父端完整回执验收（2026-10-03）

## 结果与范围

生产 `--vision-sim-session-stream` 已在实际入场前保存、关闭、重开核对独立准备文件；真实 executable 原生测试中的父端按先前独立准备的来源、原始实体请求、已知调用身份和初始策略绑定该文件，再用 `WorldSessionEvidenceReceiver` 消费原始批次。最后完整原始历史与回执经过独立profile原子验证后才发送精确ACK。实际父端组合范围从 `retained_only` 升为 `independent_prepared`。

这是生产child准备/发送路径与真实子进程测试父端的完整组合，不是 production WorkerSession World monitor 已完成。对应标记明确 `worker_session_monitor=not_evaluated`。公开Agent/CLI、完整视觉supervisor、非成功证据发送及联合模型/来源/部署离线重跑仍需继续。

## 入场前契约

新增独立 `WorldSessionPreparation` 文件消息，属于episode.proto的离线元数据，无新的live MessageKind，也未改变live protocol minor或原有物理archive版本。schema新增DTO及schema指纹由protoc35.1生成/核对。既有 World proposal 编解码抽成 crate 内共享函数，所有原始事件行为回归保留。

`WorldSessionPreparationSpec` 只保存原 runtime/generation/correlation、typed proposal、原始有限 grant、初始heartbeat/lease及renewal window。构造检查调用/授权 scope、同一Monotonic clock、grant不早于proposal、原始task未到期、初始lease恰好来自原窗口，以及grant覆盖lease。元数据不是physical event、成功回执、设备权限或认证。

完整文件最多16KiB。读端最多读取上限+1字节；两层Protobuf要求规范表示、正确checksum、独立文件版本及完整typed字段。未知/重复/非规范、腐坏、超限、遗漏、zero identity、foreign/backward clock、期限或window不一致均拒绝。SHA-256检测腐坏，不证明来源真实性。

Worker普通准备helper以create_new保存 `world-session-preparation.pb`，sync文件与目录，关闭再重新decode对比原值；已有文件或部分文件不覆盖，失败在入场之前终止。准备发生在控制消费者/permit入场之前。原grant、初始lease、task和source期限不会因为文件I/O重建或顺延。

实际入场首个clock在准备I/O之后重新采样，避免把I/O之前的timestamp当作当前控制时刻。入场仍须满足原始scope有效性；控制不等待文件或父端ACK。既有Local-only路径保持原行为。

## 父端独立绑定

`WorldSessionCallExpectation` 由原始request、launch/handshake/discovery和可信call composition建立，不从准备文件或物理事件复制策略。`WorldPreparedEvidence.bind_session` 核对：

- 已固定runtime/generation、checked control clock和correlation。
- 原 invocation/execution/intent/principal/session/Skill/revision/capability/device/authority身份。
- 同一原实体、完整source selection、exact finite budget、proposal/availability时刻与可用状态。
- 初始window和lease，以及原grant截止时间与实际qualified source有效期；不接受改写source/grant期限。

绑定成功返回原始 `WorldSessionEvidenceExpectation`，receiver在读取任何物理事件前固定它。完整最终profile逐项检查原始World、calibration、authority、heartbeat、permit、policy/command safety、device ACK、stationary Stop和receipt。source Episode不能别名物理Episode；最终失败无ACK结果、无final batch前缀且接收状态不可恢复。整个after-Stop交付仍只有一次5秒截止时间。

本接口检查一致性，不提供认证、活权限或完整model/deployment重跑。typed metadata不会给Agent或模型设备句柄。

## 行为证据

新增三项协议测试覆盖完整roundtrip及bounded读写、sealed但非规范/腐坏/遗漏/zero identity/超限文件，以及lease、clock、grant、window和原task到期拒绝。仅测试metadata，不把toy clock fixture称为物理执行。

新增原生入场前file/source/call事务：两份真实原生来源与先前typed call绑定正确，保存、关闭、重开保留所有原值；已有文件再次保存拒绝且bytes不变。12类独立调用替换和3类结构仍合法的外来元数据（runtime、generation、grant延长）被拒绝，期间没有入场或运动。

既有十二例真实视觉子进程全部回归。stream父端在InvocationAccepted后读取已在入场前持久化的metadata、绑定原先建立的独立call，然后接收全部原始批次；最终成功通过完整独立profile后才实际ACK。缺失/外来/迟到ACK仍失败，实际已停止归档和原始前缀不被通信错误改写。全部子进程回收，独立SDK重开保持Completed/Verified或真实终态。旧Local-only成功仍明确evidence_ack=unavailable。

## 冻结源与最终资格

macOS必需fmt/check/clippy/test、protoc35.1生成一致性及12 crate metadata通过，测试并发2。Linux完整locked/offline build/check/test、Worker65、Agent26、ONNX16与普通运动supervisor通过，最终测试并发1。两端各 **1671项 /37组 /零失败 /零ignored**；视觉过滤各65项，56个原生标记精确匹配。**534个源码/schema/模型/资产/模板指纹**两端与当前源码一致，最终资格期间实现不变。

相对上一轮独立来源准备变化16个输入：platform五个process导出/准备/新call文件；protocol episode schema/生成DTO/lib指纹/World proposal共享codec/新准备codec/行为测试；worker bootstrap/endpoint/只读identity getter/新durable准备helper/原生fixture。三个新普通companion文件分别为protocol226行、platform103行、worker29行；endpoint521行仍负责一条有限所有权事务，I/O留在独立helper。现有大型schema映射和集中native fixture保持其明确例外。无新crate、vendor/外部依赖或dependency graph变化。

实际本地Run与独立SDK回归：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|mac|8b027ed3f88f210b65652147bccdc8ef|2093|3|1|Completed / Verified|
|linux|3ac53430b772b37ad025a02a89697580|2327|3|1|Completed / Verified|

原始RGB、完整12288张量、4096项概率文件、Check兼容、Check/Run拒绝与不覆盖均独立检查。普通运动supervisor为Verified/stationary/Clean/reaped，不代表完整视觉监督。

### 失败与复验范围

首次双平台同时资格中，Linux两个测试线程的既有 `native_visual_file_entry_selects_explicit_simulation_epoch_and_reopens_complete_data` 发生CandidateFailure(Deadline)；首次完整Linux资格失败，没有宣布通过。其容器 `8de5c977d341f98f64710730d2d7faf3e8d48af86cdb939d3ba255ae6ef385ee` 已回收/独立确认不存在。原始失败产物保留 `/tmp/kinetra-session-preparation-first-linux-*`。

保持源码、模型、输入和产品期限不变，在macOS资格结束后将Linux验收并发降至1，完整1671项、Worker65与Agent26均通过。该harness随后因single-thread nocapture把证据日志插入“test name ... ok”中间而误判名称字符串；测试本身exit0。其容器 `c01a7120a5eb90360e69d15d3990db908a829d9848eb9e15ce48aa4a1fb43aa8` 同样回收，产物保留 `/tmp/kinetra-session-preparation-single-observed-linux-*`。

修正harness：仍要求完整26项全部通过、无failed/ignored、每个场景名称存在及各原生证据标记精确数量，名称解析允许中间的nocapture日志。再次完整冻结源资格通过并复制所有原始文件。未放宽任何产品deadline、lease、source TTL、交付或startup期限，也未改用过滤测试掩盖失败。单线程成功不能证明首次截止时间的根因，亦不构成并发负载资格。

开发日志保留 `/tmp/kinetra-session-preparation-dev-*`。首次dev进程启动失败已终态/回收；增加实际child status/stderr诊断后，原启动期限不变、实际十二例重新通过，不断言已确定首次启动失败的根因。所有dev与资格harness均终态。

最终唯一owned Linux容器 `be1be62fbe5df77920823f4ba7f3d7a0f0c3f19432859509984b61238163dc9c` 已停止、移除并独立确认不存在；三个Linux资格容器均无残留。

最终证据：

- `/tmp/kinetra-session-preparation-qualified-verification.json`
- `/tmp/kinetra-session-preparation-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-session-preparation-qualified-final-*.log`
- `/tmp/kinetra-session-preparation-qualified-linux-*.log`
- `/tmp/kinetra-session-preparation-qualified-mac.py`
- `/tmp/kinetra-session-preparation-qualified-linux-single-corrected.py`
- `/tmp/kinetra-verify-session-preparation.py`

## 后续

独立来源、原始调用与初始grant/lease现在能在实际子进程父端组合中支持最终完整profile ACK。接下来将现有准备/绑定/receiver接口接入 production WorkerSession World调用与monitor，并完成非成功证据交付和完整视觉supervisor。CLI→Agent / supervisor→runtime独立提案状态不变。

持续视觉、公开Agent、联合模型/资源/部署重跑、真实硬件和完整原始愿景仍未完成。完整目标active，整体工程估计仍约63%，不按测试数量换算。
