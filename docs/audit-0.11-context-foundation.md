# 0.11 第八检查点：有界上下文契约与原任务组装

本检查点实现认可方案中 ContextPacket 的领域数据和可信非控制组装，保留原任务目标、执行进度、执行中的子计划、观察、能力、最近回执与历史经验。它不代表完整 B8、模型使用或全愿景完成。工程资格已完成，结果见下方固定源码记录。

## 原任务、计划与当前状态

ContextPacket 保存原完整 TaskDeclaration、MemoryScope、ContextId、组装时刻及原累计用量。ContextAssembler 只由可信原 TaskPlanCoordinator 调用；模型不获得 owner、设备、执行许可或权限。计划引用保存原 SkillRunIdentity、子执行、intent、capability 和原 World 目标，计划时间不刷新；计划目标和当前观察分开。plan_version 表示原已准入动作次数，不冒充供应商计划版本。

进度由原有有限 journal 投影。只有原 GoalAccepted 与对应原子动作匹配才计入已访问目标；子动作成功并不自动等于目标完成。Bound/Executing 必须保留原活动计划，Stopping 独立于物理停稳。

机器人反馈支持 Motion、Joint 与 Gripper 标量快照，保留来源、版本、时间和有效性。Motion 的地图位姿与身体速度可以使用各自原坐标系，不假装已变换。World 同时标记时间、坐标、置信度和场景一致性；未知、过期、低置信或场景变化的条目保留明确状态。能力只携带语义可用性、健康、生命周期、模式和配置约束。bulk 仅保存原描述符，测试覆盖 4 GB 载荷长度而不复制载荷。

## 有界选择、计费和时限

来源 World/能力各最多扫描 256 项；快照最多 8 项 World、8 项能力、4 项最近回执、8 项 bulk 引用和 8 项历史记录。World 优先保留显式冲突、活动计划目标、未访问目标和 home，其余按稳定身份选择；遗漏数独立保留。原 journal 最多 403 条。

每次组装使用原共享 StateQuery 额度。已付 Memory 查询保留原 subset/总查询序号，不能凭输入创造用量。原 owner 保存最多 128 个 ContextId，重建 facade 不退还失败尝试或复用已计费身份；不宣称跨进程耐久去重。停止继续沿独立可信路径。组装时限取原剩余窗口与本机 100 ms 的较小值，最后用单调 Instant 拒绝迟到结果。来源回调必须是已捕获的有界非 IO 检查；故意休眠的负例只验证最后拒绝，不是实时调度或允许阻塞控制的证据。

64 KiB、输入 8,000 token、输出 2,000 token 和原任务累计 100,000 token 在此声明为 adapter 必须遵守的契约；本阶段尚未实现 Context 编码及供应商 token 计量，不能据此宣称这些预算已完整执行。

## 历史与当前来源

历史查询保留原 cause、schema、完整摘要、读取时刻和已付用量。组装对照当前提供的同作用域 MemoryIndex：被移除或 revision/正文/来源改变的记录只保留 ID、revision 和排除原因，不保留旧正文，也不调用旧来源。条件变化、保留到期、保留时钟回退/不确定和来源 Missing/Corrupt/Unchecked 分开处理。当前 generation 不能倒退。该检查只针对已捕获的当前仓库视图，尚不证明经过传输后仍为最新持久仓库。

Contradicted 必须由可信显式比较绑定到当前有效的独立 World 观察。组装不从模型文字推断冲突，不自动写新 Memory revision，也不将历史经验变为当前观察。

不同归档不能重复同一 child 执行身份，拒绝发生在来源回调之前。最近四条回执依据原 journal 的 ChildSettled 窗口匹配原任务、作用域、child、结果、原 settled_at 和 adopted_at。原物理来源 recorded_at、原 sealed child 的 settled_at 与原任务 journal 采用结果的 adopted_at 分别保留；物理来源可早于结算及采用时刻。来源缺失、损坏、未核验分别计入缺口，不拿更早的回执补成最近事实。回执来源检查是已捕获的独立有界接口；受控夹具不等于新物理执行或生产 Episode IO 接入。

## 行为证据

专项测试覆盖完整绑定、原时刻、四维观察状态、三类机器人反馈、能力限制、有界选择/溢出、bulk 引用、原用量与 ContextId 不退款、Stop 独立、源缺失/损坏/未核验、移除/纠正/保留变化、显式冲突、最近回执窗口和原活动计划。

Agent 测试使用已保存 Motion Episode A 的独立核验投影，经原查询记录严格编码/解码和完整摘要核对，将实际 A 来源装入任务 B 上下文。原 A 时刻、B 身份和原已付查询量保持一致。B 没有当前 World/机器人观察、物理动作或供应商调用；此证据只支持只读历史接入，不能替代 B9 真实跨任务模型使用。

## 工程资格

macOS 固定源码完成 Worker/supervisor 构建、公共回放入口构建、协议生成检查、fmt、全目标 check、严格 Clippy 和全目标 test 七阶段，全部退出 0。**2,045 项测试 / 53 组，0 失败、0 忽略**；本批新增 26 项上下文行为测试。实际配置 ONNX Runtime 与公共回放入口；13-crate 架构元数据通过。

当前与固定副本编译输入集合均为 692 项，逐 SHA 完全一致；固定副本 1,072 项完整输入在检查期间未变，七份日志摘要一致。此前查询 wire 检查点的 1,060 项完整固定输入已另行保留并逐摘要核对。本批改变 20 项编译输入，Cargo/依赖声明不变。见[资格记录](../tmp/context-foundation-qualification-2026-10-08/qualification.json)、[独立核对](../tmp/context-foundation-qualification-2026-10-08/independent-verification.json)、[完整测试日志](../tmp/context-foundation-qualification-2026-10-08/test.log)和[检查点摘要](../tmp/context-foundation-qualification-2026-10-08/checkpoint-summary.json)。实际归档损坏/权限错误下的 Worker 停止组合再次通过，两个原日志标记核对。首次固定资格的三项新测试发现原 child 结算时间与任务 journal 采用时间混用，失败记录和完整输入另行保留，见[原失败资格](../tmp/context-foundation-failed-receipt-qualification-2026-10-08/qualification.json)。修正后独立保留来源、结算和采用三个时间，并增加伪造采用时间拒绝，再重新执行全部七阶段。早期局部编译/Clippy 问题也在最终资格之前修正，未放宽检查或删除失败测试。

没有新增 crate、依赖或依赖边。源码留在已认可的现有领域/运行时模块；领域观察、历史、活动计划及运行时历史复查、原 owner 计费分别使用普通辅助文件。Context 主契约超过 500 行经职责检查仍是单一有限不可变快照的验证/访问接口，没有因此机械拆 crate。

## 后续验收

继续完成独立版本 Context DTO/归档、完整实际字节和 token 上限、原因果记录与独立重开，再接可信只读路由、非控制 IO 及模型工具。查询/context 副本的完整删除保留仍需 B6；真实场景纠错及新 revision 需 B5；真实 A→B 模型使用需 B9；必要供应商续接和原累计预算需 B10。当前没有新增真实 API、实机、相机、Linux/最低 Rust 或 excluded native workspace 资格。全愿景目标保持进行中。
