# 0.8 原始任务起点持久档案检查点

日期：2026-10-05。属于已认可0.8 protocol recording/schema和Worker持续仿真
资格职责；不新增crate/依赖/公共socket，也不改动core/runtime的依赖方向。

## 实现

TaskOriginArchive version1保留原runtime/generation、完整canonical任务声明，
实测起点的device、地图pose frame、机体velocity frame、6个浮点标量、原
observed_at、state version/source和原valid_until。地图位置和机体速度分别
保存，不能为了同一字段格式强迫两个frame相同。标量采用显式optional
presence，保留IEEE正负零，缺失不能默认为零/停稳；NaN/Infinity/非法heading
继续走原领域解码拒绝。

完整checksum envelope最多4096字节；读IO最多上限加一个哨兵字节。外层/
内层canonical Protobuf和SHA256拒绝未知/重复字段、截断与腐坏。内嵌task
继续使用原1024字节/完整目标与7类预算校验，不裁剪字段。Snapshot只在原
声明时刻检查fresh，历史重开保留已经过去的expiry，不续原反馈、许可或
任务。非零source/version/device/frame和原snapshot/observation时间一致性
必须成立。

checksum不是来源认证，runtime/generation/source也只是原引用；合法新
generation配重新checksum仍能结构性解码，测试明确展示这一边界。可信
重放调用者必须独立绑定原scope/声明/验证配置。记录没有完成字段、执行
handle或重放动作API，不证明当前反馈新鲜、任务成功、实机或Memory。

Unix publish_new在调用者独占可信目录内create_new(0600)，write/flush，
sync文件与目录，关闭、独立重开并比较完整canonical原字节。已有完整或
部分文件均不覆盖，任何失败保留已创建内容与原IO阶段/原因。成功仅证明
这些文件系统操作，不能笼统保证所有设备断电耐久。所有IO在普通启动工作
中发生，尚未产生query/plan/dispatch；不是actuator tick或AI等待。

Worker明确机制入口--autonomous-sim-check --origin-archive PATH在原唯一
Sim owner启动后、任何动作前存档原Goal home；记录失败直接退出，没有
继续动作。之后仍按原固定资格刺激在同一设备执行三动作，输出同时保留
model=none、task_acceptance=false和task_journal=false，不能代替模型规划。
原默认/取消机制入口保持原输出。进程级新测试独立打开真实档案，核对
起点/50ms原home窗口/2目标/6motion、三动作成功及再次执行拒绝覆盖。

新增6个protocol行为场景覆盖signed-zero全值重开、逐字节腐坏/逐前缀
截断/未知重复字段、重新checksum后的非法anchor/标量/版本、结构性来源
与认证区别、有界IO及write/flush原错误、真实文件sync/close/reopen/0600
和完整/partial文件拒绝覆盖。实际Worker原起点测试发现并修正了误将地图
与机体frame要求相同的问题；这没有放宽任何物理控制/目标完成门。

## 最终资格

固定完整源码副本位于 `/tmp/kinetra-task-origin-source`；复制清单包含933个文件，
独立复核逐一核对复制内容。双平台的585个所选源码/schema/模型输入相同，
且各自从检查开始到结束均未改变。Mac通过整仓库fmt、check、clippy（警告
视为错误）、test四项；Linux固定镜像通过check和test，未声称运行镜像中
未安装的fmt/clippy。两端各1792项测试、43组，零失败、零忽略。

新增6个protocol场景和1个真实Worker进程场景两端均通过。原91个native
标识各出现一次，原SDK重开、原始事件、4096项native概率位、旧Check/Run/
公共监督入口与13类回执故障验证保持通过。Linux资格容器已退出并回收。
独立检查结果：`/tmp/kinetra-task-origin-qualified-verification.json`；原始
日志：`/tmp/kinetra-task-origin-qualified-final-test.log`、
`/tmp/kinetra-task-origin-qualified-linux-test.log`。

这恢复了包含SDK声明、起点档案、学习契约及当时Runifold代码的固定合并
版本资格；此前SDK检查点中记录的全仓库失败仍是当时的真实结果。
最终与共享工作目录比较时，以下4个模型接入文件已继续变化，没有新增或
删除所选输入；本次起点档案及Worker归档代码仍与验证源码一致：

- `crates/kinetra-openai/src/brain.rs`
- `crates/kinetra-openai/src/brain_tests.rs`
- `crates/kinetra-openai/src/tools.rs`
- `crates/kinetra-supervisor/src/brain_sim.rs`

所以1792项通过仅适用于固定源码，不能宣布当前持续变化的整个共享工作
目录已获同一资格，也不把受控HTTP/模型测试视为真实GPT或DeepSeek验收。


## 剩余条件

当前只持久保存原声明/实测起点，不是完整root journal。模型身份/context/
call_id、累计budget事件、提交前拒绝、子计划/原World与物理Episode、ACK/
最终回执、任务终态与记录完整性的因果关联和独立重开仍需接入。重开只能
读取历史事实，不能恢复旧许可或重新提交动作。实际模型自主完成和失败后
自行重新查询/恢复尚未验收，Memory/实机/现场视觉与完整愿景仍未完成。


## 后续原物理/World档案资格（2026-10-05）

[逐步原档案检查点](audit-0.8-task-physical-archives.md)将此起点原声明关联到
每个真实子动作的完整World/物理档案，固定合并源码双平台各1797项/43组
通过。仍未提供完整root journal、认证来源、旧许可恢复或真实模型任务验收。
最终共享目录3个舞蹈试演文件又有变化，固定资格不能代替当前全目录资格。
