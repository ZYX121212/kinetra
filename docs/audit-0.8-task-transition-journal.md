# 0.8 原任务协调转换记录检查点

日期：2026-10-05。属于已认可0.8 runtime semantic/autonomy原任务总账与
结果评估职责，不新增crate、依赖或provider/device边界。

## 实现与范围

TaskPlanCoordinator现拥有只读TaskJournal，固定保留原完整TaskDeclaration。
每条TaskJournalRecord有原连续sequence、原decision/received时间及类型化
TaskTransition。没有公开append、reset、refund、改声明或构造已接受record
的接口；公开payload enum是证据表示，不提供动作许可或物理证明。

记录覆盖已接受非运动预算reservation（七类类别中的非绑定工作）、原完整
受支持单primary绑定（完整descriptor、SkillRunIdentity、typed intent/capability/
reservation、原lease、motion/recovery累计ordinal）、原能力availability与完整
activated proposal、retired admission refusal、原sealed child settlement及完整
terminal subplan receipt/ledger、实际deadline/lease phase转换、已接受Stop、
原goal evaluator接受的子Execution/Intent及Ready/Completed判定。motion和
recovery仍由同一次原绑定原子扣费，记录失败/恢复不使额度或身份重置。

GoalAccepted只由原goal evaluator调用的私有入口产生，并不以语言、ACK或
停稳代替全目标证明。原物理/World档案仍须用独立profile/verifier联合重放；
读取journal或出现Completed字段本身都不是独立因果证明或认证。

存储在startup按原TaskLimits预分配Vec容量；append先检查原逻辑容量，不
重分配或覆盖已有数据。容量为七类预算总和 + 4×motion_attempts + 3，现有
全部最大合法声明为403条（272 + 128 + 3），通常SIMULATION为107条。
计划metadata复制、terminal ledger复制发生在原semantic绑定/结算工作中；
控制时间观察和Stop追加不分配存储，也不做文件/网络/model等待。

新预算、绑定、激活和goal接受需要剩余完整记录槽。容量不足时不消耗新
预算或追加虚假goal completion；实际丢失单独锁存，旧记录不覆盖，后续
新决策不能继续。Stop及原物理settlement不被记录问题阻断，即使它们的
新记录不能保存，也保留原物理账和记录失败的区别，不能声称联合日志成功。

重复no-op时间观察/Stop不堆积记录。原父计划的stopping cause保持不变，
不能因后续poll跨过lease边界就改写最初的取消原因；真正的deadline/lease
转换保留原父phase。所有失败外部请求、重复请求及no-op poll不是这里的
完整ingress记录，原typed拒绝原因仍由既有返回错误链保留，尚未复制到日志。

## 行为证据

四个runtime受控fixture场景覆盖：

- 原查询、完整绑定、联合运动/恢复charge、原准入拒绝、后续activation、原
  settlement delivery时间、完整子ledger以及原Stop reason的连续记录；
- 原exclusive lease转换与停止原因不被no-op polls改写；
- 私有敌对retention满/丢失注入后，新决策被拒绝，旧首记录保留，Stop及
  settlement仍可完成账务，producer count与丢失分别可观察；
- 所有最大合法预算预分配403槽，224次非motion/recovery预算原次序保留；
  exhaustion/backdating不产生假record，满容量绑定不扣motion，满容量不能
  设置任务Completed。私有故障注入不是实际设备停止证据。

另一个Worker场景使用真实同一SimMobileBase和原World/物理联合outcomes，
按5→4→6机制资格次序实际执行，核对三步共15条原记录：每步查询、原绑定、
原activation、原完整child settlement/receipt、原goal事实。原typed World intent、
身份、motion ordinal、receipt及时间都关联到实际outcome；只有最后一步
GoalAccepted为Completed，model调用仍为零。这是实际仿真记录行为，不是
真实GPT自行选择次序或生产任务通信验收。

## 最终资格

固定完整源码副本 `/tmp/kinetra-task-journal-source` 含942个复制文件，独立
逐项摘要确认未改变。Mac与Linux的591个所选源码/schema/模型输入一致，
各自检查开始至结束均不变。Mac整仓库fmt、check、clippy（警告视为错误）、
test四项通过；固定Linux镜像运行check与test，不声称运行其未安装的fmt/
clippy。两端各1811项测试、43组，零失败、零忽略。

四个新runtime retention fixture与一个真实持续Sim transition场景均在两端
通过，原91个native标识各出现一次。原SDK重开、4096项native输出位、原事件
检查、旧Check/Run/公共监督入口与13类回执故障资格保持通过。Linux验证容器
退出、回收，并由独立复核确认不存在。

独立复核结果为 `/tmp/kinetra-task-journal-qualified-verification.json`，
原测试日志为 `/tmp/kinetra-task-journal-qualified-final-test.log` 和
`/tmp/kinetra-task-journal-qualified-linux-test.log`。最终与共享工作目录比对时，
所有591个所选输入相同，无新增/删除/变化；因此这一次比对恢复了所选当前
合并代码与资格版本的一致性。此结论有比对时点，不保证未来并行修改也已
通过。此前原物理/起点档案检查点的源码漂移记录仍保留为历史事实。

合并资格包含其他认可工作中当时的Runifold和舞蹈试演代码，但测试通过不是
实际GPT/DeepSeek、完整持久任务记录、Memory、实机或全部愿景验收。


## 下一项原工作

此处完成owner-local accepted transition retention，不是持久完整TaskJournal。
还需将原task完整转换、原预算/计划及终态、模型身份/context/response/call/
工具参数与去重、拒绝/恢复和逐步物理/World archives作显式有界编码、同步
及跨进程独立因果重开；记录完整性/物理结果/进程收尾分别判定，重开不能
恢复旧许可或驱动设备。现有物理资格入口继续明确task_journal=false。

阶段A真实模型正常与自主恢复、B Memory、C实机、D现场视觉以及0.9学习仍
保持原验收范围，此检查点不缩减或完成全部愿景。


## 后续历史重放检查点

2026-10-05新增[原任务历史重放验收](audit-0.8-task-journal-replay.md)，使用独立
原契约/home和原封闭物理结果重新产生并比较每条accepted转换，保留原反馈时间和
累计预算。它是运行时历史因果重建，不是完整持久模型/任务journal；后续固定源码
资格与本页当时591项当前一致的历史资格分别记录，共享目录后续学习变化未混入。
