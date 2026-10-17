# 0.9 参考检索、模型编舞与正式仿真执行

日期：2026-10-05—2026-10-06。此检查点连接已认可的 0.9 学习方案与 0.10 Runifold 模型适配器。
范围是有限的文本参考驱动平面动作学习和局部修改；不作为 AGI、视频模仿、人形舞蹈或真机资格。

## 当前闭环

`--learning-sim` 在 supervisor 的非控制任务中调用真实模型，通过明确的阶段工具读取身体限制、
检索公开材料、提交动作候选、请求隔离试演、根据真实拒绝或试演失败修改，再请求正式执行。
模型只有有限候选和版本请求，没有 Device、actuator、permit、策略代码或原任务预算修改接口。
旧导航入口和公开 Agent 协议保持各自的任务边界；新的 JSON 行协议是本地开发接口，版本 1，
输入帧最多 32 KiB，单行有界读取，单槽命令队列。不是已认证的生产 Agent transport。

公开参考适配器使用固定 `api.github.com` 主机、HTTPS、公网地址检查与解析后地址固定、禁止
重定向、无代理/账号/凭据。一次逻辑检索最多搜索两个公开仓库并尝试其 README；单个响应
最多 64 KiB，保留最多 1,600 字节 UTF-8 前缀及截断标记、原 UTC 获取时间和这些确切字节的
SHA-256。既不获取网页里的图片/视频，也不执行教程里的代码或递归访问链接。此机制是
公开仓库文本检索，不声称任意网页搜索、知识真实性认证或完整教程阅读。
端点行为依据 [GitHub Contents API](https://docs.github.com/en/rest/repos/contents?apiversion=2022-11-28)。

worker 声明独立 DanceTaskDeclaration：8 秒仿真时间、至少 3 个目标、两个不同的非起点姿态、
最后回到起点并停止。当前局部身体半径 250 mm，线速度 250 mm/s，角速度 250 mrad/s；
候选最多 6 点，以相对原始起点的整数 mm/mrad 表示，不是累加偏移。原预算为模型 24 次、
查询 48 次、检索 3 次、候选 4 次、试演 3 次、运动 32 次；失败消耗原额度，不重置、不退款。
学习会话使用独立且不可重置的 250,000 token 保守入场额度；旧导航仍为原 100,000 额度。
请求/响应字节边界和输出 token 上限未扩大，使用字节数作为输入 token 的保守估计。

新候选会立即使旧试演资格失效。原始任务、参考字节身份、原获取时间、设备和身体版本不能
由模型替换。试演始终使用另一个设备；实际反馈、到达时间及停顿样本决定是否通过。正式
执行重新读取当前原设备状态并适配，只接受同一候选版本的已完成试演，且正式开始不能早于
试演完成。正式执行使用新的 execution/episode 身份和新的本地有限 permit，不能复用试演
设备或回执。每个目标仍走 Skill→Intent→Authority→Intent Safety→Policy→Command Safety
→Device→Verification→Receipt。模型文本、试演成功都不能单独结算正式完成。

仿真时钟每步 10 ms 加速推进，模型/网络间隔映射进同一个原任务时间；不重设仿真设备或
原任务期限。原任务仿真期限 180 秒，worker 墙钟看门狗 150 秒，supervisor 140 秒；取消和
父进程消失独立于模型预算，活动段使用可信 Stop 并检查反馈。控制路径不等待模型、网络、
文件或另一服务；记录器、策略和试演样本提前分配。意外正式执行失败关闭任务，不允许
继续学习后把不确定的执行算成成功。当前资格是加速平面仿真，不是墙钟节拍或硬实时。

## 持久证据与完成条件

每个独立任务创建私有唯一证据目录，不覆盖已有文件。动作前保存实测起点和原任务声明；
检索字节及已接受候选在执行前保存。成功试演和正式执行各自保存原 episode 二进制档案、
带来源/版本/frame/原时间的停顿样本及结果 JSON。所有成功 episode 在返回成功前同步、关闭、
重新读取并进行因果回放；丢失事件、损坏或写入失败不能产生完成结果。文件 IO 在控制循环外。
失败反馈保留于运行日志；本检查点未实现失败试演完整 episode 的持久归档或断点恢复。

正式完成同时要求：原参考身份和候选不变、不同试演/正式设备及 execution/episode、实际
到达和停顿验证、回到实测原起点的 0.01 m/rad 范围内、速度为零、持久成功档案重开回放。
动作美感、音乐节拍、障碍物避让、视频姿态提取和跨任务经验复用不在此完成条件内。

## 复现

在调用进程的本地环境配置所选 API key，不把密钥写入参数、日志或仓库：

```bash
./output/learning-sim-qualification-20261005/qualified-binaries/kinetra-supervisor --learning-sim "$PWD/output/learning-sim-qualification-20261005/qualified-binaries/kinetra-worker" deepseek deepseek-flash '跳一段温和的舞蹈，回到起点并停稳'
```

上述命令使用本轮通过完整验收并保存的入口；如需运行共享目录最新源码，可先执行
`cargo build -p kinetra-worker -p kinetra-supervisor`，再使用 target/debug 下的对应入口。
也可明确选用 `openai` 和已配置模型；本轮 OpenAI 没有真实供应商联调证据。
worker 启动时会移除两种模型密钥，打印本次证据目录。网络错误、模型超时、额度耗尽均如实
结束或返回失败，不能将旧成功结果当作本次成功。

## 本轮验证

真实供应商：Runifold→DeepSeek `deepseek-flash`，真实公开 GitHub 搜索及 README 获取。
检索到 `tgishor/Multi-Robots-Choreography-Controller` 的公开 README 前缀，实际 retained-byte
SHA-256 为 `200b5b988f47e3bd79e23e02927edc21e509cc0d34638cef0e7115a192de5045`。
内容描述机器人编舞和音乐驱动运动；没有读取其图片、视频或执行其程序。

最终实现的中文正常目标为“请找一些机器人编舞参考，学着跳一段温和的小幅度舞蹈，动作之间
短暂停顿，给移动留足时间，最后回到起点并停稳。”模型自主产生四点候选，原模型调用 5 次、
候选 1 次、试演 1 次、运动 8 次；试演和正式执行各 1,284 条事件、384 个原停顿样本，
八段成功 episode 同步落盘后重开因果回放。最终 formal_verified/task_completed/stationary
均为 true，版本 1，返回原起点。此正常目标没有提供完整坐标或时间安排答案。
记录：`output/learning-sim-qualification-20261005/live/kinetra-learning-live-1791215635681213000.log`；
档案：`live/kinetra-learning-00000000000018dbad2161db5fc83a92/`。

档案失败异常分支修正后，使用相同中文自然目标重新进行最终源码的真实联调。模型第一版
三点动作被接受，但试演第二点无法在到达期限内收敛；实际停稳反馈显示姿态为
(0.1780 m, -0.0558 m, -0.1013 rad)，系统如实返回失败，原设备仍未执行正式动作。
模型自行把第一、二点幅度降低并增加到达时间，生成第二版本，随后通过试演及正式执行。
此轮没有给模型预置目标坐标/时间表或要求其故意失败。原模型调用累计 7 次、候选 2 次、
试演 2 次、运动 8 次（失败试演 2 次、成功试演 3 次、正式 3 次），原参考与预算保持不变。
成功试演和正式阶段各 939 条事件、496 个停顿样本，六段 episode 保存后重开回放。
最终 task_completed/formal_verified/stationary 均为 true，版本 2。此证据直接覆盖
真实试演失败→模型修改→原设备正式执行的完整闭环。
最终记录：`live/kinetra-learning-live-1791216399625532000.log`；
档案：`live/kinetra-learning-00000000000018dbadd389f4ce384eac/`；
对应源码摘要与已调用二进制 SHA-256 记录于 `live/final-model-build.json`。

固定源码副本再用同一中文自然目标真实联调：首版时间安排被静态检查拒绝（无运动）；
第二版实际试演未能按时完成最后一段，停稳后返回真实失败；模型第三版降低动作幅度并
修改时间安排，成功通过独立试演和正式执行。原模型调用 8 次、候选 3 次、试演 2 次、运动
9 次，预算和原参考未重置。成功阶段各 861 条事件、522 个停顿样本，共六段重开回放。
记录：`live/kinetra-learning-live-1791217811778745000.log`；
档案：`live/kinetra-learning-00000000000018dbaf1c0d00daa868cc/`；
源码/二进制对应记录：`live/frozen-model-build.json`。后续仅调整了测试中的启动等待和诊断，
不涉及此闭环实现；对应固定副本原输入保存在 `run-5-frozen-original/source-before.json`。

受控拒绝/修改目标明确要求模型首次提交越界的 400 mm 偏移，以测试拒绝机制，并给后续
修订以小幅度、短保持和足够移动时间的约束；不是无约束自主任务的成功率证据。首次候选
被 OutsideBodyRange 拒绝，motion/trial 都为零；模型生成第二版本后实际通过试演和正式
执行，原候选累计 2 次、试演 1 次、运动 6 次，原参考与预算均未重置。各阶段 627 条事件、
600 个停顿样本，共六段成功 episode 重开回放。
记录：`live/kinetra-learning-live-1791215461215748000.log`；
档案：`live/kinetra-learning-00000000000018dbacf8c402c98038dd/`。

本轮共八次不同源码阶段/约束的探索联调：五次完成，三次因检索无结果、旧容量限制、时间
安排和候选额度耗尽失败。全部日志保留于 `live/`，不得把这些混合阶段的 5/8 当成最终实现
的稳定性评估。`live/runs.json` 保留失败和成功；`live/verified-pair-checks.json` 独立复核
保存参考的确切字节 SHA、候选/试演/正式版本、身份互异及原起点终止条件。

新增协议行为测试覆盖闭合字段、重复字段、版本、容量、极值和字节身份替换；core 测试覆盖
舞蹈目标和最低双阶段预算；模型适配测试覆盖学习工具范围、原 call identity、权力字段拒绝
及独立有限额度。新增五个实际 worker 进程测试覆盖越过试演/错版本拒绝、持久回放完成、
越界候选及实际时间失败后的不退款修改、模型额度耗尽后的独立取消、父进程 EOF，以及正式动作完成后的档案冲突失败。
档案冲突测试明确核对 motion_executed=true、task_completed=false、stationary=true、
retry_allowed=false、原运动额度为 6 次、无正式成功结果文件、任务关闭，避免把证据写入失败
错误描述为未发生运动，或让模型重复正式动作。
试演/正式执行的十三个本地行为测试包括原 permit/episode 身份重用拒绝和活动正式段取消停稳。

最终固定源码副本已完成 fmt/check/clippy、13 crate 架构声明检查和 workspace/all-targets
回归：45 组、1,838 项通过，0 失败、0 忽略。403 个所选 Rust/Cargo/proto 输入在资格期间
一致，首次交付扫描时当前共享目录的这些输入与已通过副本完全相同。`checks.json`、前后源码摘要、
`handoff-source.json` 和完整日志位于 `output/learning-sim-qualification-20261005/`。
通过的 worker/supervisor 二进制保存在 `qualified-binaries/`，其 SHA-256 在 qualified-build.json。

验收过程中保留了完整失败历史：首次全仓 1,830 项通过但有五个并行输入变化；第二轮被
后续动作完成后的档案错误反馈修正取代，未宣称通过；第三轮出现原有视觉代理 relay 5 秒
会合超时，单独 14 种故障测试重跑通过；随后共享目录新增离线 TaskTransitionArchive 定义，
Episode schema 摘要未同步导致冻结校验失败。校验摘要现已按实际 schema 字节修正，未改变
已有 Archive 消息字段或读写逻辑。固定副本仍复现 relay 超时，因此测试会合等待改为其本来
配置的 10 秒 handshake_timeout，并在启动提前失败时立即报告真实错误；没有放宽生产
启动期限、动作安全或成功判断。最终完整矩阵通过，包括此原有视觉故障测试。各次原始
记录在 run-1、run-2-superseded、run-3-native-timeout、run-4-stale-schema-digest 和
run-5-frozen-original 中保留，不能把早期未固定或失败的检查算成最终通过。

固定源码和已验证入口使用独立临时副本，避免并行改写测试输入或被子进程重新加载的测试
二进制。保存所选源摘要和入口二进制后释放其大型构建缓存；后续共享修改需另行验收。
原生 ONNX 库和预构建 episode_archive 示例明确启用。尚无 Linux、最低 Rust 版本、
OpenAI 真实供应商、MuJoCo 人形、摄像头、真机或生产认证接口的新增资格。

## 最后共享目录变化

完成固定源码验收、首次一致性交付扫描和报告整理后，共享目录又有 2 个输入更新：

- `crates/kinetra-worker/src/autonomous_sim/evidence.rs`
- `crates/kinetra-worker/src/autonomous_sim.rs`

这些后续任务转换改动不能沿用固定输入的 1,838 项完整通过结论。
本轮舞蹈闭环实现文件、模型工具、检索适配器及自身测试保持已验收版本；差异列表及当前
摘要保存在 handoff-source.json。后续目录完整资格需与其余并行工作统一验收。
此限制不改变已观察到的真实模型检索、反馈修订、正式仿真执行和档案回放结果；
qualified-binaries 中保留了通过完整验收的入口。

最后共享目录增量检查：fmt、workspace/all-targets check、clippy -D warnings 均通过，
五个学习仿真实际进程测试全部通过。日志为 current-fmt.log、current-check.log、
current-clippy.log、current-learning.log；此增量检查不能替代后续修改的完整全仓回归。
