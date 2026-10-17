# 第五十八检查点：真实学习失败与原物理证据联合核验

完整愿景仍 active。本次把第五十七检查点的学习模型记录器实际接入 DeepSeek/Runifold 仿真学习，并新增只读独立核验工具 tools/qualify_learning_record.py。没有 Rust、crate、依赖、协议或控制参数修改；不以失败任务冒称成功学习、正式舞蹈完成或跨任务经验迁移。

## 两个真实任务

使用当前已验收二进制和 DeepSeek deepseek-flash，先后运行两个具有独立 task/session 的学习任务。各自正常访问 provider catalog 与公开 GitHub README，适配器保留最多 1,600 UTF-8 字节的片段及 truncated 标记、原来源 URL/抓取时间；这不是完整 README 或视频理解。原身体均为 SimMobileBase，要求八秒舞蹈、至少三个 cue、两个非 home 目标、最终返回并停稳。第二个任务说明强调少量动作和留足回程时间，未提供候选坐标、完整动作脚本或放宽安全、时序、候选、试演、模型额度。两个独立任务不是同一任务预算重置；不把第二次尝试称为跨任务经验检索。

第一任务 14 次真实模型响应/140,000 保守 reservation，实际 provider 报告 input=66,242、output=2,277。先有两份候选因 ImpossibleTiming(3) 被拒绝，接受 revision 3 后四段试演前三段 Completed，末段返回 home 超时，实际停稳且保留四份原 Episode。模型据实际失败把目标和角度减小形成 revision 4；再次试演前三段 Completed，末段仍超时。第二次失败的已用预算 [8,0,8,1,1,4,2]，候选额度已经耗尽。后续提案未获得新预算/动作；原最终封闭为 CallerFailed，原退出码 2。

第二任务 12 次真实模型响应/120,000 保守 reservation，实际 provider 报告 input=41,569、output=1,460。两份候选在 ImpossibleTiming(1) 拒绝，又有一次 schema 修正消耗原候选名额；接受 revision 3 时 candidates 已为 4。第一段试演在 1,000ms 安排下未能达到目标并停稳，原 Terminal Episode 保存。原已用预算 [1,0,7,1,1,4,1]，后续候选由于原预算耗尽拒绝。此任务也以 CallerFailed、退出码 2 结束。两个任务均没有成功的正式执行证据。

合计 26 次真实模型调用、2 次 catalog、3 次失败试演、9 次已发生运动尝试；九份 Episode 为六份 Completed 加三份 Terminal，不能把单段 Completed 当作舞蹈任务完成。没有新 API 用于离线核验，没有重新驱动历史设备。

## 联合核验与证据边界

外部明确选择独立 model Root、Close、原 task JSON 和 recorder clock、model/physical 目录。工具不自动追随模型 context 中的路径，不启动 Worker，不持有设备/许可，不访问 provider。读入限制为每份 1 MiB、每目录最多 256 文件，no-follow、普通单链接文件、有限读取；独占私有输出目录。未知 JSON 重复字段拒绝，公共 Rust --learning-model-replay 继续负责完整封闭历史、原消息/工具/schema/反馈、原时序和累计预算核验。

独立核对 original-task 与 model task/session、原 bootstrap、公开参考实际保留 UTF-8 片段的 digest、原模型 candidate 与实际接受并存储的候选逐字段一致。已交付反馈的实际 status 计数/时间不得回退；失败 summary 的原 scope、时钟、截止时间、原预算及实际停止时间与父任务反馈关联。每个物理 Episode 直接检查 checksum、全事件 execution/episode/clock、principal/session/revision、目标坐标系和候选 cue 编译坐标、实际观测设备，以及失败最后实际 pose 和零速度。原物理浮点值与保存 summary 精确相等。公共 episode_archive 冷重开九份原档案，核对完整因果重放和 Terminal/Completed、task/session、原 execution/episode 身份；两个任务和三个独立试演设备的身份不会相互替换。

模型工具反馈是 Supervisor 原交付的 Runifold 归一化内容，不是原 Worker 原始 stdout 流。第一任务两个反馈标量存在原 JSON 经归一化的一个 ULP 差异，逐项记录：y_meters=0.009776190125793541→0.00977619012579354、heading_radians=-0.009393675215390473→-0.009393675215390472；各差 1.734723475976807e-18。仅对应反馈投影允许且记录这个差异，原二进制物理 pose 与保存 JSON、编译坐标不使用容限。第二任务没有此差异。

两份末尾原提案没有工具结果：第一份为 normalized decision rejected 的候选提案；第二份 normalized decision accepted 的 execute 提案超出当前阶段，原 Supervisor 达到 schema 修正上限返回。封闭失败历史可保留该原提案，但不能凭 accepted 推断已执行、成功或收到物理反馈。核验显式 pending_terminal_proposals outcome=unavailable、execution=not_inferred、all_tool_outcomes_available=false。该事实使完整学习联合重放仍未完成。本工具即便看见正式完成反馈也不宣称独立验证整个舞蹈质量；formal_success_path_qualified=false、task_success_independently_verified=false，本轮仅资格覆盖这两个真实失败任务的已记录反馈/动作关联。

## 复核与拒绝

保留两份原证据、独立 Root/Close/task-origin 与 SHA；原临时 Worker 目录和保留物理副本逐文件 SHA 相同。两个真实模型封闭历史以及九份原物理档案通过公开只读入口重放。

十项独立副本验证：错误原 task、篡改参考、篡改接受候选、替换 summary 设备、缺失 Episode、跨任务替换 Episode、截断 Episode、缺失已交付反馈、符号链接来源、超长来源，全部非零拒绝且不生成 verification.json。原模型和物理来源前后 SHA 不变。初版独立核验错误假定末尾 accepted 决策必有工具结果，拒绝了第二个真实失败记录；修正的是核验对合法 CallerFailed 的边界，明确记录 pending outcome 不可用，没有改变原文件、实现、预算或执行结果。初始拒绝日志也保留。

本轮没有 Rust 修改；当前 782 编译输入和三个二进制 SHA 与第五十七检查点最终资格完全一致，复用其完整七阶段、2,289 tests / 58 groups、13 crate 与 19 独立脚本结果，不声称本轮重新跑过全 Rust 回归。新增 Python 工具通过语法检查、两个真实任务重开和十项负向检查。第五十五检查点视觉 Deadline、第五十七检查点 Memory 容量首次失败及未确认根因继续保留。

最终目录 tmp/learning-physical-joint-qualification-2026-10-15/，以 case-0-final/verification.json、case-1-final/verification.json、negative-final-verification.json、checkpoint-summary.json 为准。真实任务原目录记录在 case-0/1-arguments.json，第二任务另保存 previous-failed-task-directory.txt 指向第一任务，失败不被覆盖。

## 本次证据改变的下一步

现场验证表明当前候选时序反馈仍不足以让模型在有限尝试内可靠收敛。另发现 LearningOwner::failed 的 can_retry 仅检查任务存活、取消和 formal，未检查候选/试演剩余额度；两次真实任务在 candidates=4 后仍给出 retry_allowed=true，随后只能拒绝更多提案，浪费原模型额度。下一步修正原预算下的真实恢复资格和耗尽后的终止，并改进可解释的候选时序反馈；不增加旧预算、退款、自动重置任务或预设成功答案。

成功学习任务的完整 model/physical 联合验收、跨任务失败经验检索、完整失败停顿样本、视频、训练、实机及完整愿景继续未完成。
