# 视觉 Episode 原事件查看验收

日期：2026-10-04。原愿景要求事故复现能看到感知、意图、安全、动作及反馈。
本次在既有 Agent SDK 离线示例增加显式 `--events`，让通过原可信联合回放的
三流记录可逐条查看。没有新模块边界、crate、依赖、schema 或设备行为；
公开 Agent 进程的依赖扩展仍待单独认可。

## 行为与边界

参数必须是最后一个可选项，与原输出元数据/成对部署联合选项组合。原默认
摘要保持兼容。先独立配置、归档身份及三流回放，再完成所有已请求的可选
绑定/部署验证；全部通过后才输出事件行，不将结构解码等同物理成功。

输出每条原 World、calibration、physical 事件，包含原序号、事件/episode/
execution标识、原记录时间和证据时间及各自clock、kind和完整类型化payload。
记录与证据发生可以有时间差，字段分别保留，不重新采样、不改写时间或身份。
大传感器数据仍是原句柄/描述符；没有复制RGB/张量字节到一般事件快照。

保留各生产者原序列，不按不同clock的裸纳秒数推断跨流总顺序。输出明确报告
original_per_stream / cross_stream_order=not_inferred。打印完全部事件后才有
完整尾行；stdout失败返回原I/O错误而不输出complete。运行在离线应用路径，
没有控制线程I/O、AI调用、设备句柄或新的动作权限。

## 行为证明

四项示例测试检查两种原时间、不同clock、完整因果身份、原流顺序、输出中断
无完整尾行，以及重复/未知/错位选项在I/O前拒绝、配置先读且无事件输出。
路径值恰好为 `--events` 时仍作为信任文件、输出元数据或尝试结果路径；仅独立
末尾选项启用事件打印，避免改变已有命名路径的含义。
表示层fixture不冒称有效World/校准归档；实际流成员关系由原联合回放核对。

既有实际supervisor入口测试新增独立SDK执行：真实子进程录制并关闭后，读取
同一原三流并逐条比较全部原事件字段与payload，核对所有记录数量、顺序和
完整尾行，保留原文件不覆盖行为。真实入口的显式部署选项组合也参与资格。

开发中修正测试局部变量遮蔽；抽取事件核对helper避免扩大原测试函数职责，
并修正其多余借用。首次静态检查失败日志保留于
`/tmp/kinetra-original-events-lint-failed-*`，尚未完成的Linux资格已主动停止且
原专属容器独立确认移除；这些结果不计作最终资格。没有放宽语义或安全门槛。

## 最终资格

最终参数兼容性修正后重新完整核验：macOS两线程、Linux单线程各1692项/
37组，零失败、零ignored。Worker145项、其中78项视觉，84个原生行为标记各
恰好一次；Agent原生26项、ONNX原生16项。539份源码/合同/冻结模型输入的
前后及跨平台指纹相同，相对先前离线重放资格只有示例与Worker测试两文件变更。

macOS完成fmt/check/clippy（-D warnings）/workspace all-targets test四项门槛。
固定Linux镜像完成check及完整test；该镜像未安装rustfmt/Clippy，不声称通过
这两项。protoc35.1生成DTO逐字节不变，12个crate架构元数据检查通过。

两平台实际supervisor入口退出Clean、子进程reaped、原流完整、最终精确ACK，
动作Verified且Stationary；独立SDK三流Completed及原部署区间校验通过。
Mac实际generation为856c14eddafa50d98abfcee4a8c429fb，2548条物理事件；Linux为
06c926995bc59cdfcef70af1aef9b398，2602条物理事件。再加各自3条World与1条
calibration，原事件查看分别打印2552/2606条，完整尾行一致。独立原生重放
仍核对全部4096概率逐位及完整原投影，原失败任务保持Terminal。

最终证据位于`/tmp/kinetra-original-events-path-qualified-*`，独立验证器
`/tmp/kinetra-verify-original-events-path.py`退出0，结果保存在
`/tmp/kinetra-original-events-path-qualified-verification.json`与同名.log。
专属Linux容器0bec9d03f34e152397d0b6542045de74a7463c5f6e8a61c1c252ad53c48595fa
已停止、移除并独立确认不存在。修正前1691项资格保存在
`/tmp/kinetra-original-events-before-path-fix-qualified-*`，不冒充最终源码资格。

本次证明离线原事件可检查，不证明实时日志、原始传感器真实性或真实硬件安全。
历史UnexpectedEof根因仍未证实；公开Agent依赖方案仍待独立认可。整体愿景
继续active，工程估计约63%，不将单项检查点当作整个视觉模块完成。
