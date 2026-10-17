# World 子动作可信结算检查点

日期：2026-10-05。状态：已认可阶段A范围内实施；最终源码双平台整仓库资格通过。
本检查点接通World原始证据到既有ChildSettlement的边界，不是持续任务或
真实GPT验收。完整愿景和阶段A完成条件保持不变。

## 实际实现

runtime既有semantic/plan/settlement增加WorldChildSettlementAdapter：普通
World入口调用原replay_world_with_source，视觉入口调用原
replay_world_with_visual_sources。来源及校准记录必须完整，配置来自独立
可信限制；子动作的每个决策与对应时刻的原来源、校准和物理因果一致。
视觉配置不能从无独立校准的入口结算；移除视觉限制不能把视觉执行当作
普通World执行。没有为不完整事件、丢失来源或坏校准提供成功捷径。

两个adapter共享原分类逻辑，保留原execution/intent及实际结算时间。
只有终态原证据可结算；VerifiedSuccess、VerifiedSafeFailure、VerifiedFallback、
FailedBeforePhysicalEffect与PhysicalStateUncertain保持各自含义。增加识别
原WorldIntentProposed，不把ACK或模型文字转成成功。生产ChildSettlement
字段与构造边界仍私有，原测试专用构造范围不再扩大。

ChildSettlementError保留原ReplayError，并增加World/visual来源失败的具名
错误与原原因链。新较大的嵌套错误在非控制回放边界装箱；不扩大控制错误
栈对象、不关闭Clippy检查，也不在控制tick引入分配。结算回放本来就属于
有界非控制工作，不代表硬实时。原Motion分类、安全与停止策略没有放宽。

这些检查证明已记录数据的一致性，不认证发布者、不证明未记录历史的
完整性，也不单独证明原生推理、真实摄像头或认证硬件安全。原runtime/
generation、来源所有权和模式仍由composition owner与独立配置绑定；
不得从待验证档案自行构造所谓可信profile。

## 行为与真实仿真证据

新增三个runtime case使用明确标注的领域设备fixture：完整World来源与
终态才能成功；替换实体几何或缺少commit拒绝且保留错误原因；本地授权
拒绝且无device dispatch只能结算为FailedBeforePhysicalEffect。它们不是
真实硬件或真实模型实验。

已有native_visual_local_execution_arrives_stops_and_replays_actual_three_streams
真实运行原生ONNX与唯一SimMobileBase，采用实际单调时间执行、到达和
停稳，保存/关闭/重开三流档案。新断言用原可信配置从该档案导出完整
原ChildSettlement：身份/时间一致，结果VerifiedSuccess。缺少World commit、
错误execution、缺少独立校准路径、移除视觉profile和未结束执行均被拒绝；
拒绝后原完整历史仍可生成完全相同的结算。增加独立原生标识
native_visual_child_settlement；原89标识保留。

这是已有一个有限视觉动作的真实结算证据，不是同一设备跨步骤、任务返回
原起点、目标完成判定、云端大脑、自然到期后模型重规划或全任务成功证据。
Worker生产持续task入口与任务SDK/协议、上下文、调用身份journal仍待整合。

## 最终资格

最终两端使用RUST_TEST_THREADS=1，实际Worker/Supervisor及独立SDK示例
预构建，固定原生ONNX1.23.2启用；未改生产依赖或schema。

| 检查 | Mac | Linux固定镜像 |
| --- | --- | --- |
| workspace all-targets | 1744 passed /38组 /0 failed /0 ignored | 同左 |
| fmt/check/clippy -Dwarnings/test | 四项通过 | locked/offline check/test；镜像无fmt/clippy工具 |
| 新World来源/终态/拒绝case | 3项通过 | 同左 |
| 原OpenAI受控case | 15项通过；非真实API | 同左 |
| Worker /视觉case /原生标识 | 150 /83 /90标识各一次 | 同左 |
| Agent native /ONNX native | 27 /16，无跳过 | 同左 |
| 选定source/schema/model/frozen输入 | 561，前后不变 | 完全相同 |

Protoc35.1原生成DTO逐字节一致，13crate机器依赖图检查通过。实际Check、
Run、旧监督、公开视觉入口、独立SDK重开、原模型/部署只读重放、4096输出
逐位重现及所有原始事件核对保持通过。相对上一任务协调检查点，仅7个
runtime/Worker源文件变化，没有新增源文件；未改变旧控制期限、Event布局、
模型或冻结输入。结算实现246行，保持同一分类职责；既有大型orchestration/
vision测试文件只补领域fixture和实际原生案例断言，不混入provider或新owner。

固定Linux镜像为
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`；
自有最终验证容器
`9e3e6d2ef715d21638a60d6eafb7ee8b65381a123e83d0fe721cd62e98e4f581`
已stop/rm且独立inspect确认不存在。源码/registry/native库只读、无网络、
私有IPC。没有把旧547输入四线程资格算作当前561输入并发资格，也没有
宣称历史并发超时完整原因已证明。

最终证据由独立校验器核对源码hash、原日志hash、命名场景、实际原档案及
进程回收；下列临时材料是本机当前可核查工件，不宣称已发布为持久CI。

- `/tmp/kinetra-world-settlement-qualified-mac.py`
- `/tmp/kinetra-world-settlement-qualified-linux.py`
- `/tmp/kinetra-verify-world-settlement.py`
- `/tmp/kinetra-world-settlement-qualified-final-test.log`
- `/tmp/kinetra-world-settlement-qualified-linux-test.log`
- `/tmp/kinetra-world-settlement-qualified-mac-source-manifest.json`
- `/tmp/kinetra-world-settlement-qualified-linux-source-manifest.json`
- `/tmp/kinetra-world-settlement-qualified-verification.json`
- `/tmp/kinetra-world-settlement-qualified-verification.log`

## 后续必须实现

在已认可持续Worker范围保留同一个SimMobileBase及其原时钟、pose/velocity、
state版本与generation；将新的World结算交给原task协调器，再按固定home
anchor和实际新测量判定任务完成。公共task投影/协议、模型上下文与持久
调用去重、真实GPT请求及自然到期后模型恢复仍待实施；阶段A未完成。
阶段B Memory、阶段C选定实机与阶段D现场视觉仍按原完整愿景独立验收。
