# 公开 Agent 与实际视觉进程的集成方案

状态：已获明确认可；公开实际worker/supervisor及最终回执故障检查点已验收，剩余场景及完整愿景继续实施。
认可依据：项目所有者于2026-10-04回复“认可”，承接本方案的两个生产依赖及实施范围。
日期：2026-10-04。

## 已证明的现状与缺口

实际视觉 supervisor/worker 已完成有限冻结 RGB、原生模型、独占仿真设备、实体
调用、权限/双层安全、原始三流及模型生命周期记录、精确最终确认、独立联合
回放和原文件的逐位原生重现。最近Rust资格为双平台各1692项/37组、539一致输入；随后仓库验收工具
也在Mac/Linux实际完成原监督/SDK/原生重放，未改Rust生产实现。

公开 Agent SDK 已有类型化能力发现、World state 读取、World selection 调用、
本地会话/路由/能力准入、可信 World owner 移交和公共进度/回执；其26项原生
视觉测试仍以同进程组合证明语义。实际进程目前接收独立内部
WorldMoveToInvocationRequest（实体与有限时长），没有把公开 Agent 发现、读
状态、提交选择、最终公共回执完整连接到实际子进程。

不能把当前内部实体调用称为公开 Agent 进程集成，也不能直接把 Agent 提供的
selection 中坐标转成设备命令。需要让既有 SDK 保留全部公共准入语义，并让
可信 worker 对原选择与自身当前 World/校准重新核对，再进入唯一设备执行器。

## 建议的依赖与职责

复用现有12个crate，不新建业务域或服务，不引入生产网络/认证、供应商SDK、
相机权限或新的推理后端。建议仅新增两个向内的生产依赖：

```text
kinetra-supervisor -> kinetra-agent -> core + protocol + runtime
kinetra-worker     -> kinetra-agent -> core + protocol + runtime
```

supervisor 已依赖 core/platform/protocol；worker 已依赖这些契约以及 runtime/
sim/onnx。两端在既有入口内组合 SDK。Agent 不依赖 platform、worker、supervisor、
simulation、hardware 或 ONNX 生产实现，不持有 socket、认证、设备、原生模型
或执行器。platform 继续只依赖 core/protocol；实际传输和回执监督仍归 platform。
不新增 supervisor 的直接 runtime 依赖，不推进独立 host-motion 回放方案，也
不变更 CLI→Agent 方案的认可状态。

| 既有位置 | 具体变更 |
|---|---|
| worker Cargo.toml及其元数据 | 用cargo add添加Agent依赖，同步allowed依赖与架构检查 |
| supervisor Cargo.toml及其元数据 | 用cargo add添加Agent依赖，同步allowed依赖与架构检查 |
| worker既有视觉bootstrap/task/endpoint与transport | 在显式新模式中组合LocalAgentService；共享原视觉启动/原World owner/实际时钟和有界Ingress |
| Agent既有service/frame/state/lib | 仅补齐复用所需的窄接口；沿用类型化请求、有限路由、状态与回执投影，不引入传输或设备职责 |
| protocol既有control/agent转换 | 复用现有Agent消息与有界编解码；若原字段不足以保留选择/因果关系，先明确版本变化，不做隐式降级 |
| platform既有process监督与调用分支 | 显式公共Agent模式、有限发现/状态查询/单次调用；继续核对原World完整profile后才最终ACK |
| supervisor既有入口 | 选择公共模式，使用实际发现/状态响应形成Agent请求，显示公共回执与原物理/进程收尾结果 |
| 既有测试与文档 | 实际进程、失联/过期/篡改、原记录/公共回执关联和独立离线复现 |

必要私有文件拆分只允许留在上述既有职责内；不增加架构层。生产变更前核对
所有跨crate接口和完整依赖闭包，更新AGENTS.md与机器元数据的允许边界。

## 运行与可信边界

新增显式 `--vision-agent-sim` 模式，与已有内部实体模式互斥。仍使用六个绝对
路径的独立模板/固定库/模型/冻结RGB/新记录目录输入；一次场景、一次调用、
有限容量，最多一次公开发现、一次World读取和一次调用；重试仅允许原请求的
幂等结果，不增加新的调用槽。无来源续命或实时摄像头声明。

执行顺序：

1. 父端独立核对模板、预期能力/模式及来源/校准准备；实际子进程加载验证模型，
   原输入/完整输出和加载/卸载持久后才报告准备完成。
2. 使用原新generation、真实握手会话与明确工作角色建立公共发现。公开能力
   只暴露允许的World skill及参数，不暴露设备、permit或原生模型句柄。
3. 公共World读取来自worker已经保留的有限来源视图，携带原source/version/
   观察时间/有效期与scene revision。请求时间是待校验输入；不能用客户端
   选择的历史时间证明当前新鲜度。父端从原响应选择实体，不能虚构坐标。
4. 公共调用保留原session/invocation/correlation/skill revision、完整selection
   和原deadline。SDK验证会话/租约、路由、能力与参数；实际owner在自身新采样
   的决策时刻重新核对原selection与当前来源/校准。不同记录、版本或期限不能
   静默变成“同一实体的最新位置”。内部实体API不能作为跳过公共准入的后门。
