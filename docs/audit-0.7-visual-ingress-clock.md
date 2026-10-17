# 视觉入口心跳出队与决策时间

2026-10-04。调查连接中断时发现独立、可确定性验证的采样顺序问题。它是否导致
此前macOS UnexpectedEof，当前证据仍不足；不把这个修复称为原EOF根因修复。

## 生产路径改变

既有vision_execution.rs内部增加私有run_sampled，保留同一个admit/execute/
Stop/settlement流程。真实run_ingress_accepted先完成有界入场通知和一项Inbox
出队，再从原时钟采样本次决策时间，送给apply_control及原物理步骤。
此前先采样时间、再读取并发生产者的心跳，合法接收时间可能晚于旧决策样本，
从而触发Scope拒绝。新路径不改收到时间，不将其回填为决策时间，不扩展任何
原来源、grant、lease、任务或交付期限。真正晚于新决策样本的心跳仍被拒绝。

停止后不再消费控制信号；每个使用控制输入的转换至多一项出队和一个决策
时钟样本。没有额外AI/网络/文件等待、队列、buffer、依赖、模块或公共API。
标准Linux/macOS中的这一循环仍不声明硬实时保证。

run_controlled保留可信显式时间回调的原语义。仅cfg(test)的
run_ingress_controlled保留阶段测试接口：测试时钟在所选物理转换中注入信号，
记录该显式时间后出队。生产入口不用此测试接口，新增回归直接调用生产
run_ingress_accepted。测试专用接口始终保存原独立scope及原有验证/停止流程。

## 确定性证据

新增实际原生输入/模型、私有唯一Sim设备测试，决策时钟明确注入：
一，原先读时钟的顺序在10ms样本之后收到10ms+1ns心跳，重现Scope拒绝并
实际停止；二，真实入口先出队再采样，在下个20ms样本中保留原10ms+1ns
接收时间并接受，随后原显式取消/实际Stop；三，原接收时间在1s、决策仍20ms，
仍以Scope拒绝，不能续租。三种原三流均关闭、重开、因果回放并核对实际停稳。
没有声称该注入时间测试复现了原子进程EOF。

既有停止阶段测试原来把队列注入放在测试时钟回调中。第一次完整验证明确
暴露两个阶段断言失败，不是EOF。曾尝试将注入移到pace，但pace只在正常
观察后运行，不能覆盖停止ACK/Observed阶段，定向验证也拒绝此做法。
最终保留cfg(test)的原阶段接口，采用停止/AlreadyStopping、许可数量、
原始失败、原期限和精确ACK等断言全部保留，未放宽断言或改写原事件。
两组定向实际原生矩阵和新增生产入口采样回归通过。失败日志与首次资格
源指纹保留于/tmp/kinetra-ingress-clock-first-failed-*及development-*；它们
不作为最终全量资格。

## 最终资格

最终双平台各1686项/37组，零失败和ignored；Worker143项中76项视觉测试通过，
81个原生场景标记各一次，Agent原生26/ONNX原生16通过。macOS两个测试线程、
Linux一个测试线程。macOS fmt/check/严格Clippy/test全部workspace/all-targets
通过，Linuxcheck及同范围全部测试通过；固定protoc35.1生成与12crate元数据
校验通过。Worker组macOS180.44秒、Linux342.82秒。

两端作业前后538项冻结源码指纹与当前源树一致，相对已完成的诊断版本仅
vision_execution.rs和vision_tests.rs改变。没有新增目录、模块、crate或依赖。
原有停止阶段矩阵、真正未来/错误scope拒绝、来源/grant精确边界、严格最终
回执与ACK、原迟到推理记录及本次生产入口回归均通过；没有将test-only
阶段接口的通过当作生产采样顺序的证明，生产顺序由新增直接入口回归检查。

作业/tmp/kinetra-ingress-clock-qualified-{mac,linux}.py，完整日志
/tmp/kinetra-ingress-clock-qualified-{final,linux}-*.log。独立核验器
/tmp/kinetra-verify-ingress-clock.py返回0，报告
/tmp/kinetra-ingress-clock-qualified-verification.json。原生分组提取自原完整
测试日志，没有重复原生套件充当全量证据。

两端实际FileCheck/local Run/supervisor、默认SDK及显式部署SDK通过。
监督执行均Verified/stationary、完整事件流及最终精确ACK、Clean/reaped；
部署联合SDK均Completed/Verified、world3/calibration1及
model_deployment=verified_original_interval。macOS generation
1d34b8661063957482868226518977a5、物理2440项；Linux generation
b70e180606804372aa5888e4ea5306d3、物理2395项。

最终Linux固定原镜像/ONNX Runtime1.23.2、只读挂载、断网、独立IPC。
专属容器400109d21643214f1751b33c8c644a2654f3d5d427e8aa89f029f5e04da64909
已停止、删除并独立确认不存在；首次阶段断言失败的专属容器
193d5569109fe8a86ef3bd88f35281218cb45305cfce9137815650f73ea6c077
也已回收。完整失败日志与原始录制保留。

最终并发资格未复现原UnexpectedEof。它仅证明当前范围下通过，不证明
所有并发组合或原EOF根因已定位/修复。

完整愿景仍active，整体工程估计约63%。原EOF因果归属、真实相机/硬件及
现场安全资格仍开放。
