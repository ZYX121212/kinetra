# 0.8 持续仿真设备和一次性提交前拒绝检查点

日期：2026-10-05。属于已认可 proposal-0.8-real-gpt-autonomous-simulation 的
runtime semantic/autonomy、Worker autonomous_sim 与既有入口范围。承接
[audit-0.8-visit-return-goal](audit-0.8-visit-return-goal.md)，不缩小完整愿景。

## 实现与信任边界

AutonomousSim 在启动时创建唯一 SimMobileBase，保留同一个设备、frame、
时钟和持续增长的实测状态版本；子步骤使用预分配的独立 World 执行对象，
不重新初始化 pose 或 velocity。仿真真值目录有三个明确声明的点地标，
两个目标位于 (0.3,0) 与 (0,0.3)，home 来自原始设备测量。这里只是显式
仿真真值，未运行相机、学习检测或推断视觉模型。

启动验证两个目标、候选预算上限，预分配最多6个4096事件子执行、256事件
World源和3实体目录。私有命名空间分配在启动检查溢出，子身份互不复用；
这是任务内身份，不提供持久注册或跨重启 task-ID 去重。普通语义准入绑定
sealed single-primary 子计划，由原 TaskPlanCoordinator 统一累计 motion/
recovery；上一步原始结算前不能新建动作或替换 World 目录。已经完成或
未提交拒绝的槽不回收复用，原证据不会被覆盖。

新 activate_world_request 从 Bound 只激活一次，验证完整原提案，在当前
调用时刻先检查原选择的新鲜性，再执行原 WorldMotionSkillBridge。真正过期
会保留 StaleEntity 原因，不被期限延长错误遮盖；其他旧 bridge 检查保持。
失败分支从这次无设备、无提交的纯操作生成 FailedBeforePhysicalEffect，
准确结算原子 child，保留 motion 费用；下一次计划另耗 recovery。已经执行
的 child 不能再通过该 API 借一个后来的 bridge 拒绝改写为未提交。
错误保留原 bridge 原因和任何次级结算错误。这个 API 不认证调用者、不
授权设备、不产生物理成功，当前提交前拒绝仅在原任务内存 ledger 留存，
持久语义拒绝 journal 仍待接入。

每个控制 tick 只进行一个有界本地 dispatch/observe/verify 转移；设备只由
该 owner 写入，AI、网络、文件、重放和等待均不在 tick。控制错误保留为
内联类型，启动/语义错误才分配报告对象。正常动作仍经过 Authority、
IntentSafety、Policy、CommandSafety、Device 与 Verification。候选移动
窗口最多10秒，原 permit/lease 另留1秒 Stop余量，均不超过原 task 边界，
且必须满足原选择与能力期限；若期限不兼容则拒绝，不能续旧观察或许可。
最多400运动周期，超限进入实际 Stop，保留原结果。普通 OS sleep 仅用于
独立资格入口 pacing，不宣称 hard real-time。未结束的物理执行不能清除 active；
原终态不能证明安全时保留 NeedsIntervention 并拒绝新工作，不伪造停稳。

control结束后，语义结算从完整原 World源和物理历史联合重放得到不可由
调用者填充的 WorldChildOutcome。重放后才重新采样原时钟用于 root结算，
目标判断前再次取时；不能用重放前的时间掩盖旧反馈。原 Goal 判定继续保留
原 home和累计事实，核对完整原提案、原 child ledger、独立误差和停稳标准。
目标证明失败会关闭新工作，保留物理结果和原错误，不能继续当作任务成功。

## 验证范围

7个实际 SimMobileBase 场景使用明确虚拟测试时钟、实际策略/安全/设备动作
和原 World联合回放，无 test_only 子结算或 outcome 构造：

- 两种访问顺序实际经过同一个设备，下一 child 的实际初始 pose 等于上一
  停稳 pose，state版本和时间继续增长；三动作完成后原 home仍完全相同，
  最初有效期已自然过去，最终新反馈返回home并关闭任务。