5. 公共Accepted只证明有限准入；实际授权、意图安全、Policy、命令安全、唯一
   Device writer、测量反馈与Verification仍走原可信执行链。
6. 原完整物理记录通过父端独立profile后才最终ACK并回收。公共最终receipt必须
   绑定原invocation/execution和实际结论，不能把接收成功、文件结构校验或进程
   正常退出称为任务成功。Terminal/物理未确认保持原义。

实际控制线程不能调用AI、等待公共回复/发现/读状态、网络或文件I/O。公开服务
只做有界语义处理；socket读写与native模型在原非控制责任线程。有界输入槽、
独立停止余量和有限输出信用不扩容为通用消息系统。失联、协议错误、队列压力、
状态过期或Agent崩溃不能延长原授权/来源/租约/任务期限；可信本地停止继续运行。

## 行为验收

实施前检查公共SDK到World owner的现有所有权转移与身份接口，明确物理与公共
invocation/execution因果映射；不通过重命名或重写历史掩盖差异。

必须验证：

- 真实新supervisor/worker进程完成公开发现、World读取、原selection调用，
  实际到达/Stop，父端原完整profile与精确最终ACK，公共success回执和正常回收。
- 历史generation、错误模式/会话/能力/route/revision、篡改record/scene/source/
  时间/期限、选择改变或过期在相应门槛拒绝；无错误选择的Velocity命令。
- Agent断开、取消、shutdown、heartbeat/watchdog、任务deadline产生真实原Stop
  和原Terminal；不能把非成功改为公共成功或伪造物理已停止。
- 公共Accepted/进度/最终receipt缺失、乱序、跨调用替换及与原物理结论冲突均
  不建立成功；最终公共结果不能覆盖原执行与清理错误。
- 录制保持原RGB/张量/全部4096概率、模型生命周期、World/校准/物理事件，
  独立SDK联合回放和现有离线原生重现通过。再验证原selection和公共回执的
  因果绑定，不能只观察UI成功字符串。
- 原内部实体、确定性运动、gripper、Agent本地/native和所有既有负例保持通过。
  两平台固定库、最终源码清单、架构元数据、固定DTO与四项Rust工作区检查；
  环境缺失工具须明确报告，不能借用另一端结果冒称两端工具已运行。

## 认可范围与剩余事项

本次已认可上述两个生产依赖、既有职责内的公共视觉模式与接口/协议配套、
实际子进程和原证据验收。此前视觉方案明确“不新增生产依赖”，不能用它自动
认定本变更已获认可。AGENTS.md要求目录/crate架构变更有获认可的方案，依赖
变更还必须同步机器声明并核对完整图。本次明确认可已解除该依赖实施门槛，其他独立方案状态不变。

真实相机、现场校准、硬件动作、外部Agent认证、远程网络、长期多调用/场景
更新、通用CLI与host-motion方案各有独立边界；本次认可不能代替其设计和资格。
完整愿景保持active。


当前接口与实际进程缺口的逐项来源核对见
[公开视觉进程边界核对](audit-0.7-public-visual-boundary.md)。既有完整选择codec
已经存在；本次核对不新增协议版本，认可仅来自上述所有者明确回复；接口核对或自动goal续跑本身不是认可。

## 已实施的双期限合同检查点

2026-10-04：显式begin_agent_with_control_lease及SDK可信owner入口保持原
语义deadline/lease准入，将独立控制lease限制在同一会话/clock的语义期限内。
原严格begin_agent契约不变。原生模型/公共SDK/独占仿真移动后控制到期Stop、
原Terminal回放和公共Failed回执已验证，见[双期限验收](audit-0.7-public-visual-control-lease.md)。
实际公开进程仍需组合这些接口、原准备证据与有界传输，完成真实进程资格。

2026-10-04 后续检查点：实际公开 worker 的发现、World 读取、原 SDK 完整
调用、可信 owner、停止与最终 ACK 后公共回执已通过真实子进程十一类场景。
双平台各1703项/37组、542一致输入，原模式兼容资格通过。见
[实际 worker 验收](audit-0.7-public-visual-worker-process.md)。新公共 supervisor
仍待接入，完整方案及原愿景继续实施；无需再认可同一方案。

2026-10-04 后续检查点：新公开实际 supervisor/worker 入口已通过，含原
完整选择、独立物理验收/精确最终 ACK、公共回执匹配与回收。取消/关停/
任务到期保留非成功，独立新公开记录 SDK/原生4096位/全原事件检查通过。
双平台各1707项/37组、546一致输入。见
[实际 supervisor 验收](audit-0.7-public-visual-supervisor-process.md)。
继续公开新模式故障/公共回执丢失及篡改矩阵，原完整愿景仍 active。


2026-10-04 后续检查点：公开实际进程最终回执故障通过一个透明控制及十三
个真实传输故障场景；原停稳/最终ACK和原Completed记录保留，破坏的公共
回执不能返回联合成功。借用Event ID消除重复扫描中的整份事件复制，规则
和生产期限不变。双平台串行各1709项/37组、547一致且不变输入；独立新
公开入口、SDK/原生4096位/全部原事件通过。并发失败因果定位仍未完整完成。
见[真实传输故障验收](audit-0.7-public-visual-wire-faults.md)。完整愿景仍 active。
