# V0.7 显式仿真 RGB 文件检查入口

日期：2026-10-03。整体原始愿景保持 active，工程覆盖仍估计约 62%，不以测试
数量折算完成度。本轮把已批准的有限文件输入接入实际 worker 可执行入口，
完成非动作型输入/原生输出资格；视觉安全动作、资源 owner 和完整三流监督
进程闭环仍在实施。没有新增依赖、crate、外部服务、硬件或相机权限。

## 可运行行为

worker 新增 --vision-sim-file-check，严格接收五个绝对路径：独立可信模板、
原生库、冻结模型、冻结 RGB 文件、尚不存在的记录目录。当前只接受与冻结
validation_00.rgb 完整字节一致的 64×64 RGB8 输入，单帧、单次推理；其他
合成样本也拒绝。--vision-check 原有仅启动验证语义保持不变。

使用已构建 worker 时，完整入口示例为：

```bash
/tmp/kinetra-read-offer-qualification/debug/kinetra-worker \
  --vision-sim-file-check \
  /Users/nova/Documents/ChatGPT/Kinetra/crates/kinetra-worker/tests/vision_check_trust.pb \
  /Users/nova/Documents/ChatGPT/Kinetra/tmp/qualified-onnx-1.23.2/libonnxruntime.1.23.2.dylib \
  /Users/nova/Documents/ChatGPT/Kinetra/crates/kinetra-onnx/resources/visual_landmark_v1/landmark_rgb_v1.onnx \
  /Users/nova/Documents/ChatGPT/Kinetra/crates/kinetra-onnx/resources/visual_landmark_v1/validation_00.rgb \
  /tmp/kinetra-new-visual-recording
```

最后的目录须由调用者选择且尚不存在。资格工具使用了独立新目录，并实际
运行两端二进制；上述可复制示例本身不是另一次已执行记录。

模板完整领域值保存为 template.pb。本模式显式选择原审阅的仿真几何，以
checked_next 增加标定版本，在本次进程本地单调时钟建立 60 秒窗口，另存
simulation.pb 和 mode。它不是历史现场标定的续期，不授予当前相机资格、
标定接受历史、World 发布或设备权限；mode 明确 execution=unavailable。
此本地时钟、句柄池和因果身份仅属于这一有限检查，不能拼成跨会话历史。

可信模板先于 native 和 RGB 访问验证。要求 named CPU/memory/execution
资源的模板在创建记录目录前拒绝；本入口没有资源 owner，不会伪造租约或
把 reservation metadata 称为实际内存预算。真实资源申请仍是后续工作。

## 所有权、录制和失败

vision_task 内的普通实现文件 vision_file.rs 只组合这一有限输入检查，没有
建立新的领域/传输边界。VisionTask 增加私有准备回调：原生加载与已知答案
验证通过后，在同一模型所有者线程读取并预处理 RGB，再交付固定请求元数据。
失败会显式卸载；原始失败和卸载失败都保留。准备后的帧、双缓冲和 native
Session 留在模型线程，应用不取得这些对象。输入有效期不消耗于之前的原生
启动阶段，也不因准备、读取、原生完成或交付续期。

实际采集之后 5 秒独占来源期限；准备后请求期限 2 秒，应用观察响应最多
3 秒。等待只发生在这个无控制循环的启动/离线检查入口；动作控制路径不
等待文件、模型或记录。启动和 native 卸载观察沿用 30 秒界限，超时明确
不确认清理，需要包含进程退出/回收，不能报告 native_unload=confirmed。

原有有限 journal 在 native 前保存原始请求和输入，完成后保存全部概率
输出与结果，交付前复查真实时刻。应用接收时通过 bind_world_result 复查
原始请求、完整角色/配置、capture/completion 时间、摘要、TTL 和持久化
状态，但没有调用场景目录、校准来源 owner 或任何动作 API。

原生卸载和线程退出之后重新打开 result.pb、output.f32le、摘要命名 RGB/
张量文件和 handoff。结果必须匹配本次原始请求、配置、准备和实际完成/捕获
时刻；输出全部 4,096 概率位与实际保留值一致；原始 bytes 再检查完整 SHA、
长度和 RGB→NCHW 准备关系。只有单个完整 journal、无持久化错误且实际 queued
交接记录成立时，才输出：

```text
visual_file=verified simulation_calibration=explicit input_output=reopened native_unload=confirmed execution=unavailable
```

queued 仍不代表 World 接收或执行 Receipt。所有文件与目录独占创建，已有
目录拒绝，失败可以留下明确不完整文件；不覆盖、不自动删除、不复用旧候选。
这不是物理 Episode、三流联合归档、监督者视觉调用或模型现场安全资格。

## 最终验收

新增四项入口行为测试：实际原生单帧及配置/完整文件回读、错误冻结 RGB
拒绝并确认准备失败卸载、named resource 不伪造且先于记录创建拒绝，以及
缺失/相对/额外参数先于 I/O 拒绝。原生三项有独立完成标记，参数项不计作
原生推理。已有全部 native/persistence/World/capture 矩阵重新资格化。

macOS 完成 workspace/all-targets fmt/check/Clippy -D warnings/tests、固定
protoc DTO 和架构元数据检查、worker 与 Agent example 构建。Linux 在源码、
缓存与固定 native 库只读、无网络/私有 IPC 的容器中完成 locked/offline
workspace/all-targets check/tests/build，以及实际视觉启动、文件检查、原生
worker、既有 Agent26/ONNX 视觉和普通运动监督进程资格。

两端各 1,608 项独立测试 / 37 组 / 零 ignored。另行 worker 视觉过滤 26 项，
分别逐一验证 20 组原生任务/录制/交接/输入/入口标记。Linux ONNX 视觉仍是
原来 12 项 native + 4 项公共捕获行为测试，Agent 仍是既有 26 项场景，不把
它们当作本次新入口的动作资格。

独立验证两端成功入口 stdout；重开两端实际文件，检查 mode、所有阶段文件、
RGB 冻结值、完整 input SHA、12,288 张量元素和完整概率值。macOS 二进制
另验 existing-recording/wrong-rgb/wrong-model/missing-trust/invalid-arguments
均 code 2、没有成功 stdout；旧目录原结果字节保持一致，失败没有 candidate
attempt。原 --vision-check 的 valid/wrong-artifact/missing-trust 仍通过。

518 个当前源码/schema/模型/资产/配置 SHA 两端一致，最终源未变。唯一
Linux 容器 6ea65cd3b4ad552b9992dc79eac983a93919e69cd094855eb6a047ce39e047ab
已停止、删除，并经独立 inspect 确认不存在。证据路径：

- /tmp/kinetra-visual-file-entry-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-file-entry-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-file-entry-qualified-verification.json
- /tmp/kinetra-visual-file-entry-qualified-final-*.log
- /tmp/kinetra-visual-file-entry-qualified-linux-*.log
- /tmp/kinetra-visual-file-entry-qualified-mac-recording-path
- /tmp/kinetra-visual-file-entry-qualified-linux-recording

下一阶段继续实现独立预算与实际资源 owner、独占仿真设备、显式实体调用、
来源/校准/物理三流持久化，以及真实监督进程的失败、停止和联合回放资格。
