# World最终回执的明确拒绝原因

上轮并发2的既有实际子进程矩阵曾返回 Evidence(Completion)，当时无法区分
错误回执类型、解码失败、缺失最终事件、原命令/反馈不一致或独立物理限值。
本轮先用当前完整源码执行同一原生视觉矩阵，并发2的69项全部通过，227.66秒；
日志 `/tmp/kinetra-concurrent-completion-dev-current.log`。这次没有复现历史失败，
不能宣称其根因已经确定或问题已修复。

## 拒绝原因与原始数据

既有 WorldEvidenceRejection 新增 Receipt，包含 WorldReceiptRejection 和
WorldReceiptField。明确区分已封口、接收模式之外的回执类型、互斥结果并存、
原 typed protocol 解码错误、最终事件/回执缺失或过早、原证据字段不一致，以及
未被独立策略完整证明的终止。解码错误保留原 EvidenceError；通过
WorldSessionReceiverRejection 的标准 source 链仍可读到它。诊断不能建立
物理失败/成功或新的执行权限，实际生产调用仍通过原 WorldEvidence 错误返回。

成功回执仍逐项检查原许可action、原ACK、原实际反馈、独立原目标、验证pose、
原最后验证时间和结论、实际stationary、最后真实Stop以及四个独立物理限值。
用有限枚举和固定数组指出第一次失败的字段；所有原布尔条件保留，没有放宽
浮点逐位校验、来源/期限/租约/许可/安全或完整原始history条件。原最终Source
检查仍先执行，未知终止profile仍保留原有Completion或其他原拒绝语义。

三个实际session收尾模式（仅成功、仅终止、冻结策略下两种结果）共用有限纯
语法门槛；原成功/终止proof仍完整独立检查。仍在最终整批trial通过后才提交和
给出ACK序号；拒绝保留原前缀并永久poison，封口后不能再接收另一结果。
这不改变帧身份/correlation/sequence、执行状态、真实设备、Scope或传输期限。

既有19例实际子进程失败路径增加有界原最后12项事件和原wire成功/失败回执
metadata、具体case/first_sequence；诊断不复制原sensor/model bulk payload，也
不修改原消息、归档或执行规则。以后真实拒绝可以同时看到具体门槛和原证据，
不能用这些未被接受的字段制造可信结果。

## 原生行为证据

新增实际原生来源、实际仿真owner和独立scope矩阵，明确注入控制时间。保留
原有效prefix，分别构造14种完整或结构一致反例：缺失observation、错误派生
metric、错误终止类型、互斥回执并存、缺失receipt、receipt过早、同一外来action
同时替换receipt/ACK、外来target、receipt反馈pose替换、原final结论替换、原
final验证时间回拨、独立position tolerance为零、真实完整成功后再次提交、
仅替换ACK action导致原typed receipt解码错误。结构合法的外来action/目标/反馈
需要经过原protocol decoder，才能进一步验证与原真实history的拒绝关联。

每例精确断言第一次拒绝的枚举值、标准error source是否保留、原前缀不变、
无最终ACK序号、poisoned重试仍拒绝。封口例先证明完整原成功，再核对原全部
history不变。这些是可信数据对比的反例，不是生产并发故障已经复现的证明。
专项14例通过，12.96秒；日志 `/tmp/kinetra-receipt-diagnostics-dev-native-fixed.log`。

## 边界和开发记录

只在既有platform process/validation的公共导出、world_validation、world_retention
和worker vision_tests五个源文件中修改，无新crate、目录或模块树、依赖、schema、
模型、RGB或启动配置。world_validation为718行，单一独立有限World证明和拒绝
类型职责；world_retention为500行，单一原子有限收尾职责，均已复核。
大型fixture继续测试例外；新public错误类型有文档和原生正反行为覆盖。

首轮编译发现测试使用不存在的is_degraded getter，移除该假设，直接用公开的
poisoned重试验证；缺少最终事件的反例保留两个原Source检查，防止空批次先
触发不同的Stream错误。原编译日志保留。严格lint要求局部use在语句之前，
已移动原import，未放宽lint，修复后零警告。最后冻结整个源树做双平台资格。

此前未解释的并发拒绝仍待真实证据，不把新错误分类或一次并发通过称为修复。
完整愿景goal继续active，总体工程估计约63%；真实传感器/硬件、其他失败组合、
认证及独立CLI/host-replay依赖提案继续保持原状态。

## 最终冻结验收

冻结后 macOS 和 Linux 分别完整通过1,677项测试/37组，零失败、零ignored。
macOS fmt/check/clippy（零警告）/test全部成功；Linux locked/offline完整check/test
及实际原生适配通过。两端原生Worker各70项，macOS 342.00秒、Linux 352.04秒；
73个完整行为标记各出现一次，Agent 26项、ONNX视觉16项均启用真实原生库。
两端537个输入指纹完全一致，运行前后未变；相对上轮只变更上述五个既有源文件。

实际监督入口两端均Verified、stationary、完整stream、精确最终ACK、Clean并回收。
macOS generation `95db9410ba0c832b9e4339a79ff5c531`，物理事件2287；Linux
`7730707bac4099249e49c0b2e9921a8c`，物理事件2404。独立SDK均重开World 3项、
calibration 1项和完整物理流，Completed/Verified；scope仍为world-calibration-physical，
model_deployment=not_evaluated。实际local Run、FileCheck兼容、目录不覆盖和
错误输入/模型无成功也通过独立核验。

独立验收器 `/tmp/kinetra-verify-receipt-diagnostics.py` 成功，报告
`/tmp/kinetra-receipt-diagnostics-qualified-verification.json`；核验日志
`/tmp/kinetra-receipt-diagnostics-qualified-verification.log`。完整命令日志为
`/tmp/kinetra-receipt-diagnostics-qualified-final-*.log` 和
`/tmp/kinetra-receipt-diagnostics-qualified-linux-*.log`，两端源码清单为
`/tmp/kinetra-receipt-diagnostics-qualified-{mac,linux}-source-manifest.json`。
Linux只读挂载、断网、独立IPC，固定ARM64镜像和原生库，无新增依赖；专属容器
`153fa347b3ed4618f4d1bbb3fcf6e87fc004226bf383f8731dbf88b9107c8fe2` 已停止、
删除并独立确认不存在。归档和失败诊断日志保留。

本轮验收证明明确拒绝原因和原始证据保护，不能证明历史偶发并发拒绝已经修复，
也不能替代真实相机/硬件资格或认证。完整愿景goal继续active，工程总体估计约63%。
