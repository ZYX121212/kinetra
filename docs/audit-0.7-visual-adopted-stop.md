# 视觉普通停止接纳验证（2026-10-04）

## 原命令与真实结果

补齐独立父端终止profile：CallerRequested/Shutdown/可信SessionEnded取消在原普通Stop dispatch之后、实际Observed之前或之后到达时，可以验证原CancellationDisposition::AdoptedStop。先核对固定启动scope、原source/calibration/proposal/grant/lease，完整原World/Visual command checks、policy/command safety、permit余额和state版本、原目标/设备/body、非零唯一action及原ACK。接纳必须精确指向已经派发的原Stop，不能由receipt重建授权或发出新command。

普通Stop前的所有运动周期保留并核对实际feedback与原有效lease；原Stop本身也必须在有效lease内派发。边界heartbeat最多一条、按原receipt-relative窗口验证，source/grant/permit不续期。cause的原请求时间必须等于记录时间且在有效lease内；最后真实Observed来自原device/frames、晚于原ACK、速度stationary，原FallbackVerified精确匹配同action且晚于feedback与cause，最后原Terminal receipt精确匹配execution/intent/reason/时间。两种有限tail之外、缺失或外来identity/反馈、未知failures一律拒绝。

不新增FallbackStarted/第二次Stop/第二次PermitUsed；接纳只改变原command的completion semantics，不能声称任务成功。父端仍经完整最终profile原子验证后才ACK。worker原stopped-only sender使用同验证器，资格测试核对原terminal_delivery_receipt与真实owner receipt一致；这只是发送资格，不能冒称独立实际executable测试已经强制注入了该接纳时刻。原生产monitor与四种可信stop policy无需新分支，实际owner/独立receiver沿用原始history。

在同验证器中提前要求精确最终Terminal receipt，缺失最终结果的prefix先拒绝，不重复解析全段命令。完整结果仍检查原stream与全部命令；未知receipt不获得ACK。这是普通父端的有限一致性检查，不改变控制路径、lease期限或真实owner状态。

## 行为证据

既有原生来源/实际仿真owner终态矩阵从六扩为八例；参考成功owner的原command数量只用来精确安排测试取消时机，不作为被检查实例的授权/scope来源。两个新实例独立加载模型、持久source/calibration、入场前建立独立预期，使用一槽critical/lease Inbox，在原Stop ACK之后、反馈之前/之后投递原Invocation cancellation。决策时钟明确注入。实际archive重开与三流因果回放通过，原停止记录、精确AdoptedStop action、command总数及PermitUsed总数均核对，无第二次dispatch/permit。

两个实例另外经真实socket传送全部原事件、逐批精确ACK、原子最终Terminal验证、四种独立策略、缺失/mixed/外来receipt与poison/seal、不完整prefix及scope拒绝矩阵。原接纳identity、FallbackVerified identity替换与moving-feedback替换拒绝，原stop cause与receipt保持非成功。所有原caller/session/shutdown/watchdog/renewal与dispatch-before-observation停止场景继续覆盖。

这不是硬件驱动资格、认证网络入口、实际监督进程在该时刻的故障注入或全部watchdog/fallback完成证明。watchdog在已有普通Stop时、AlreadyStopping、deadline/其他failure profile和完整公开入口仍须单独交付。

## 边界与开发记录

只修改既有platform process world_terminal与worker集中fixture两个文件；无新crate、模块树、依赖、schema/version或模型/模板变更。platform仍只依赖core/protocol，验证不访问runtime/模型/设备。world_terminal约420行保持有限终态一致性职责；集中native fixture保持测试例外，未改生产控制循环。

开发编译发现ParentWorldFixture字段应为events、LanePushError的泛型CriticalCommand不实现Debug；分别修正字段与使用有界push结果断言，未扩展生产transport API。替换测试断言时括号错误已修复。新helper的显式因果验证超过100行，采用具理由的局部too_many_lines expect，未放宽其他lint。

