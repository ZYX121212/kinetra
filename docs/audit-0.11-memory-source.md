# 0.11 Memory 原 Episode 来源与事实核验

日期：2026-10-08。承接 [0.11 方案](proposal-0.11-context-memory.md)与[平台单写者发布](audit-0.11-memory-publication.md)。本检查点实现原字节适配及确定性历史事实投影；不代表任务内文件服务、ContextPacket、模型只读工具或阶段 B 完成。

## 独立来源与可信投影

runtime 在既有 Memory 模块内部实现 MemoryEpisodeBinding 与 MemoryEpisodeProjection；Agent 在既有 task 模块内部提供 AgentMemoryEpisodeReader。没有新增 crate、第三方库或依赖边，Agent 不拥有文件、socket、认证、供应商或设备。所有解码与回放在普通非控制工作线程进行，不能同步阻塞控制路径或 async executor。

可信入口独立提供原任务身份、作用域、runtime/generation、Episode/execution、完整源字节摘要、源版本和最终记录时间，以及原技能/身体版本、设备标识和验收参数。它们不能从待检索 Memory 或模型声明反推。Agent 核对完整原字节摘要与归档元数据，runtime 核对原 SkillInvoked 的 principal/session、时间窗口与技能版本，并执行完整因果回放。归档没有身体配置或独立任务关联的认证材料，因此身体版本和 task ID 仍是可信入口的委托断言；摘要证明完整性，不证明来源认证。

普通平面 MoveTo 的结果还由独立委托的 MotionVerifier 重新计算：原目标、原设备 ACK、最后反馈和验收时间一起比较位置、朝向、线速度及角速度，所得结论必须与记录一致。本来源样例使用原 Worker setup 的四项 0.01 阈值，不从源记录读取成功阈值。仅有因果回放并不足以完成这项结果核验。Stop 完成、裁剪目标、夹爪、关节、World 和模型关联路径需要各自独立验收配置；当前适配明确拒绝不支持的完成结果或专用事件，不能跳过其结果检查后宣称成功。

完整到达映射为 VerifiedSuccess，完整且反馈确实不满足目标映射为 VerifiedFailure；已记录取消映射为 Cancelled，并不宣称停稳已独立核验；终止失败/中断映射为 UnknownRecording，不能把 SkillFailed 或 VerificationInvalid 解释成经过物理核验的失败。正文是固定历史事实模板，保留原 execution、技能版本和结果类别，明确不是当前状态或任务完成；不接收模型自由总结。

MemorySource 比较整条投影：原来源引用、作用域、类别、正文、标签、条件和结果必须完全一致。相同摘要搭配任意正文或不同 task 标签也被拒绝。投影只证明本次取得的字节；保留对象不能检测随后源文件被删除或替换。未来 IO 服务须每次重新取得并核对来源，不能用历史 Verified 缓存冒充当前源可用。

## 失败事件的显式版本

实现时发现 SkillFailed 已有领域事件但原公共事件编码缺失。增加封闭 typed 字段与验证，现场协议明确升至 1.41，握手仍要求精确版本；独立离线 EpisodeArchive 升至 3，保存新 typed SkillFailed。版本 1/2 继续解码并保留原版本，不能携带新事件；未知版本拒绝。MemoryArchive 和 Agent 协议版本不变，生成代码使用固定 protoc，生成器检查要求一致。旧归档不会通过重编码默默变成新版本。

## 来源与行为证据

测试夹具是先前实际参考学习第三版 formal-3-cue-2.pb 的原字节副本，完整 SHA-256 为 `3f0913084aa9e2a2cc6068b3737f95e65c67e57767ec865f7306ecdd5f0e298a`；没有重新执行或调用模型。独立任务关联来自原 original-task.json、stage result 与 owner 配置，原 principal 为 3、逻辑机器人为 1、技能 revision 为 3。249 项事件的原最终记录时间为 29,636,720,289 ns，使用原仿真时钟域。当前回放不是新观察，旧任务也不会因此重新获得执行资格。

