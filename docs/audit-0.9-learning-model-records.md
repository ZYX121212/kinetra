# 第五十七检查点：学习任务的原始模型记录与离线核验

完整愿景保持活动。本轮沿用已认可 0.9 与现有 Runifold 非控制模型边界，在既有记录器内接通学习任务，不增加 crate、依赖、协议字段或设备权限。

学习会话显式选择 bounded-learning-v1 原记录配置。原学习 250,000 token 上限、24 轮、请求容量、原截止时间及累计保守 reservation 保持；无配置的旧导航 Root 仍按原 100,000 上限核验。新学习构造函数绑定 Task/Session，只接受发现身体、检索参考、提交候选、试演、正式执行和取消六类工具，不接受导航、Memory、Context 或技能调用。配置不是身份认证，也不授予执行权。记录版本保留原 runifold-normalized-v1，不声称原 HTTP 字节。

可信 Supervisor 的 --learning-sim 可选 --record-directory ABS_NEW_DIR；必须是新的绝对目录。Scope 从原 Worker bootstrap 的 task/session 获取，原 context 包含原 bootstrap，记录器有独立 clock。模型请求和归一化响应、接收决策、实际传给模型的工具结果及其校验沿用既有 exclusive/sync/冷重开记录器。反馈完成后才继续；录制错误拒绝继续，原清理流程停止并回收 Worker。正常结束或可封闭失败记录原 CallerReturned/CallerFailed；不完整、IO/取消中断不伪造完整关闭。Worker 仍不接收 API key。

--learning-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_DIRECTORY 只读重开封闭模型历史，要求外部明确指定身份、Root/Close、目录及学习配置。重建原消息、工具/响应/反馈关联、完整索引、时序、原累计预算。它输出 physical_feedback/task_success/real_provider=not_evaluated 与 new_execution=unavailable：封闭模型历史不等于物理结果、成功任务或真实 API 验收。学习 Worker 物理档案仍由既有 Episode 路径验证，尚未形成学习模型到原物理 Episode 的独立联合核验。

四项新模型行为测试验证 24 次受控 Discover 调用/240,000 保守 reservation、25 次调用在 provider 前拒绝，24 份原反馈/反馈校验完整关闭并重读；移除或改变配置、改变上限、缺失工具快照、注入导航工具及会话/记录器额度错配均拒绝。另有 Supervisor 参数行为测试。样本提供受控归一化模型返回，provider=none、physical_execution=false，不冒充真实研究、学习或模型动作。

全冻结七阶段与 13 crate 架构检查通过：Worker/Supervisor 和 archive example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings、workspace 全目标测试。2,289 tests / 58 groups，零失败/ignored；782 编译输入、1,211 全冻结输入，相对第五十六检查点八个既有编译文件修改、三个既有模块内普通文件新增，无 Cargo 或依赖边修改。

19 个独立脚本串行通过。新增独立核对 122 份原模型记录，以外部 Root/Close 和 task/session/clock 通过公开入口重读原 24 次/240,000 reservation。错误 Task、错误 clock、未知配置、截断 Root、缺最后工具反馈五类副本拒绝；原文件 SHA 不变。受控工具结果明确为 fixture，不能据此认定模型实际观察物理设备。保留此前真实 DeepSeek Knowledge/进度模型、Memory/Context/planning/physical、容量失败、到期清除、来源回收及失败学习 Episode 的复核，均未重新调用模型或驱动历史设备。

首次本轮完整检查在既有 Memory 容量测试失败：三次原已收费尝试均未到预期 Capacity 结果。保留完整失败日志；同一冻结源码和期限/容量/重试限制三次单项复核全部通过，再次冻结执行全部七阶段。根因未确认，不把单项通过当首次全仓通过，也未修改 Worker、放宽预算或测试判据。原第五十五检查点视觉 Deadline 失败、三次同源码/限制复核和未确认根因继续留存，本轮通过不改写历史。零新 API；没有本轮真实学习模型资格。最终目录 tmp/learning-model-record-qualification-2026-10-15-r2/，以 qualification.json、learning-model-verification.json、independent-verification.json、checkpoint-summary.json 为准。最终文档更新后再次核对编译输入和三个核验二进制 SHA。

下一步是学习原模型与原 Worker/物理 Episode 的独立联合核验、真实模型记录任务，以及失败经验跨任务检索和迁移。部分失败停顿样本、视频理解、训练、实机及完整愿景均未完成。
