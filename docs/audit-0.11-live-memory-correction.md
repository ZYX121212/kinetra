# 0.11 第三十八检查点：真实模型读取期间的持久 Memory 纠错与旧引用撤回

日期：2026-10-13。既有管理入口使用真实 DeepSeek Task B 的独立原失败及后续新观察/成功来源，将一条经验从 revision 1 持久更新为 2。新的真实 Task C 已交付的旧查询保持原样，随后 Context 明确撤回旧 revision；模型取得新 State 并完成两个目标/home。完整 Memory/Context/State/动作/物理来源冷回放通过。

这是**显式操作者提交纠错**的真实案例，不是模型自主写入 Memory、自动学习收益、跨地图标定或完整愿景完成。本轮没有 Rust、依赖、schema 或架构边界改动。

## 原来源与隔离仓库

复用[第三十七检查点](audit-0.11-state-window-table.md)的实际 Task B：第一次目标4执行失败，原选择几何 x=0.3m；随后同一 task/session/clock/frame 的新观察为 x=0.4m，第二次动作实际 verified success。两次完整原 World/物理来源独立存在，原 Task B 的完整模型/物理/规划记录已通过回放。

在新私有目录中按完整字节复制历史 warehouse，保留操作者选择的相同用户/逻辑机器人作用域；不修改第三十七检查点目录。新旧全部原来源 SHA 经核对，复制文件为独立 inode，来源权限与原有限读取规则保留。Task C 和后续冷读取进程有各自新的 task/session/clock；它们的 frame 不与原 B 直接比较。

实际源目录 `tmp/deepseek-memory-correction-live-2026-10-13-1791881947681138000/`。独立验证及回放目录 `tmp/memory-correction-live-verification-2026-10-13/`。同一来源在另外的预检副本中先经原管理入口核验，主实验副本在真实旧查询交付前仍为原 generation 8/revision 1。

## 显式纠错与原查询边界

新的真实 DeepSeek Task C 首次 literal 查询原失败 execution ID，实际 Available，选中唯一原 revision 1。实际工具反馈提交并交付后，外部有限观察脚本暂停**非控制 supervisor 模型进程**，确认其状态为 Ts，并确认原 Worker 状态为 S、未暂停；没有运动动作已开始。

暂停只用于可复核地安排这次行政变更。原 Worker、原任务时钟、总期限及预算继续运行；没有重启进程、建立替代 owner 或重新预约原查询。脚本在有限时间内通过现有入口提交：

```text
kinetra-worker --memory-correct-world REPOSITORY ROBOT_ID MEMORY_ID 1 ORIGINAL_B_ORIGIN ORIGINAL_B_STEP_1
```

该入口独立重开并回放原失败与新成功的完整来源，核对同实体/frame、同域后继时间、实际几何变化、原 revision 和唯一仓库写者。实际提交约 466.8ms，generation 8→9，revision 1→2，输出原因果 ID、实际发布时间及前后完整归档/来源 SHA；execution_authority=false/new_execution=false。原 MemoryId、scope、kind、created_at、retention_anchor、expires 和 tags 保持不变。

当前条目的正文和来源转为**后续新执行**的成功经验；原第一次执行仍是原失败，不能由 Memory 更新改称成功。原失败的 registered binding/origin/World 完整字节、实际 Task B 证据和 Task C 原已交付查询均未修改。

提交后保存 generation 9 的完整归档副本，再恢复同一 supervisor。原模型会话、task、clock、查询 charge 和累计 reservation 保持。Context 随后重读当前仓库，保留原 query cause/digest/charge=[1,1]，但该原 MemoryId/revision 1 变为 `Excluded / WithdrawnOrChanged`。原 query archive 和工具反馈 SHA 与交付时完全相同，没有将旧查询重写为新版本。

## 真实模型结果

| Task C 原实际事实 | 结果 |
|---|---:|
| admissions / accepted decisions / confirmed feedback | 8 / 8 / 8 |
| 原 reservation | 80,000 / 100,000 |
| 所有 reported input+output | 40,795 |
| 最大 reported input | 6,865 / 8,000 |
| 实际 physical children / verified success | 3 / 3 |
| 最终目标 / stationary | Completed / true |

原顺序为 Memory、Context、State、动作、State、动作、State、动作。模型实际收到旧条目已撤回的 Context，然后每个动作参数均绑定对应的新 State，完成目标4、目标5与原 home；最终实测 x=0.00022993576421597413m、y=0.009752394161975205m，满足原完成与停稳条件。

这些事实证明原观察/Context 与动作因果关联，不推断模型内部如何理解纠错，也不证明经验改善了任务表现。C 的当前 World 属于 C 自己的 frame，执行仍由其原本地状态和可信 Skill 路径决定。

## 冷重开与完整来源核验

Task C 结束后，其三个新经验由原路径追加，仓库 generation 9→12；纠错条目 revision 2 及完整内容保持。另一个新的实际 Worker 用新 task/session 冷打开当前仓库，查询后续成功 execution ID：命中纠错后的旧 MemoryId/revision 2 和本来就存在的该成功经验条目，二者引用同一原新执行。这是两个历史条目，不是新增两次物理执行。

新读取消耗自身一次原查询，完整查询记录冷重开与实际交付字节一致；当前 binding/origin/World 重新核验，随后零动作 Stop/停稳。该探针 provider=none/new_api_calls=0，不冒充又一次模型任务；其仓库前后字节相等。原失败与新成功的三份 registered 源文件分别与第三十七检查点原文件逐字节相等。

独立复制 Task C 的 task-root/model-root/model-close 后，44 个原模型对象、八个原 admissions/decisions/feedback 完整闭合，end CallerReturned/tail Ready；完整模型、物理以及 Memory/Context/fresh planning 联合回放全部 exit=0。旧 revision 撤回、原查询摘要、每步新状态及三个实际成功动作均核对。新只读 Worker 的独立 task-root/command/physical 回放为 Stopped、goal=false、physical_children=0。全部原证据 SHA 前后不变，所有回放 new_api_calls=0/new_execution=unavailable。

独立验证还冷解码初始 generation 8、提交后 9 和最终 12 三份完整仓库，核对原/新 revision、保留字段、前后完整归档摘要、实际新来源、原旧来源不变，以及真实模型反馈/Context 和新查询中的精确条目。凭据仅经不回显终端进入模型进程内存，未写入证据/argv，也未进入 Worker 或纠错管理进程。

## 工程状态与剩余范围

本轮 749 个编译/架构输入的集合和 SHA、Worker/supervisor 二进制均与第三十七检查点最终资格完全一致；没有 Rust 改动，因此没有把此前 2,210 项测试表述为本轮新增测试。沿用经当前源码核对的七阶段 / 56 组 / 13 crate 资格，新增证据是实际 API、管理提交、仓库重开与当前构建的独立回放。文档完成后再次核对源码、二进制和所有原来源。

本次推进同一原地图来源的持久纠错与真实查询失效；没有新增独立 mutation journal、跨文件崩溃恢复、完整三类 Memory 生命周期、自动知识写入、学习收益、动作创作、OpenAI/GPT 实际 API、真实机器人或相机验收。完整目标保持 active，继续这些原愿景要求。
