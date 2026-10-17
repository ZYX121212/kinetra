# 第五十九检查点：原预算下的学习继续资格与终止

完整愿景仍 active。本次直接修正第五十八检查点两个真实失败任务暴露的问题：候选额度耗尽后，原失败处理仍给出 retry_allowed=true，随后只能拒绝模型继续提交的候选。保持原任务、上限、已用计数、时钟、可信控制器和归档规则，不用扩大额度或预置成功候选掩盖失败。

## 实现

既有 Worker 学习模块内增加私有 continuation 检查，读取原 TaskWorkBudget 和声明，不预留、不退款、不重置计数，也不生成 permit/设备句柄或完成证明。Candidate 阶段至少需要一个候选名额、一个试演名额、原 minimum_cues 的两遍 motion（新独立试演和正式执行）、三次后续模型调用；Trial 阶段对当前已接受候选的实际 cue 数要求两遍 motion、一个试演和两次后续模型调用；Execute 阶段仅要求当前 cue 数的一遍 motion 和一次后续模型调用，不再次要求候选或试演名额。通过是必要条件，不是对模型质量、网络可用性或试演成功的保证。

检查原仿真截止时间的排他边界和独立 host deadline；Candidate/Trial 至少留出两遍原舞蹈 duration，Execute 至少一遍。已使用的当前模型 reservation 保留，不把它误当未来调用重复要求。原 Model、Search 预留命令本身不在新阶段边界误停当前调用；实际工作仍走原预算 reserve 和完整可信执行/再验证。

失败动作先沿原流程停止并保存可重放原 Episode，再决定是否有继续完成原目标的最低额度。耗尽时明确 retry_allowed=false、must_submit_new_candidate=false、Stopped，并以 status.continuation_blocked_by 给出 candidate_budget/trial_budget/model_budget/motion_budget/original_deadline 等具名原因。拒绝候选及 schema 修正也在实际结果边界重查；没有新运动或额外模型调用。接受候选与能够继续执行仍是不同事实：可以保留已接受候选，但因后续额度不足关闭任务，不能声称执行成功。

Supervisor 对被拒绝候选的 schema 反馈保留 Worker 原 status，不再丢失预算耗尽终止状态。原反馈持久交付后，Stopped 无可提供工具，下一次模型预算预留之前即返回失败/清理；不再让模型在已关闭任务上继续循环。没有新供应商、crate、依赖边、协议字段或实时路径 IO。

## 验证

七项新增行为：四类原剩余额度的准确最低边界且不改变计数；原 180 秒截止前两遍 duration 的排他边界和 host expiry；缺失候选的 Trial/Execute 拒绝；第四个无效候选后实际进程关闭/零运动/零模型；最后候选的失败试演先保存原 Terminal Episode 后不再允许重试；最后候选和第三次试演仍可正式执行已通过同 revision、独立设备，原计数 candidates=4、trials=3、motions=8；实际进程在 model_calls=22 的候选后仍可用第 23 次试演、第 24 次正式执行完成，model_calls=23 的候选则因未来不足在零运动时关闭。

既有七项学习进程行为全部保持通过，含剩余额度下失败后新候选成功、取消独立于耗尽模型额度、归档冲突不得重试、正式执行与试演隔离。保留的新失败样本为 offline fixture，model/search=none，不等于真实模型学习。

最终冻结七阶段、13 crate 架构检查通过：Worker/Supervisor、archive example 构建，协议生成一致性，fmt，workspace check，Clippy -D warnings，全目标测试。2,296 tests / 58 groups，零失败/ignored；784 编译输入、1,216 全冻结输入，三个既有编译文件修改、两个既有模块内普通文件新增。没有 Cargo 修改。

21 项独立重放/核验脚本通过。新增六份原文件核对原 task/参考/candidate、原上限与 [1,0,0,0,0,4,1] 已用预算、实际停止时间、原二进制目标/观测和精确零速度，公共 Episode 入口确认 Terminal。末尾状态 Stopped/candidate_budget，不产生新动作或费用。既有两份真实学习失败的原模型/physical 使用本轮公共重放器再核验，14+12 次原调用、三次原失败试演、九份原 Episode 和两个末尾未知提案完全保留，不把新停止规则倒写进旧记录。既有真实 Knowledge、进度和容量失败及 GC/到期证据同样复核。

