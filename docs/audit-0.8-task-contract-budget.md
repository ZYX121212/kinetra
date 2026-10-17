# 自主任务声明与累计预算检查点

日期：2026-10-04。状态：已认可阶段A范围内实施，双平台整仓库资格通过。
这是任务协调的基础组件，不是持续设备、多步骤自主任务或真实GPT完成验收。

## 实际实现

core既有semantic职责增加task模块和TaskId：不可变TaskIdentity、TaskLimits、
VisitAndReturnGoal、TaskDeclaration与具名TaskContractError。core仍没有
provider、network、async、simulation或device实现依赖。身份拒绝零值；原
时间窗口半开，异时钟/声明前时刻保留原TimeError，达到或超过deadline拒绝。
目标最多8个不同非零entity及一个不同home，不规定模型行动顺序；原预算
不足以访问全部目标并返回时拒绝，不截断目标、延长期限或隐式增加额度。

默认候选限额是6个motion attempt、2次recovery、24个model call、48次state/
progress query。类型化limits具有固定上界；zero recovery允许，其他活跃
预算不能为零。声明本身不认证用户，不续session/许可，不生成动作或成功。
Home目前仅为声明的实体ID；持久task owner还必须保留初始实际位置的固定
anchor并核对home映射，不能凭home ID或一段模型文本证明返回原起点。

runtime在批准的semantic/autonomy职责内新增TaskWorkBudget、TaskWorkKind、
TaskWorkReservation及TaskBudgetError。原TaskDeclaration由budget持有，
只有只读借用；四类计数使用固定四个u16，不按conversation或plan revision
重建。reserve先核对原task窗口和单调时间，成功消耗一个原预算；下游失败/
丢弃reservation不退款。容量/时间拒绝不增加计数，也不推进时间锚点。
reservation不实现Clone/Copy、保持原TaskId和deadline，但不是ExecutionPermit。

组件没有reset/refund、provider IO、Device、Stop、physical receipt或任务
完成设置接口。它也不单独保证active-step互斥、持久化去重、旧ID重开拒绝、
任务终态关闭或原session当前有效；这些由后续coordinator、registry和owner
组合实现。取消/Stop不能被普通查询额度耗尽阻塞，需要独立的critical路径。

新增目录/模块在已获明确认可的方案范围内，不新增crate或生产依赖。core
任务文件385行、runtime budget文件267行（本检查点资格源码），职责分别是
纯领域声明及固定累计预留。没有把它们塞入provider/state/CLI中，也没有
重写现有sealed SkillPlanCoordinator；真正多步组合仍待实施。

## 行为验证

六个新增case分别验证：原exclusive lifetime/异时钟/原身份；goal空集、零值、
重复、home冲突及8/9容量边界；预算不足不得缩减goal；模型失败/recovery不
返还预算；exhaustion/backdating/expiry原子性与原因链；motion/query独立有限
计数。它们是声明与计数行为测试，没有模型、设备或TaskSucceeded证据。

两端在固定原生ONNX1.23.2启用、RUST_TEST_THREADS=1、原Worker/Supervisor/
独立SDK示例预构建后完整资格：

| 检查 | Mac | Linux固定镜像 |
| --- | --- | --- |
| 全workspace all-targets | 1732 passed /38组 /0 failed /0 ignored | 同左 |
| fmt/check/clippy -Dwarnings/test | 四项通过 | locked/offline check/test；无fmt/clippy工具 |
| 新OpenAI protocol/binding受控case | 15项通过 | 同左 |
| 新task声明与预算case | 6项通过 | 同左 |
| Worker/native视觉/原生matrix | 150 Worker、83视觉、89标识各一次 | 同左 |
| Agent native /ONNX native | 27 /16，无跳过 | 同左 |
| 选择的source/schema/model/frozen输入 | 559，前后不变 | 完全相同 |

Mac Protoc35.1全部原生成DTO逐字节一致，13crate机器图检查通过。两端实际
Check/Run/旧监督/公开视觉入口及独立SDK重开、原始模型/部署重放、4096输出
逐位重现、所有原事件核对保持通过。新core/runtime类型未改变原schema、
Event布局、控制期限、模型、载荷或依赖；相对556输入适配器检查点仅八个
core/runtime源文件变化，其中三个新文件，其余为既有模块/id/lib窄出口。

Linux沿用固定镜像
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`，
readonly源码/registry/native库、无网络、私有IPC。自有容器
`158386a822ef4eca17339569f9d420800a39be3bc666b72bc2e41e853abd2680`
已stop/rm并独立inspect不存在。没有把先前547输入四线程测试算作本轮559
输入并发资格，也不宣称历史并发超时完整原因已证明。

## 原始材料

- `/tmp/kinetra-task-budget-qualified-mac.py`
- `/tmp/kinetra-task-budget-qualified-linux.py`
- `/tmp/kinetra-verify-task-budget.py`
- `/tmp/kinetra-task-budget-qualified-final-test.log`
- `/tmp/kinetra-task-budget-qualified-linux-test.log`
- `/tmp/kinetra-task-budget-qualified-mac-source-manifest.json`
- `/tmp/kinetra-task-budget-qualified-linux-source-manifest.json`
- `/tmp/kinetra-task-budget-qualified-verification.json`
- `/tmp/kinetra-task-budget-qualified-verification.log`

原始清单、日志hash、命名场景、真实入口原档案、完整source不变与容器回收
由独立校验器核对。临时工件是本机当前可核查材料，不宣称已发布为持久CI。

## 后续必须达到的状态

同一设备跨步骤保留真实pose/velocity、World freshness与original版本；
复用有界SkillPlanCoordinator/ChildSettlement建立新子计划，原task累计预算
保持；任务完成仅由真实新观察、逐次物理receipt和固定home anchor判定；
source/physical/task/model关联记录可独立重开，离线回放不再驱动设备。
模型HTTP和IO不进入控制，active动作互斥、critical Stop独立、云端失败不
续旧许可。必须再完成真正GPT正常/一次反馈恢复/越权/expiry/duplicate/
timeout/cancel/loss验收，当前API key未配置，尚未发生真实OpenAI调用。

完整愿景及Memory、实机、现场视觉仍未完成。工程方案认可已解除结构门槛，
本检查点不把持续模型任务等剩余事项重新包装成另一次无必要认可请求。
