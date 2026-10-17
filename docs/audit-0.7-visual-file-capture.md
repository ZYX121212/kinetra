# V0.7 有限 RGB8 读取、实际准备时刻与独占缓冲

日期：2026-10-03。上一轮完成了原始响应到 World 的交接校验与双平台原生证据，
属于实际进展。完整原始愿景保持 active，工程覆盖仍估计约 62%，不由测试数推导。
本轮实现已认可原生视觉输入模块内的有限读取/准备适配器；资源 owner、外部
视觉运行入口、仿真动作 owner 和完整三流进程闭环继续实施，未被此检查点替代。

## 实际代码与边界

在已有 vision_payload 职责内增加普通实现文件 vision_capture.rs，公开
OnnxVisionCaptureSpec、OnnxVisionCapturedFrame 和 OnnxVisionCaptureError。
它仍属于既有 ONNX 输入关系/有限缓冲模块，依赖 core 和已有 sha2；没有新增
crate、adapter 层、生产依赖、设备 SDK、传输、服务或在线协议种类。

独立 spec 明确 local namespace、runtime/pool generation、两个不同 buffer
slot、帧版本、已配置角色/来源、校准和固定有效期。构造时拒绝非 64×64、零
版本/有效期、别名 slot 和校准来源不匹配，先于读取。读取固定 12,288 字节
RGB8，并只再探测一个超长字节；截断和原始 I/O 保留具名来源，超长单独拒绝。

完整读取后才采样实际 acquisition 时刻，不读取文件的创建/修改日期。计算
固定 RGB8 → normalized float32 little-endian NCHW `[1,3,64,64]`，保留完整输入和
完整准备张量 SHA。完成准备与摘要后再采样 prepared_at。张量沿用原始观测时刻
和版本，另以 prepared_at 表达准备完成；其有效期从 acquisition 起算，不能
因准备、推理、读取或发布而续期。准备期间到达来源或校准过期时刻、时钟回退/
不可比或时间溢出时不返回可用帧。校准独占过期有单独 CalibrationExpired 错误。

RGB 与张量分别由对象独占固定 12,288/49,152 字节 boxed storage。所有读取
只解析本对象完整且相等的引用，并按实际 clock 回调检查 namespace、generation、
pool 和独占 freshness。错误 namespace、替代 descriptor、错误长度和过期不能
复制字节。没有全局状态、环形覆盖、自动扩容或隐式下一帧；销毁对象释放存储。
这是本地对象内的两份缓冲，不声称已建立 shared-memory pool 或数据服务。

preparation() 只返回固定 metadata。bind_request() 保留原始两字段来源/版本/
时间/校准与角色，形成 typed bound input；它不授予模型资源、原生推理、设备
或动作权限。模型 readiness、因果身份、租约、录制、World 接受及动作安全仍走
既有 owner 检查。

构造与读取允许阻塞 I/O，只可在 acquisition/model 线程或离线执行。存储分配
发生在这里的有限初始化阶段，不在控制循环。Clock 由组合 owner 提供，live
使用时必须表示实际同一时钟/epoch；离线模拟 clock 不授予当前 freshness。
此 API 不执行 resize、镜头修正、相机采集或校准；输入须满足显式 rectification
声明。本轮实际来源是冻结合成 RGB 文件，不是已资格化的真实摄像头。

## 公共行为和实际原生组合

四项新增公共 API 行为测试（不需要 native 库）：

1. acquisition/prepared 时间分离，RGB→NCHW 完整摘要/预处理检查，原始 expiry
   不续期，原始 typed request 绑定及 expiry 拒绝。
2. 配置拒绝在 I/O/clock 之前；原始 I/O source、短帧和超长帧分别拒绝。
3. 准备回退/到达 expiry、原始校准 expiry、foreign namespace 和错误目标长度。
   被拒绝读取不会改变目标 bytes。
4. 重复读取到独占 expiry 后拒绝，原始 preparation 和期限完全不变。

新增实际 worker 原生组合测试：先从原 fixture 取得独立显式仿真校准配置，
确认空任务退出/卸载；再在独立 acquisition 线程打开同一冻结 RGB 文件并通过
新适配器实际读取/准备。其 RGB 和张量 SHA 必须分别匹配此前独立冻结的
IMAGE_0_SHA、TENSOR_0_SHA，不能只依赖新实现与自己互相比对。

将新适配器及其独占 bytes 转交真实 VisionTask 的模型线程，控制端只保留
preparation metadata，实际 Ready 之后提交两字段请求。真实 native ONNX
推理/候选与 Confirmed 录制完成后，停止并确认卸载。重开实际 result.pb，
验证原始准备信息与请求未变；重开 output.f32le 并与实际完整输出逐一比较
4,096 个概率位。实际捕获/准备/留存时间顺序被核对，没有制造物理事件。

该组合证明现有任务可以使用新的实际文件缓冲 reader；它仍是可审阅 API 和
真实原生验收组合，尚未把 --vision-check 改成动作或开放新的视觉调用。资源
reservation、独立预算及源/校准/物理三流 durable ACK 还需要后续 owner 组合。

## 最终资格与证据

macOS 最终完成 workspace/all-targets fmt/check/Clippy -D warnings/tests、固定
protoc DTO 检查、架构依赖元数据检查及 worker/Agent example 构建。Linux 在源码/
缓存/native 库只读、无网络的独占容器中完成 locked/offline 全 targets check/
tests/build。两端各 1,604 项独立测试 / 37 组 / 零 ignored；另行执行 22 项 worker
视觉测试，逐条核验 17 组原生/持久化/World/文件输入标记。

Linux 原 ONNX 视觉过滤套件现在共 16 项，其中原来的 12 项原生测试和上述
4 项无 native 前提的公共捕获测试分别保留含义；不是把它们全部计成新的真实
原生推理。另重跑既有 Agent26 原生矩阵和普通运动 bootstrap 的 Verified/
stationary/Clean/reaped。这些旧组合不等同于视觉安全动作子进程已经接通。

--vision-check 在两端真实运行仍报告 execution=unavailable。macOS 独立验证
wrong artifact/missing trust 的 code 2 和无成功 stdout。独立比对 517 个当前
源码/协议/模型/资产/配置指纹，两端一致，当前源未变。唯一最终 Linux 容器
308fe67974cad0c8e647aa2f9ff6e3d763c61c8d344601964473b48f8d892966
已停止/删除，并经最终独立 inspect 确认不存在。证据文件：

- /tmp/kinetra-visual-file-capture-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-file-capture-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-file-capture-qualified-verification.json
- /tmp/kinetra-visual-file-capture-qualified-final-*.log
- /tmp/kinetra-visual-file-capture-qualified-linux-*.log

新增实现约 304 行，在既有输入/有限缓冲职责内，不移动生产模块责任或依赖方向。
此前 World handoff、所有有界 journal/落盘故障/原生延迟与退出证据重新资格化。
整体原始目标及真实相机/现场校准/物理硬件与尚未关闭的可靠性工作继续保留。