第一轮旧版本专项仍活跃并持续CPU工作，精确确认其PID后因源码已加入缺失最终receipt提前拒绝而终止该旧测试；不是观察超时重启，也不作为通过证据。新版本先在直接owner运行通过，再以真正Inbox执行新两例通过；最终资格以冻结源码另行运行。采样命令遇到已自然完成的PID返回不存在，随后原工具确认exit0，未重复启动。日志保留/tmp/kinetra-adopted-stop-dev-*。

完整愿景goal仍active，工程总体估计仍约63%，本轮测试数量不意味着所有视觉/硬件/生态需求已经完成。


## 收尾审查中的采样时间缺口

第一轮双平台完整资格与独立验证器都通过，源码/日志/记录已经保留在`/tmp/kinetra-adopted-stop-first-qualified-*`，该轮Linux容器`10c32657e655d5da7b856c78270d30ee1a076067f574631ba829223be52aeb32`已确认移除。但审查发现，取消后记录的Observed还需要证明其实际采样时间不早于取消；recorded_at晚于cause不能替代observed_at关系。

将两个实际Inbox新场景的取消时间在Stop边界前进1ns，保留真实Stop/ACK/许可；pre-observation场景只替换Observed采样时间为cause前1ns（仍晚于/等于原Stop ACK且保留stationary反馈和原recorded_at），旧接纳validator误收，专项稳定失败于substitution3。原始失败保留`/tmp/kinetra-adopted-stop-dev-stale-original.log`。修复只对取消后发生的Observed增加observed_at >= requested_at，不能因此拒绝真实先观察、后取消的另一个接纳profile。真实后者仍在矩阵中覆盖。该轮源码再次冻结并重新做完整资格，第一轮通过不用于声称新修复已经验证。


## 最终冻结资格

采样时间修复后的macOS fmt/check/clippy/test四项强制门禁全部通过，protoc35.1生成一致性与12-crate依赖metadata检查通过。最终macOS/Linux全工作区各 **1,673项/37组，零失败、零ignored**；native Worker各 **67项**，独立验证器核对 **66条行为标记且各出现一次**，未跳过原生模型。Linux原生Agent26项、ONNX16项以及普通原生supervisor Verified/stationary/Clean/reaped继续通过。Mac测试并发2、Linux并发1，平台顺序执行，不宣称并发负载资格或硬实时资格。

独立验证器exit0，比较两平台冻结前后与当前 **537个一致SHA-256**；相对上一视觉终止monitor资格，仅world_terminal.rs与vision_tests.rs两个源文件变化。最终报告`/tmp/kinetra-adopted-stop-qualified-verification.json`、日志`/tmp/kinetra-adopted-stop-qualified-{final,linux}-*.log`、manifest与脚本保留；第一轮记录另存first-qualified前缀，采样时间误收的确定性失败及修复专项保留，不用第一轮通过代替最终修复资格。

分开的实际Run/独立SDK回归：macOS generation `ef70f7605500b27c62d2aae3611893ff`、物理2201项；Linux generation `ab04d098f95bc1b57b6626391355aa4b`、物理2282项。两端World3/校准1，重开Completed/Verified，scope=world-calibration-physical且model_deployment=not_evaluated。这些是正常成功Run回归，不冒称取消接纳fixture或完整ModelDeployment资格。

最终专属Linux容器`f7873a8ceacce5e4b55178a37680b747431cd1e4ba59186b2c44629c68d78100`已stop/remove并独立inspect确认不存在。没有剩余kvsm fixture root。独立验证器再次核对所有源指纹、原生标记、真实记录字节、入口拒绝及容器状态。

本检查点完成普通Stop在反馈前/后被原取消接纳的完整证据验证，并补齐反馈采样时刻关系。AlreadyStopping/其他watchdog和failure profile、公开视觉入口、真实传感器/硬件、认证与长期愿景继续实施；完整goal保持active，总体工程估计仍约63%。
