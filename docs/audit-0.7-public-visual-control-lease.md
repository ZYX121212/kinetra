# 公开视觉调用的语义期限与控制失联期限

日期：2026-10-04。按照已获所有者认可的公开视觉Agent进程方案实施。
本检查点不改变十二crate、依赖方向、协议版本、源有效期或任务原deadline。

## 原缺口与显式接口

SDK原语义准入要求任务deadline位于会话lease内；内部视觉控制起始watchdog
仅一秒，任务可以四秒。删除SDK的DeadlineBeyondLease检查或绕过SDK执行
完整/部分selection，都不满足原方案。延长实际失联窗口也不能冒充原控制行为。

WorldMotionExecutionOrchestrator新增显式begin_agent_with_control_lease；
LocalAgentAdapter/LocalAgentService提供begin_world_owner_with_control_lease。
原begin_agent/begin_world_owner继续要求配置lease与SDK语义lease完全相同。
新接口从SDK读取原pending World请求，用原permit激活时间检查当前会话与
原deadline，然后执行同一World来源/校准、权限、双层安全及一次认领路径。

| 边界 | 保持的约束 |
|---|---|
| SDK语义会话lease | 原session、原期限、原deadline检查、撤销和过期拒绝；不被控制lease改写 |
| 独立控制lease | 同一session、同一clock、heartbeat不早于语义heartbeat、valid_until不晚于语义lease；可短于任务deadline |
| 实际动作 | 有效控制lease及原source/grant/permit；控制到期沿原watchdog触发Stop，而不是任务成功 |
| 一次认领 | 有记录后SDKclaim原请求；无记录的准入拒绝不消耗pending；第二owner始终拒绝 |

不合法的控制范围返回新的具名AgentControlLeaseMismatch，原严格接口仍返回
原AgentLeaseMismatch。两个方法共享私有原请求执行/认领实现，既不从坐标
重建请求，也不采纳peer提供的grant、控制lease或执行身份。

## 行为证据

三项新增服务行为测试：较短控制lease被原严格方法拒绝且零记录，显式方法
成功后语义lease逐字段未变、原deadline未变、第二owner零记录拒绝；四类
控制替换（session、较早heartbeat、更长期限、clock）在记录前拒绝且保留原
pending；撤销/过期的语义会话在显式控制路径仍返回原语义错误、零记录。

新增原生模型测试使用真实冻结RGB/训练模型与独占仿真设备，但执行时钟是
显式simulation时钟，不是实物相机/硬件或真实进程资格。公共发现与World
读取形成完整原selection，经SDK帧调用接受后保留原调用时间20ms、deadline
2400ms及SDK身份；semantic lease仍2500ms。控制lease独立为100ms至600ms，
并通过新可信owner路径一次认领。实际仿真移动后，599999999ns检查仍Healthy，
600000000ns原边界触发原watchdog Stop，测量确认stationary。
原完整三流落盘关闭重开、独立SDK原始因果回放为Terminal，原生模型完整
4096概率位/投影重现通过，公共receipt是Failed，不发布任务成功。

## 当前范围

本检查点解决实际公开进程接入的双期限合同缺口，证明SDK→唯一World owner
→实际仿真移动→控制watchdog Stop→原记录回放→公共失败receipt的同进程组合。
实际worker/supervisor公共发现/World读取/调用/完整准备/精确ACK的新进程模式
仍在实施，不能用此测试或旧内部实体真实进程冒称新模式完成。
完整愿景保持active。

## 最终资格

macOS两线程、Linux单线程各1700项/37组，零失败、零ignored。
Mac全部fmt/check/clippy(-D warnings)/test workspace all-targets通过；固定Linux
完成同范围check/test。该Linux镜像无rustfmt/Clippy，不借用Mac结果宣称已运行。
Agent单元56项、原生视觉27项；原Worker145项/78项视觉、85个Worker原生行为
标记及ONNX原生16项全部保留。新增控制lease原生行为标记两端各恰好一次。

两端539份源码/合同/冻结输入指纹相同，检查前后不变。相对上轮交接检查点
仅Agent lib/service/native_visual_motion与runtime orchestration world_motion/
contract五个既有文件变化。protoc35.1 DTO生成逐字节不变，十二crate机器依赖
声明检查通过，无新依赖或目录/crate架构变更。

旧内部实体实际监督两端Verified/Stationary/Clean/reaped、完整原流及精确ACK。
Mac generation为dd66d17dab9cffe0e591d6072a2ba131、物理2557条；Linux为
b45b2c4975b2255ee43c9778152b55ea、物理2602条。独立SDK默认/原部署联合回放、
所有原事件查看及原生全概率位/完整投影重现均通过。这是旧真实入口兼容
检查，与上面的新同进程SDK控制lease测试分别注明范围。

日志/manifest：`/tmp/kinetra-public-agent-control-lease-qualified-*`。独立验证器
`/tmp/kinetra-verify-public-agent-control-lease.py`最终退出零，报告为
`/tmp/kinetra-public-agent-control-lease-qualified-verification.json`及同名.log。
专属Linux容器b70ee3c9aed1a764b9730186b42de98d74caabb4b080c83de7c0844008245203
已停止、移除，独立核验确认不存在。

开发期类型/严格lint错误已修复，原日志留在
`/tmp/kinetra-public-agent-control-lease-development-*`。独立核验器首次把
integration测试名也要求具有module前缀，导致读取原通过日志时拒绝；已修正
为接受原单元/集成测试的实际名称，未改原日志、源码、测试结果或门槛。
首次核验失败保留`/tmp/kinetra-public-agent-control-lease-qualified-verifier-development-failed.log`。
最终核验继续检查每个命名用例确实passed、全部输入指纹及原测试/进程证据。


2026-10-04 后续检查点：实际公开 worker 的发现、World 读取、原 SDK 完整
调用、可信 owner、停止与最终 ACK 后公共回执已通过真实子进程十一类场景。
双平台各1703项/37组、542一致输入，原模式兼容资格通过。见
[实际 worker 验收](audit-0.7-public-visual-worker-process.md)。新公共 supervisor
仍待接入，完整方案及原愿景继续实施；无需再认可同一方案。
