# 公开视觉调用与原准备证据绑定

日期：2026-10-04。项目所有者明确回复“认可”，已批准公开视觉Agent进程方案。
本实施检查点加入worker/supervisor→Agent两个生产依赖，同步机器元数据和
AGENTS.md。Agent生产边界保持core/protocol/runtime，platform仍只依赖core/
protocol；没有CLI→Agent或supervisor→runtime直接依赖，也无新的外部依赖。

## 真实连接所需的父端门槛

platform现有WorldPreparedEvidence新增`bind_agent_session`：调用者给定原公开
请求、原Accepted、独立调用配置及已关闭重开的原准备文件。完整selection
必须逐字段等于原proposal的selection；原场景revision/source/version/时间不能
静默变成同一实体的新记录。session/invocation/correlation/skill/revision、原
requested_at/deadline及Accepted的session/invocation/execution/原时间均检查。
随后复用原独立source/calibration/grant/lease绑定，不从消息重建新的权限。

Accepted只是SDK语义准入元数据；当前SDK的accepted_at等于原requested_at，
这里保持既有契约，不将该客户端声明时间当作实际owner当前时间。实际owner
仍须在自己采样的决策时间核对来源/校准和会话后进入begin_agent。call中的
执行/intent等策略必须独立确定，不能抄Accepted而后宣称身份验证。

## 行为范围

原生模型产生并持久保留的真实来源/校准、原World proposal与独占创建的准备
文件，在已有native前置准入测试中由新方法重新绑定。正例保留原proposal/
authority/heartbeat/lease结果；10项结构上有效的请求替换和4项Accepted替换
均拒绝。涵盖身份、revision、声明请求时间、期限、普通坐标降级、同一实体/
坐标但来源改变以及场景revision改变。旧原call的12项替换、原metadata的3项
替换和原文件不覆盖断言仍全部保留。

本检查点是依赖实施与可复用父端绑定API，不是实际公开Agent进程已接通；
测试没有用协议对象构造冒称SDK执行。现有私有实体进程仍按原路径执行。
实际公共发现/World读取/原selection调用/SDK owner认领/公共最终回执与真实
双平台新模式仍在实施。本方案已认可，不再重复请求同一认可。

## 生命周期组合中必须保留的约束

SDK AgentSession要求任务deadline在当前语义lease以内；现有内部视觉owner
起始心跳lease是一秒，而内部请求可为四秒。直接复制内部配置不能满足SDK，
不能删除DeadlineBeyondLease检查或绕过begin_agent来接通。公开模式必须给出
独立、来源限定的语义准入与实际控制liveness预算，并保留取消/断开/超时的
真实Stop及原原因；不能延长原source/grant/task期限来掩盖差异。SDK allocator
从1生成execution/intent，与原内部fd61/fd62不同；父端按新公共模式独立约定
并关联原身份，不能改写历史记录。

## 最终资格

最终macOS两线程、Linux单线程各1692项/37组，零失败、零ignored。Worker145项
中78项视觉，85个原生行为标记各恰好一次；本次是在已有native测试中增加
真实文件/公开合同的行为检查，没有虚增测试数量。Agent原生26与ONNX原生16
通过。Mac全部fmt/check/clippy(-D warnings)/test workspace all-targets通过；
固定Linux完成check及同范围test，该镜像没有rustfmt/Clippy，不借用Mac结果。

protoc35.1生成DTO逐字节不变，架构机器声明对12个crate检查通过。两端539份
源码/合同/冻结输入指纹相同且前后不变；相对前一最终资格仅Cargo.lock、两份
入口Cargo.toml、platform/world_call.rs和worker/vision_tests.rs五项变更。
AGENTS.md的新增批准边界单独保留原文，其变更由本次所有者认可授权。

现有私有视觉实际入口在两端Verified/Stationary/Clean/reaped、原流完整且最终
ACK精确。Mac generation为3d2cb804b24617986fab3622afb90e6b，2548条物理事件；
Linux为814ab68264b53f639a0b3e8905a473c5，2683条物理事件。独立SDK默认/原部署
联合回放Completed、原三流查看以及原生全概率/投影重放均通过。这仍是私有
入口兼容资格，不是新公开入口资格。

最终原日志、manifest与独立验证结果为
`/tmp/kinetra-public-agent-binding-qualified-*`；独立验证器
`/tmp/kinetra-verify-public-agent-binding.py`退出零，报告为
`/tmp/kinetra-public-agent-binding-qualified-verification.json`及同名.log。
专属Linux容器c3fa5043560030cb66a3f46190739a3b4031b3d60b4a9c4fa7b9fa594d4d3b43
已停止、移除并独立确认不存在。
开发阶段类型及严格lint错误均已修正，原失败日志保留于
`/tmp/kinetra-public-agent-development-*.log`，不放宽门槛或用失败结果作资格。
完整愿景保持active；真实相机/硬件和其他独立方案状态不变。

后续交接检查点：公共编解码器连续所有权移交、SDK原pending World读取及
倒置执行时间的owner拒绝已补齐，见[交接验收](audit-0.7-public-visual-agent-handoff.md)。
后续最新双平台资格为1696项/37组；本文1692项是原绑定检查点的历史结果。
