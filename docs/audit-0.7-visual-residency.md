# V0.7 视觉线程的独立驻留预留

日期：2026-10-03。上一轮修复了授权过期提前回收占用的缺口，本轮将其接入
实际视觉模型线程。完整原始目标仍 active，整体工程覆盖估计约 62%。这一步
没有完成独占仿真动作、显式 World 外部调用或来源/校准/物理三流监督闭环。

## 实际实现

在已认可 vision_bootstrap 资源职责内新增普通实现文件 vision_resources.rs。
没有新增 crate、依赖、外部服务、设备句柄或架构层，原依赖图与元数据不变。

ResidencyOwner 使用独立固定应用预算：1 个计算线程，32 MiB 模型声明上限，
另 1 MiB 后端 reader/scratch 额度。容量常量不由模型需求生成。read_profile
在 native、模型文件、RGB 文件和记录目录访问前检查超额声明；原单线程
合同保留。超额返回具名 ResidencyBudget 错误，包含原始声明。

模型线程启动时用 ResourceRegistry<2> 登记独立 CPU/Memory descriptor，
原子获得本地生命周期执行的两角色租约，并实际调用 retain_model_resources。
为完整应用额度登记 33 MiB 内存预留，即使模型只声明更少也不改变容量。
原始 ModelDescriptor、配置、提交的 inference leases、ExecutionId 和请求
期限都保持独立；不把这个驻留租约伪装为外部提交租约或 named resource
授权。原 file-check 对 named inference resource 模板的拒绝仍有效。

驻留授权窗口为实际申请时刻起 60 秒，不续期。输入捕获前、真实 native
完成且完整输出留存后、交付前都复查；过期使候选不可用，原始字节与完整
概率仍可保留。过期不会回收 CPU/Memory 占用。新增 Residency 失败归入
既有 Resource 拒绝类别，不增加 live protocol 种类，不扩张失败重试或队列。

成功退出先执行 native unload，再 drop backend，包括其独占 reader/
输入缓冲和暂存，最后显式 release_model_resources。启动已知答案验证失败
也使用相同退役函数；原始失败与 cleanup 失败仍分别保留。卸载失败不会
执行显式 reservation release，也不报告 clean，仍须按既有规则回收包含
进程。控制线程没有取得 Session、reader、注册表或缓冲句柄。

这是单个视觉任务的 reservation metadata 和声明准入，生产入口创建一个
视觉任务；它不是全进程多个模型的共享调度器，也不强制限制 native RSS、
系统线程总数、CPU affinity 或 cgroup 内存。模型声明不足不能被称为实际
峰值内存证明。journal 的有限原始/输出副本在退出后转给应用，具有自己的
有限所有权，不能把 backend reservation 释放当作这些副本已销毁的证明。
目前驻留授予/释放状态还没有完整持久化历史，后续三流/资源证据组合须补齐。

## 新增验证

四项行为测试：

- 固定预算边界接受、超额拒绝；小需求不能自定义 descriptor 容量，检查
  注册表实际 CPU/Memory 授予单位而非只比较声明。
- 驻留授权过期后 authorize 拒绝；两个实际 slot 经 expire 仍保留原租约，
  明确退役后可以释放，不因时间到达认定 native 已返回。
- 实际 native 加载/已知图像验证运行在模型线程，检查实际预留授权；reader
  的 Drop 探针证明 finish 成功前缓冲所有者已销毁，退役函数随后释放预留。
- 序列化超额完整模型配置后，read_profile 以具名预算错误拒绝；此共享启动
  解析步骤先于 native 或记录位置访问。

原全部视觉任务、取消/延迟/掉线、持久化/容量/时效、World 交接、文件入口、
旧模型部署与资源保留矩阵重新资格化。Metadata 测试不冒称 RSS 限额或新增
真实 native 挂起实验；只有原生退役探针新增一组实际 native 标记。

## 最终资格

macOS 完成 workspace/all-targets fmt --check、check、Clippy -D warnings、
tests、固定 protoc DTO/架构元数据检查及 worker/Agent example 构建。Linux
在只读源码/cache/native、无网络/私有 IPC 容器中完成 locked/offline 全
workspace/all-targets check/tests/build，以及实际 --vision-check、仿真文件
检查、native worker、原 Agent26、ONNX 视觉及普通运动监督进程。

两端各 1,616 项独立测试 / 37 组 / 零 ignored。另行 worker 视觉过滤 30 项，
21 组原生/持久化/交接/输入/入口/驻留标记逐项一致。Agent 仍是既有 26 项，
ONNX 视觉仍是原 12 项 native + 4 项捕获行为；不把它们计作新增驻留测试。
普通运动仍为 Verified / stationary=true / Clean / reaped=true。

Linux 首次工具把 Agent 旧套件的预期数量误从 26 改为 30：实际测试通过，
工具断言失败。终态已确认且该容器回收；保留 attempt-1 日志后修正计数，
在最终同一源码上完成全资格。初次 ec0eeb5b5344cef8756c4b40fdda65cf9aec79cb18e2f21b5293e19305f05d9f
与最终 14ab312aca7237c7582dd284ea677e544bb7970979f9660585ed398b1180bad2
两个容器均经最终独立 inspect 确认不存在，没有把观察超时当作终态。

519 个源码/schema/模型/资产/配置指纹两端相等且与最终当前源一致。相对
上一轮恰为 bootstrap/recording/resources/tests 四个编译源改变。完整文件
回读、成功/失败真实命令、旧目录原结果不覆盖再次验证；文件入口仍明确
execution=unavailable，没有视觉物理 Receipt 或完整三流归档。

证据保留于：

- /tmp/kinetra-visual-residency-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-residency-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-residency-qualified-verification.json
- /tmp/kinetra-visual-residency-qualified-final-*.log
- /tmp/kinetra-visual-residency-qualified-linux-*.log
- /tmp/kinetra-visual-residency-qualified-linux-attempt-1-*.log

下一步继续连接已认可的独占仿真 owner、显式实体调用和完整因果/资源/
三流归档，不把此任务级预算当作完整模型调度或原始愿景已实现的证明。