新增 9 项 Agent 行为测试和 3 项协议测试，包含：

- 原 V2 文件解码、原字节重新编码不变、完整核验得到历史成功；受控独立任务 B 可以检索任务 A 的原引用。这里只证明离线索引行为，没有实际任务 B 模型调用。
- 同一源摘要下伪造正文、标签、适用条件或结果拒绝；同一 session 下重标 task ID 的引用也被拒绝。
- 原摘要、runtime/generation、版本、最终时间、设备、技能、principal/session 替换均拒绝。
- 损坏、截断与 checksum 正确但缺失因果事件的归档拒绝。
- 明确标注的 synthetic VerificationInvalid 与 SkillFailed 源保持未知物理结果；SkillFailed 实际编码保存后重解码与回放通过。
- checksum 正确且一般因果回放可通过的伪造结论仍拒绝：达标反馈写成失败、偏离一米的最后反馈写成成功；偏离反馈与失败结论一致则得到 VerifiedFailure。它们是源核验夹具，不是新物理试验。
- 新 V3 SkillFailed 事件往返通过；checksum 正确但伪降级为 V1/V2 拒绝；零 invocation 或缺失时间拒绝。

原六份 trial/formal 保存 Episode 的公共 CLI 重开是另列证据，不能替代上述结果核验，也不宣称原模型认证或新动作。[来源重开记录](../tmp/memory-source-reopen-final-2026-10-08/verification.json)记录旧源清单 14 个文件前后摘要一致、六次退出 0、每阶段 861 个事件及原 Episode/execution 关联。该记录使用补全来源结果核验后固定源码构建的 CLI，所证明的是普通因果回放及旧格式兼容，并非 CLI 独立验收了委托的 Memory 事实。

## 工程资格

固定源码在 macOS 完成格式、全仓全目标 check、严格 Clippy 与全仓全目标 test，四项均退出 0；Worker/supervisor、公共回放入口构建及固定协议生成检查也均退出 0。**1,979 项测试 / 49 组，0 失败、0 忽略**。配置实际 ONNX Runtime 与公共回放入口，未以缺少原生库或忽略项替代验收。

独立核对当前 666 个 crate 源码/资源、Cargo 输入和架构检查工具，与受测固定源码全部一致；七阶段日志摘要一致，固定源码 1,041 个清单文件在测试期间未变化。见[资格记录](../tmp/memory-source-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/memory-source-qualification-2026-10-08/independent-verification.json)和[完整测试日志](../tmp/memory-source-qualification-2026-10-08/test.log)。架构元数据检查通过 13 个 crate；没有新增依赖边。前一完整发布资格和初次中止资格的源码分别保留，最终资格在固定路径重新冻结全部输入后运行。此为 macOS portable workspace 资格，不增加 Linux、最低 Rust 版本或 excluded native workspaces 的执行资格。

初次完整资格在发现一般因果回放未重新计算普通运动结果后主动中止，见[中止记录](../tmp/memory-source-qualification-interrupted-2026-10-08/status.json)；已完成阶段不能替代最终源码资格。补全独立核验后的 9 项来源专项通过，结果夹具首次使用错误观察时刻选择器未真正修改最后反馈，修正为原最后 Observed 身份后才通过；失败未计为通过。

实现职责审视：runtime 来源/确定性投影约 337 行，Agent 原字节适配 71 行；Agent 测试约 617 行共享一份实际原源，单一历史来源核验职责，没有机械按行数拆分。平台保存接口与控制逻辑不混入这组模块。

## 后续门槛

继续组合有界非控制 IO 服务、任务期限与查询预算、源缺失/替换/超时的明确不可用结果，然后完成 ContextPacket 与 Agent 只读查询。真实独立任务 A→B 模型使用、当前观察纠错及供应商续接仍需 B9/B10 原调用与物理结果证据；本次没有新增 API、硬件或相机资格。整个愿景及阶段 B 保持未完成。