第五十五检查点视觉 Deadline、第五十七检查点 Memory 容量首次失败及未确认根因保持历史事实。本轮独立重放零新 API/零新执行；实际新增模型验证单独记载。

## 新增真实模型验证

完成资格后，使用与第五十八检查点第一任务同类的原任务说明运行一份新的独立 DeepSeek deepseek-flash 任务；没有提供候选坐标/脚本、修改身体、安全、总时长或预算。原公开 GitHub README 适配器仍只保留最多 1,600 UTF-8 字节片段及 URL、抓取时间、digest、truncated，不是完整资料或视频理解。

本次模型在第一次候选的第二段实际超时后修改 candidate，在第二份候选的第二段再次超时后再修改第三份候选。两次失败先停止并保存原 Episode；新的 model request 包含前一次完整失败反馈，独立封闭历史重建与实际 request 内容对照通过。第三次试演成功后，虽 trials 已为 3，仍按原已通过 revision=3 完成独立正式执行，原最终状态 Completed、stationary=true。9 次真实模型调用、90,000 保守 reservation（原最大 250k），实际 provider 报告 input=29,851、output=856；1 次 catalog。原计数 candidates=3、trials=3、motions=10，无退款或预算延长。真实任务退出码 0，完整 model Root/Close 为 CallerReturned、九份原反馈全部可用，无末尾未知提案。

保留 47 份原模型文件、21 份原物理文件及独立 model Root/Close/task-origin。公共模型入口重建原九轮，公开 Episode 入口冷重放十份原档案：两次失败各一份 Completed 前段加一份 Terminal，后续试演和正式执行各三份 Completed。原接受候选、参考、principal/session/revision、实际目标/观测、独立设备与反馈逐项关联。原失败 heading 的一次一个 ULP 归一化差异单独记录（1.3877787807814457e-17），不放宽精确原物理/保存 JSON 对照。

另对成功试演和正式执行各 554 份停顿采样做独立核对，每段样本数 [302,154,98]。按原 Episode 的实际到达观察与编译时序核对三段 release；原最大 gap=100ms，原 source/version/frame、10ms TTL、单调时钟与原 task deadline 保持。该零速度仿真中的采样 pose 与对应原到达二进制观察精确相等，最后采样覆盖完整八秒。正式回到 home 的位置误差 0.004644880414757113m、角度误差 0.002435076582378848rad，均在原 0.01 门槛内，原到达 velocity 为零、采样 stationary=true。原停顿 JSON 不包含每个采样的原始速度分量；这是这些采样时刻和既有零速度仿真的证据，不是连续碰撞/动力学或实机证明。

六项采样副本故障：缺末采样、pose 漂移、sample gap、外来源、version 重放、过期采样，全部拒绝。原模型/物理文件和原 Worker 临时目录 SHA 保持一致，核验零新 API/零新执行。通用 tools/qualify_learning_record.py 仍标记 formal_success_path_qualified=false；补充的 new-live-learning-verification.json 只为这一个原样本增加完整候选/反馈/物理与 sampled goal 检查，不把它推广成所有正式学习任务的通用接口资格。

本次真实模型验证覆盖“最后一次试演成功后仍可正式完成”，没有新真实模型耗尽关闭样本；后者由前述实际 Worker 的确定性预算测试验证，二者分开报告。新增真实任务目录见 tmp/current-learning-continuation-live-directory.txt；本轮新 API 总数为 9 次模型加 1 次 catalog，不与独立重放零 API 混记。


最终目录 tmp/learning-continuation-qualification-2026-10-15/，以 qualification.json、independent-verification.json、learning-continuation-verification.json、previous-real-learning-verification.json、checkpoint-summary.json 为准。文档更新后再核对全部编译输入与三个二进制 SHA。

本次解决必要原额度下继续资格与耗尽终止；候选时序反馈的可解释性与真实模型成功率仍需改进。可复用的通用学习联合重放接口、跨任务经验、完整失败停顿、视频、训练、实机与完整愿景继续未完成。
