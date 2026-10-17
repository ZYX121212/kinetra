# 第六十检查点：显式已停稳失败经验投影

完整愿景仍 active。本轮继续 0.9 的失败经验基础，补齐原始平面运动失败的可验证 Memory 投影与冷重开查询。没有把新记录直接接入学习模型或宣称 L3 迁移完成，也不把单段失败变成整段舞蹈结论。

## 实现与边界

原 AgentMemoryEpisodeReader::decode 和普通/World 投影保持原行为：普通终止失败仍是 UnknownRecording，不自动升级旧记录。新增显式 decode_stopped_motion 与 Runtime from_stopped_motion_events。沿用原独立 MemoryEpisodeBinding，由 Agent 字节入口先核对整份源 SHA、runtime/generation、Episode/execution、schema、原 task/principal/session/skill/window、device 和完整 causal replay。Runtime 事件入口的调用者仍须先完成原字节/digest/header 关联，不能只靠事件列表认证源。继续以 MotionChildSettlementAdapter 要求 VerifiedFallback；失败/中断终止必须与原 Stop action、ACK、同设备实际观察和 FallbackVerified 对应。借用原 MotionVerifier 对 Stop ACK/实际观察重新计算，要求实际速度精确 stationary、原验证结论为 Verified；用实际 pose 作为 Stop 验证目标，不称已到达原动作目标。取消、普通成功、未确认物理结果、缺少或矛盾证据均不能变成这种失败事实。

新事实使用独立 stopped-motion-v1 标签，加原 episode 标签。严格来源检查将该格式与旧普通记录分开；既有格式不被新代码重新解释。文本由原事件确定，保存原 execution、技能 ID/修订、原目标/坐标系、失败/中断原因、实际停止设备/姿态/观察时刻及独立委托 body version。浮点字段使用固定 17 位科学记数，不替代原二进制 IEEE 数据。原 SourceReference 保留完整 task/scope、原 digest/schema/version/时钟与最后源记录时刻；Memory 保留期是另一独立 civil-clock 策略，不刷新物理观察。输出明确“不是当前状态、任务完成、已学会技能或执行权限”；world_selection 为空。

库层不拥有文件、服务、模型后端或设备，不加 crate/依赖边。同步解码、重放和经验创建只能放在普通非控制工作线程。任何新候选和再执行仍需当前身体/状态、原授权与全部可信检查。

增加既有 Agent examples 内的只读 stopped_experience 入口：明确提供 Episode、独立 UnknownRecording 关联元数据、runtime/generation/device 与独立校验参数。拒绝拿查询事实快照当关联元数据，不从源或模型推导校验容限。读取有限原字节、输出投影，不启动 Worker、调用 API、发布 Memory 或驱动设备。SHA/格式和外部选择不认证生产者或身体，输出 producer_authentication=not_evaluated。

## 来源与验证

五项新行为使用第五十九检查点真实 DeepSeek 任务第一份失败试演的第二段原 Episode，原 SHA 6eb62cc2a695ea40a7e536e1ccfb9b801f0796befa71704c79c850d354745913、467 events、Policy/DeadlineExceeded。原终止记录时刻 8,505,413,665ns、原停止观察 8,495,413,665ns 和原失败发生 8,485,413,665ns 分别保留，不混为新的观察。旧解码仍 Unknown，新格式才给 VerifiedFailure。该标签表示已终止单段失败且原停稳得到验证，不证明整个任务结果或后续仍保持停稳。

将实际源投影放入有限 MemoryIndex，完整 MemoryArchive 编码/冷重开后，由独立 task/session/时钟的测试任务 B 查询。原 task A、时钟、digest、条件不变；body version 2 查询排除原 body 1 经验。错误 expected revision 的删除拒绝，正确删除后再次编码/冷重开得到 revision 2 墓碑、空查询，原 ID 不可复活，原 Episode 未改写。任务 B、逻辑 robot=77 和 civil retention 0..100ns 都明确为接口级 fixture；这不是实际模型检索、生产持久单写者仓库、真实长期保留策略或改变身体后的成功迁移。

另对更新 checksum 的伪造移动观察/外设备、未验证 fallback、截断/缺末源、伪造成功事实与旧标签做拒绝验证。实际速度 0.001m/s 即使低于配置容限，也不能冒充精确停稳。旧九项原 Episode 来源行为继续通过。

七阶段和 13 crate 架构验证通过：Worker/Supervisor、两份 Agent example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings 和全目标测试。2,301 tests / 60 groups，零失败/ignored；788 编译输入、1,221 全冻结输入，三个既有编译文件修改、四份普通文件新增（含一个原数据 fixture），无 Cargo、依赖、控制器、模型权限或协议格式改动。新构建 stopped_experience 只读入口加入核验二进制，四份二进制 SHA 最终复核。

22 个独立基线核验脚本通过。新增核对五份私有保存文件：原 Episode、初始/删除后 MemoryArchive、独立来源关联和确定性投影正文。核对来源 task/scope/schema/时钟、真实 target/实际姿态的原二进制比特、零速度、冷删除墓碑。公共 stopped_experience 入口原源重开得到同一正文；九类独立错误（runtime、generation、device、零 ID、NaN 配置、查询事实冒充关联、截断源、源时间错配、技能修订错配）非零拒绝，原文件 SHA 不变。原源取自已有真实任务，本轮 API=0、重放新执行=0；受控 B 查询不能称为新真实模型学习。

既有真实 Knowledge/进度模型与完整查询/规划/物理、容量失败、到期清除、Source GC、失败学习原 Episode、原预算继续资格及两份旧真实学习失败都用当前构建串行复核。旧视觉 Deadline 和旧 Memory 容量首次失败、同源复核和未确认根因继续保留。本轮日志/脚本不修改这些旧结果。

最终目录 tmp/stopped-experience-qualification-2026-10-15/，以 qualification.json、stopped-experience-verification.json、independent-verification.json、checkpoint-summary.json 为准。文档落地后再复核全部编译输入、源文件和四份核验二进制 SHA。

## 尚待完成

这一步提供已验证停稳的原单段失败事实，而非完整学习经验：参考内容/不可变候选/完整试演或正式过程的联合来源格式、来源注册与生产仓库发布/每次查询冷重查、模型 read_memory 路由，以及真实第二任务在改变身体限制后自主检索并重新验证仍要继续。旧未知记录也不自动升级成新事实。跨任务模型经验迁移、部分失败停顿、视频、训练、实机及完整愿景未完成。