- 原选择自然过期时返回原 StaleEntity，设备没有动作，原World记录不改；
  新查询得到新版本后重试消耗 motion/recovery 并实际到达。
- 三次提交前拒绝耗尽2次recovery，第四次拒绝不部分增加motion或复用槽。
- 真实运动后 caller取消，原 Stop新测量证明停稳，pose不重置，任务不成功。
- 运动后独立 fixture发布新真值 frame，原动作遇到变化实际Stop，完整原
  源可联合回放，未增加访问事实；新查询/新动作沿原pose恢复。
- 倒退/跨域时钟不能产生新dispatch或改写设备；原时钟仍可实际Stop结算。
- 重放/结算之间的延迟导致旧反馈被目标门拒绝，时钟确实采样两次，新工作关闭。

另外，一个进程级 integration case 运行实际 Worker + 主机单调时钟：
--autonomous-sim-check 连续三动作停稳返回原home，--cancel 在实际dispatch后
取消并取得原停稳结果，未知/多余参数在运行前拒绝。测试子进程由自身守卫
负责有界观察和回收。默认刺激顺序是资格fixture，明确不是 planner。
输出保留 model=none、task_acceptance=false；取消输出 task_goal=false。
真实GPT的生产入口必须由模型自行决定工具调用，不能调用这段固定刺激
代替模型。新入口是机制资格，不是已实现的公共 task SDK 或 --gpt-agent-sim。

## 最终资格

Mac与Linux原验证批次均在选定输入不变时完成：各1758项测试/39组，
0失败/0忽略，570个选定源码/schema/model输入摘要一致。Mac的fmt、check、
clippy -D warnings、整仓库all-targets测试通过；固定Linux镜像离线运行
check和整仓库all-targets测试，镜像不提供fmt/clippy。Worker157项含新增7个
实际Sim机制场景；另一个实际Worker进程测试覆盖三动作和取消。

旧资格没有被机制检查替代：91个原生标识在各平台原记录中各一次，原
实际Check/Run、公开Worker/Supervisor入口、独立SDK重开、4096位native
输出及完整原事件复核通过；13种已存在监督线故障继续通过。生成协议与
13个crate依赖元数据通过。自有Linux容器已经停止并移除。

验证结束后，另一个已获用户认可的0.9舞蹈学习任务继续修改同一工作区。
最初要求“当前工作区等于原570输入”的独立检查因此失败；这是源码漂移，
不是原测试失败。本次后续核验保留原Mac/Linux运行前后source_unchanged
检查与相同570输入清单，独立读取原测试/原档案，不声称当前合并工作区
与原批次完全一致，也没有声称保存了完整可构建源码快照。两个core导出、
core任务预算和runtime导出/预算等后续变化均予保留；当前新增学习模块
不包含在这1758项资格中，合并后的完整源码仍需重新验证。

原证据位于/tmp/kinetra-persistent-sim-qualified-{mac,linux}-source-manifest.json、
/tmp/kinetra-persistent-sim-qualified-{final,linux}-test.log，以及
/tmp/kinetra-persistent-sim-qualified-verification.json。
独立核验脚本/tmp/kinetra-verify-persistent-sim-original-runs.py明确记载
source_scope与current_source_drift，不能将历史批次改标为当前仓库资格。


## 仍需实现

实际任务协议/SDK投影、有限context与call去重、持续进程控制/回执/ACK监督、
完整任务journal与独立重开、真实GPT调用及模型自己查询/恢复仍待整合。
短TTL源的fixture只证明实际过期拒绝与手动新查询的机制，不证明真实云端
等待或模型自行恢复；新的实际进程fixture也不具备持久任务档案资格。
当前未运行真实API；阶段A未完成。Memory、选定实机和现场视觉继续按
原阶段B–D独立验收，完整愿景未完成。
