# V0.7 从重开来源独立重建视觉准入依据

日期：2026-10-03。原始完整目标 active，整体覆盖仍估计约 62%。上一轮
完成了两份来源前缀保存和回读，本轮进一步验证其语义与发布时可用性；
这不是视觉动作执行或完整三流联合回放的完成证明。

## 改动与实际边界

VisionWorldOwner 在准备成功前，除既有完整原始事件比较，还对重新打开的
WorldSourceArchive 调用已有 CausalReplay::replay_visual_world_source_catalog。
配置来自独立 trust，绝不从日志构建。要求完整三事件来源重建出一项提交、
零删除、恰好一项实体，并与原始发布的完整记录、场景版本、完整发布见证
一致。复查独立最低置信度、控制坐标系以及两份来源的 runtime/generation。

从重开的 CalibrationSourceArchive 独立查询发布当时的接受历史，要求
外部指定 owner、独立配置校准和发布见证校准三者一致。另要求校准事件
实际 recorded_at 不晚于场景 published_at。历史 accepted_at 较早或合法
checksum 不能使一份更晚记录追溯成为发布时已有的证据。最终仍在这些
启动重建工作结束后获取实际当前时间，再检查原始来源/校准期限和静止
反馈；不把重建时间写回原始采集、准备、完成或接受时间。

本次只改变已认可 vision_motion 和集中原生测试文件。无 schema、依赖、
crate 或模块树变更。调用发生在启动持久化/回读阶段，有界离线重建可以
分配其既有固定容量存储；活动控制路径没有文件访问或同步等待。原生
输入/全部概率位值仍由原先实际文件校验负责，这次元数据重建不声称
重新执行原生模型、认证来源或证明物理动作。现有入口仍明确
execution=unavailable；没有设备句柄提供给模型或 Agent。

## 新增测试

两项新增实际原生行为测试，均先运行已有有限文件入口，关闭并重新打开
独立配置、World 来源、校准来源：

- 重建成功保持原始选择；改变外部 runtime、generation、owner、控制坐标系、
  视觉 producer、entity、camera source、校准 version 八种信任配置均拒绝。
- 以实际来源的原始接受事件创建一份 canonical/checksum 合法的新校准来源，
  仅将 recorded_at 推迟到发布后一毫秒。独立解码和历史 accepted_at 查询
  仍合法且相同，但发布可用性检查拒绝。此为确定性证据时间故障注入，
  不冒称实际延迟、相机实验或运动停止实验。

## 最终验证

macOS 全 workspace/all-targets fmt --check、check、Clippy -D warnings、tests，
固定 protoc DTO 和架构元数据检查通过。Linux 在只读源码/cache/native、
无网络/私有 IPC 容器中完成 locked/offline 全 workspace/all-targets check/
tests/build，并实际运行视觉模型检查、有限文件入口、native worker、原
Agent26、ONNX 视觉和普通运动监督进程。原检查模式的成功/失败真实命令、
完整原始文件回读、来源文件、旧目录不覆盖亦重新核对。

两端各 1,625 项测试 / 37 组 / 零 ignored；视觉过滤各 36 项，27 组原生/
持久化/World/输入/所有者/来源重建标记逐项一致且无原生跳过。新增两项
测试不重复计入工作区总数。原 Agent 仍为 26 项，ONNX 视觉仍为 16 项；
普通运动仍 Verified / stationary=true / Clean / reaped=true，不将其算作
本次视觉文件入口已经发生运动。

520 个源码/schema/模型/资产/配置指纹在两平台和最终当前源一致，相对上轮
恰改变 vision_motion.rs 和 vision_tests.rs。所有资格任务均已终态，拥有的
Linux 容器 5f01f49a451ade992f48fbca45aa5734aa12d8c31bffe5508166639d80c2e2a0
已停止、移除，并经独立 inspect 确認不存在。

证据：

- /tmp/kinetra-visual-source-reconstruction-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-source-reconstruction-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-source-reconstruction-qualified-verification.json
- /tmp/kinetra-visual-source-reconstruction-qualified-final-*.log
- /tmp/kinetra-visual-source-reconstruction-qualified-linux-*.log
- /tmp/kinetra-visual-source-reconstruction-qualified-mac-recording-path
- /tmp/kinetra-visual-source-reconstruction-qualified-linux-recording

下一步按已认可方案在现有 transport/platform/protocol 边界加入显式实体
调用，接入本地可信执行和受控停止，再组合物理/来源/校准/资源历史与真实
监督进程归档。当前 worker InvocationRequest 仍只有 Move/Gripper；不得把
视觉坐标伪装成普通 Move。原始完整愿景不据此缩减或标记完成。
