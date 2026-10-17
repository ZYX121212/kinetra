# 第五十六检查点：失败学习试演的原始物理 Episode

完整愿景未完成。本轮继续已认可的 0.9 学习链路，补齐失败试演可供后续经验提取的物理证据。已有真实模型反馈修正记录保持原样；本轮先验收受控仿真失败，不以新归档冒称新的真实模型学习、跨任务迁移或视频理解。

## 实现

独立试演和正式执行沿用同一可信执行路径、原候选/参考/身体版本、独立设备和原父任务预算。控制记录器仍在运动前预分配；结束或受控停止后，失败结果只保留完整已启动 Episode 的不可变事件、身份和 loss 标记、原 compiled candidate、实际失败设备观察与具名原因。没有 device/permit/controller handle 进入结果，更不提供给模型。

持久步骤在控制之外执行。每个无 loss、具备终止结构的原 Episode 用既有版本化 EpisodeArchive 保存，exclusive 0600 创建、sync、冷重开并完整 causal replay；只接受实际 Completed 或 Terminal，已完成的前序单段也不能把整个舞蹈失败改写为成功。写出带版本 1 的 failure JSON，保存原 task/session/deadline、参考 digest、候选文件/修订、body version、原 compiled origin 的 source/version/time/frame/pose、实际失败设备/最后观察、完整 Episode 身份/相位/事件数和原限制/已用预算。所有新学习证据文件显式 0600，目录沿用 0700。

保留部分停顿采样/完整舞蹈质量重建尚未实现，明确 partial_hold_samples_recorded=false。本次能证明完整终止物理 Episode 与实际停稳，不称为连续物理性质、音乐拍点或全部失败类型的完整采样。缺失实际观察、loss、不完整/无法重放的 Episode、写入冲突或 IO 失败不产生已确认归档，返回 failure_recording_unavailable 并关闭任务、禁止重试，不覆盖原文件或伪造未发生动作。

成功归档的失败试演可继续提交新候选，但原 motion/trial/candidate 累计保留。父任务仿真时间前进到实际失败设备的停稳观察时间，不能停留在停止前最后控制回调；后续墙钟等待继续映射入原任务时间。原任务过期、取消或正式执行失败保持终止，原授权/预算不刷新。后续成功使用新 revision 和独立身份，旧失败文件不得被改写。

## 验收范围

新增实际 Worker 测试提供固定参考与受控过紧时间安排，产生真实试演终止：失败 motion/trial 各一、正式设备未移动，原限制 [32,2,24,48,3,4,3]，已用 [1,0,0,0,0,1,1]。直接独立解码/因果重放原 Terminal Episode；再提交新候选完成试演/正式动作，总 motion=7、trial=2，原失败 bytes 不变。另一实际进程在失败 Episode 目标文件预置冲突，确认真实失败动作计数保留、原文件不覆盖、无成功 summary、任务 Stopped 且 retry_allowed=false。

原五项 learning-session 行为继续通过。刺激是明确 offline fixture，不是真实检索或真实模型输出；不以本次结果替代 0.9 真实模型、搜索、L3 跨任务经验、L4 视频或实机验收。没有新 crate、依赖边或实时协议字段；新增普通文件均在既有学习模块中。

最终重新冻结的完整七阶段全部通过：Worker/Supervisor 与 archive example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings、workspace 全目标测试。2,284 tests / 58 groups，零失败/ignored；13 crate 架构检查通过。779 编译输入、1,208 全冻结输入，相对第五十五检查点修改五个既有编译文件、增加两个既有模块内普通文件，无 Cargo 依赖或协议边变化。

18 个独立重放/核验脚本全部通过。新增独立检查 18 份原文件，逐字段核对原任务、参考 UTF-8 digest、两版候选、compiled origin、body/设备/frame/clock、原限制与已用预算及实际停止时间。原失败 Episode 的二进制事件直接核对实际提出的目标、principal/session/revision、观测设备和零速度；实际位置与保存 failure JSON 精确一致。按既有 PlanarDanceBody 的精确角度归一化核对编译目标，未放宽物理坐标比较。

公共 episode_archive 分别冷重放七份原 Episode：第一份 Terminal，真实物理终止为 Failed/Policy/DeadlineExceeded；后续六份为 Completed。七份 execution/episode 身份均唯一，两个试演设备与正式设备分别独立；父任务时间不早于失败设备实际停止观察。独立副本截断失败 Episode 后，公共入口明确非零拒绝。原文件 SHA 前后不变，不重新驱动设备。

保留的 failed-feedback.json 是测试 Session 解析/重新编码的归一化反馈对象，不是原 Worker 原始交付字节。其 x_meters 与原保存 JSON 仅差一个 ULP（1.3877787807814457e-17）；记录两数及精确上界，其他字段严格相等。原二进制物理观察与保存的失败 summary 位置仍逐值精确一致，不把该舍入容限用于原物理数据。初次核验对反馈副本、编译前 heading 和公共入口的带类型 hex ID 显示做了错误假设，修正的是独立脚本，保留失败说明，不修改实现、原记录、时钟、预算或物理成功判据。

旧真实 DeepSeek Knowledge/进度任务的原 model/Memory/Context/planning/physical 记录、旧容量失败、Source GC 与到期清除证据也用本轮构建串行复核通过。新增试演刺激 provider=none、search=none，样本七次原运动尝试不等于七次新模型动作；本轮零新 API，离线复核零新执行。第五十五检查点首次视觉 Deadline 失败及未确认根因继续留存，未借本次通过改写其历史。

最终目录：`tmp/failed-learning-episode-qualification-2026-10-15-r2/`，以 `qualification.json`、`failed-learning-verification.json`、`independent-verification.json`、`checkpoint-summary.json` 为准。最终文档更新后再次复核全部编译输入和三个核验二进制 SHA。

本次补齐可完整终止的失败物理 Episode 归档；部分停顿样本、无法终止/loss 前缀归档、完整学习模型原记录、失败经验跨任务检索和真实模型迁移仍待继续。不代表 L3/L4、视频、训练、实机或完整愿景完成。


首份冻结检查在回归尚未完成时主动中止：源码复核发现两个旧取消测试只检查错误链第一层；新增数据包装保留了原停止原因，但原原因现在位于 source 链内。仅修正这两项测试沿完整错误链核对实际停止证明，相关 13 项试演/正式执行测试全部通过；没有弱化取消、回执、停稳或预算判据。原未完成检查与中止原因保存在 `tmp/failed-learning-episode-qualification-2026-10-15/`，不能算完整资格。新目录重新冻结并执行全部七阶段。
