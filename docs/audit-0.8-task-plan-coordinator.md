# 有界自主子计划协调检查点

日期：2026-10-05。状态：已认可阶段A范围内实施；最终源码双平台整仓库资格通过。
本检查点不是同一持续设备的自主任务验收，也没有真实GPT调用结果。

## 实际行为与边界

新增TaskPlanCoordinator持有唯一原TaskWorkBudget，既有BoundSkillPlan和
SkillPlanCoordinator继续负责子计划绑定、原lease和非伪造ChildSettlement。
每次自主决策只封装一个primary、不带内部脚本化recovery；core增加明确
SkillPlan::single入口，原SkillPlanBuilder::finish仍要求至少两个primary。
对应计划回放接受一个非空primary，仍核对完整mapping、原typed intent、
lease与progress，零primary继续拒绝。没有修改事件布局或协议schema。

root task校验原principal/session、声明时间和原deadline。绑定消耗原运动
额度；失败后的新计划同时扣除原recovery额度，两项容量在修改前共同检查。
capability准入失败不退款、不复用旧plan身份；绑定前非法owner/期限/lease/
shape/身份拒绝没有部分消耗。首次绑定后保留有限invocation/root execution/
child execution/intent身份历史；跨root/child重用也拒绝。身份存储容量等于
原motion上限，初始化预分配，不随模型会话或计划重建。最多一个bound或
executing子计划，不暴露mutable plan、Device、执行器、网络或provider类型。

ChildSettlement来自原可信adapter；真实生产构造边界未放宽。仅cfg(test)
构造函数扩大到crate测试可见，供状态机故障fixture使用，不计作物理实验。
Child成功只使任务可以继续决策，没有TaskSucceeded设置入口；尚未实现
访问目标/固定初始home anchor/最终新测量的全任务完成判定。

取消不消费普通query额度。取消或原task/child lease到期后，新动作关闭；
active child需要owner真实Stop并后续结算，返回ExecutionId不是停稳证明。
迟到成功回执不能重新开启task；物理状态不确定进入NeedsIntervention。
完整原事件及跨重启TaskId去重/恢复仍须由后续owner与持久记录实现。

当前组件对成功绑定及其后失败的运动尝试计数。模型参数或SDK选择在绑定
前遭拒的尝试，也必须在后续owner整合中明确记账，不能把这项组件验证冒充
所有公开准入分支都已扣费。真实World子计划的原来源联合回放仍待整合。

## 验证

最终源码在Mac与固定Linux镜像分别完整执行资格；RUST_TEST_THREADS=1，
实际Worker/Supervisor与独立SDK示例预构建，固定ONNX1.23.2启用。

| 检查 | Mac | Linux固定镜像 |
| --- | --- | --- |
| workspace all-targets | 1741 passed /38组 /0 failed /0 ignored | 同左 |
| fmt/check/clippy -Dwarnings/test | 四项通过 | locked/offline check/test；镜像无fmt/clippy工具 |
| 新增协调/single/replay/联合预算case | 9项通过 | 同左 |
| 原OpenAI受控case | 15项通过；非真实API | 同左 |
| Worker /视觉case /原生matrix | 150 /83 /89标识各一次 | 同左 |
| Agent native /ONNX native | 27 /16，无跳过 | 同左 |
| 选定source/schema/model/frozen输入 | 561，前后不变 | 完全相同 |

Protoc35.1原生成DTO逐字节一致，13crate机器依赖图通过。实际Check、Run、
旧监督、公开视觉入口、独立SDK重开、原模型/部署只读重放、4096输出逐位
重现与所有原始事件核对通过。相对559输入任务预算检查点，仅10个core/
runtime源文件变化，其中2个新增协调实现/测试文件；未改Cargo依赖、schema、
控制期限、Event布局、模型或冻结输入。未把旧547输入的四线程资格算作
当前561输入的并发资格，也未宣称历史并发超时的完整原因已证明。

新增故障测试只检验协调规则；真实GPT、同一设备持续三步、自然来源到期
后模型重观察/恢复均没有在本检查点验收。最终核对OPENAI_API_KEY未配置，
没有真实API请求或真实GPT成功结果。

固定Linux镜像为
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`；
自有最终验证容器为
`188af121af374aea7e303f30606893ba63cb7de96d3fd2541513dac203d6d43d`，
已stop/rm且独立inspect确认不存在；源码/registry/native库只读、无网络、
私有IPC。原始清单、日志hash、命名场景及上述真实记录由独立校验器核对。
首次中间版本日志保留，最终验收仅引用下列v2材料。

- `/tmp/kinetra-task-plan-v2-qualified-mac.py`
- `/tmp/kinetra-task-plan-v2-qualified-linux.py`
- `/tmp/kinetra-verify-task-plan-v2.py`
- `/tmp/kinetra-task-plan-v2-qualified-final-test.log`
- `/tmp/kinetra-task-plan-v2-qualified-linux-test.log`
- `/tmp/kinetra-task-plan-v2-qualified-mac-source-manifest.json`
- `/tmp/kinetra-task-plan-v2-qualified-linux-source-manifest.json`
- `/tmp/kinetra-task-plan-v2-qualified-verification.json`
- `/tmp/kinetra-task-plan-v2-qualified-verification.log`

临时材料是本机当前可核查的工件，不宣称已发布为持久CI。

## 新增行为场景

九个新增case覆盖：明确single入口与原builder最低数不变；single原mapping/
progress回放及零primary拒绝；共享预算与跨plan/root/child身份去重；错误owner/
期限/零身份/时间原子拒绝；capability失败不退款不复用；query耗尽仍可Stop，
迟到success不重开；task/lease截止与物理不确定关闭；recovery额度不可手动
绕过且零额度禁恢复；motion/recovery任一耗尽都不能部分扣费或推进时间。

自有Rust无unsafe或生产裸unwrap。实现文件coordinator433行，预算文件
362行；单一协调职责及有限预算职责分开，测试fixture单独文件。既有
plan replay machine877行，本轮仅扩展非空单primary检查；未改变其职责，
不为行数机械拆分。依赖图和package metadata没有变化。

## 后续整合

持续Worker必须只创建一个SimMobileBase owner，跨步骤延续实际pose、时钟、
状态版本与generation；每个新决策复核原World记录、当前calibration/lease、
Intent/Command Safety，再执行并验证。Agent/协议任务投影、模型上下文引用、
原tool call与TaskID持久去重、原事件记录、World联合结算、实际返回与停稳
完成判定及真实GPT闭环尚待实施。不可重启单次入口三次替代一个持续任务。

阶段B跨任务Memory、阶段C选定真实硬件及阶段D现场视觉仍按完整愿景
分别验收。本次范围属于已认可方案，不把组件资格或旧视觉入口资格等同于
阶段A，更不缩小整个愿景为本检查点。
