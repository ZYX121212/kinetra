# 0.8 持续仿真逐步 World / 物理档案检查点

日期：2026-10-05。属于已认可0.8的Worker持续仿真及protocol既有recording职责。
没有新增crate、依赖、公共监听服务或模型设备句柄。

## 本次实现

明确机制入口：

```text
kinetra-worker --autonomous-sim-check --evidence-directory NEW_DIRECTORY
```

目录须为调用者控制的新本地目录，create_new语义拒绝已有或部分目录；权限
0700，原任务起点origin.pb与逐步step-N.pb为0600。目录创建后同步父目录，
动作前按原起点归档流程同步、关闭及独立重开origin.pb。默认、取消和仅存
起点的旧入口输出保持原样。

三个固定资格刺激仍在同一SimMobileBase上运行；每步真实物理结束、原World
联合结算和goal处理结束后，且下一步query/plan/dispatch之前，将该步完整
物理Episode及当时完整World来源前缀合并为已有WorldEpisodeArchive格式。
因此源前缀依次包含4、8、12个原事件；不会把第三步未来来源补入第一步档案。
物理事件保持原Execution/Episode/sequence、原提案、ACK、观察和验证事件。
运行时原事件丢失、计数不完整或未结束的active slot都拒绝档案发布。
World数量来自原recorder.next_sequence，物理数量取原生产事件的末sequence
加一；完整原迭代器、无丢失检查与archive连续序列校验共同拒绝删减。

每步按create_new(0600)、write/flush、文件sync、目录sync、关闭及独立重开
顺序处理。比较完整canonical档案字节，并用独立本地profile/verifier对重开
档案执行WorldChildSettlementAdapter联合因果重放；所得原提案、原ACK、反馈
及可信settlement必须与实时结算的原outcome一致。成功才推进已写入数量。
不覆盖原文件，不吞掉IO/编码/因果错误，不在失败时再开始下一步。

持久化和重放没有进入actuator tick，也不与模型/网络等待混在控制循环中。
记录发生时该步已验证停稳；写入失败使明确资格入口退出。文件系统sync成功
不等价于所有介质的普遍断电耐久保证。失败保留已生成文件，不能当作整体
成功；当前没有完整root journal的终态seal或跨进程恢复许可。

## 行为证据

新增真实Worker进程场景：
`actual_worker_reopens_each_original_world_physical_child_and_rejects_source_substitution`。
实际运行同一设备三动作，独立打开起点和各World/物理档案，核对private权限、
canonical字节、同runtime/generation、递增完整来源前缀、不同子执行、原task
principal/session、原时间顺序/截止、同device、停稳和原home目标。最后实际
返回实测home；模型不存在，不把这视为自主规划。

测试同时验证逐档案腐坏/截断拒绝与已有目录拒绝覆盖。特别构造第二步物理
事件配第一步World来源的档案，重新编码得到合法checksum：结构解码接受，
但因缺少该步原World版本，独立因果重放拒绝。替换独立验证frame也拒绝；
校验和与结构完整并不能代替原来源和可信验证配置。

## 最终资格

完整固定副本 `/tmp/kinetra-task-evidence-source` 共939个复制文件，独立逐项
摘要复核未改变。Mac和Linux的590个所选源码/schema/模型输入一致，且在各自
检查开始至结束均不变。Mac整仓库fmt、check、clippy（警告视为错误）、test
四项通过；固定Linux镜像运行check与test，不声称运行其未安装的fmt/clippy。
两端各1797项测试、43组，零失败、零忽略，新增真实归档/重开/来源替换场景
在两端均通过。

原91个native标识各出现一次；原SDK/native重开、4096项概率位、原事件检查、
旧Check/Run/公共监督入口与13类回执故障资格保持通过。Linux资格容器退出、
回收且独立确认不存在。独立复核结果位于
`/tmp/kinetra-task-evidence-qualified-verification.json`；原测试日志为
`/tmp/kinetra-task-evidence-qualified-final-test.log`和
`/tmp/kinetra-task-evidence-qualified-linux-test.log`。

另外真实执行明确新入口，保留原档案于：

```text
/var/folders/mj/dxp1010924v324nnl4ly_w580000gn/T/kinetra-task-physical-originals-ymrbj1d6/recording
```

独立原字节检查确认checksum、原runtime/generation/clock、逐事件连续sequence、
不同子Execution/Episode、1155/1331/1155个原物理事件及4/8/12个来源前缀，原
文件摘要全部不变。该次数值是本次真实主机调度下的记录，不是固定生产计数。
检查结果：`/tmp/kinetra-task-physical-originals-inspection.json`；这是原表示层
检查，物理/World因果证明另由runtime联合重放与重新checksum的敌对来源
替换测试提供。它不提供来源认证或整体任务日志完整性。

最终与共享工作目录比较时，下列3个舞蹈试演文件继续变化，无新增所选文件：

- `crates/kinetra-runtime/src/semantic/dance_trial.rs`
- `crates/kinetra-worker/src/autonomous_sim/dance_trial.rs`
- `crates/kinetra-worker/src/autonomous_sim/dance_trial_tests.rs`

本次4个归档实现/测试文件仍与固定副本一致。1797项通过适用于已固定合并
版本，不能推广为当前整个共享目录的资格，也不把受控模型测试视为实际
GPT/DeepSeek验收。此前SDK/起点检查点的历史失败或源码漂移记录保留为历史。


## 未完成的原范围

输出明确保留model=none、task_journal=false、task_acceptance=false。
本次是完整任务日志需要关联的原物理/World档案基础，不是完整TaskId绑定的
预算/计划/查询/模型context/response/call/去重/恢复/ACK总账。文件集合没有
整体终态/数量seal，不能因存在三个文件便推导任务记录完整或可信任务完成；
停止/失败/提交前拒绝等路径的全任务记录和跨进程独立任务因果重开仍待整合。

阶段A真实模型自行查询、选择次序、过期后自行新查与恢复、生产任务监督/SDK
协议仍需验收；B Memory、C实机、D现场视觉、0.9学习及全部愿景保持原范围。
其他并行工作中的舞蹈试演和Runifold改动属于固定合并源码测试覆盖，不能由
此检查点推断其真实模型、持久完整记录或全部愿景已通过。


## 后续原转换记录及当前比对（2026-10-05）

[任务转换记录器检查点](audit-0.8-task-transition-journal.md)补上runtime内的
原预算、计划、准入、结算及goal历史保留。固定合并源码双平台各1811项/43组
通过；最终591个所选当前输入与验证版本完全一致。此前3文件漂移是当时的
真实结果。本次仍不提供完整任务日志持久重开或实际模型闭环验收。
