# V0.7 显式实体调用的协议边界

日期：2026-10-03。原始完整目标保持 active，整体工程覆盖仍估计约 62%。
本轮完成已认可进程集成方案中的实体调用消息及严格边界，尚未接入视觉
worker 调用处理、运动或监督三流归档；不把协议消息存在称为动作闭环。

## 实现

在既有 control.proto 新增 WorldMoveToSkillInvocation，只有 entity_id 和
max_duration_nanos 两项。MessageKind 使用独立编号 33，与坐标 Move 的 6
及 Gripper 的 32 分离。共享固定消息头精确 minor 从 39 更新为 40，拒绝
前后版本混用；此头也用于既有 public Agent frame，因此所有使用该头的
通信双方必须匹配当前版本。Agent 独立 schema 及 Episode/deployment
schema 没有变更；离线事件 DTO 的原有字段保持不变。

既有 protocol 调用转换职责中新增普通实现文件 world_invocation.rs，根部
导出窄接口。WorldMoveToInvocationRequest 包含非零 WorldEntityId 与经过
验证的有限预算，允许 100 毫秒到 5 秒（含端点）。它不包含坐标、图像/
张量、校准、设备句柄、执行命令、选择版本或 permit；也不声称实体存在。
实体必须由未来调用处理在当前可信本地目录解析并经 World Skill 进入执行
路径。任务预算不是原始来源的有效期续签，后续准入仍须限制实际绝对期限。

DTO 编解码检查 16 字节非零 ID 和预算。原始消息入口
 decode_world_invocation_body 另在解码前限制 32 字节，要求 canonical
Protobuf，拒绝重复、未知、重排、非最短编码和附加坐标等字段。仅对已解码
DTO 校验无法恢复丢弃的未知字段，所以文档明确要求进程 ingress 使用
原始 body 校验，再独立验证消息头 kind/session/version/sequence。编码和
原始 body 校验均属于非控制消息路径，可以进行有界 Vec 分配。

现有 worker 的生产 transport 没有视觉运行模式或此调用分支。本轮增加
实际 UnixStream ingress 测试，证明它以 UnexpectedKind 拒绝该独立消息，
不向普通坐标运动 lane 或 critical lane 入队；没有伪装普通 Move，也没有
提前广告视觉执行能力。下一阶段将在已认可的视觉模式中显式组合这个
协议与 owner，不改变普通模式的调用含义。

protoc 35.1 重新生成并提交一致 DTO，更新 control schema 的 SHA-256。
没有新增 crate、依赖或传输，依赖元数据不变。新增文件属于已认可方案中
既有 protocol 转换配套职责，不建立新的领域或架构层。

## 新增行为验证

新增五项测试：

- 最小/最大任务预算完整 DTO 和原始 body 往返，保持实体与预算及固定大小。
- 拒绝缺失、零、15/17 字节实体身份和零、低于最小、高于最大及 u64::MAX 预算。
- 拒绝附加字段、重复 ID/预算、非最短长度、字段重排、超大及每一个截断
  前缀，也拒绝尝试将普通 Move 的坐标消息解释为实体请求。
- 独立 kind 33 实际固定头往返；不能按 Move kind 接收；把头改为前一
  minor 并截掉 body 后仍在头阶段以版本错误拒绝。
- 实际 ordinary-worker ingress 收到合法 World frame 后失败，相关调用
  lane 没有坐标运动或关键动作入队。

它们证明消息和拒绝边界，没有启动视觉运动、发出 device command、证明
运动后停止或生成完整三流归档。原视觉来源重建与校准因果记录测试保留。

## 最终资格

macOS 完成 workspace/all-targets fmt --check、check、Clippy -D warnings、tests，
固定 protoc DTO 和架构元数据检查，以及 worker/Agent example 构建。Linux
在只读源码/cache/native、无网络/私有 IPC 容器中完成 locked/offline 全
workspace/all-targets check/tests/build，实际运行原生视觉检查、有限文件
入口、worker 视觉、原 Agent26、ONNX 视觉以及普通运动监督进程。

两端各 1,630 项独立测试 / 37 组 / 零 ignored；五项新增测试在完整日志中
逐项确认。另行 worker 视觉过滤仍为 36 项，原 27 组原生/持久化/来源标记
两端一致且没有原生跳过；不把它们计作新增协议测试。原 Agent 仍为 26 项，
ONNX 视觉仍为 16 项。普通运动在新头版本下保持 Verified、stationary=true、
Clean、reaped=true；原模型检查及文件模式仍 execution=unavailable。

521 个源码/schema/模型/资产/配置指纹两端与最终当前源相等。相对上一轮
恰改变 control.proto、header、lib、wire、protocol_contract、worker transport，
新增 world_invocation，共七项输入。生成的其余三个 DTO 文件字节不变。
实际成功/失败命令、完整原始文件、来源前缀与旧目录不覆盖再次核对。

所有资格任务均已终态；本轮拥有的 Linux 容器
bdac82f2a7d6742fc9de4a7c77b692a9e873644528289b9d2d90fd2d38d7f239
已停止、移除，并经独立 inspect 确认不存在。证据保留于：

- /tmp/kinetra-world-invocation-protocol-qualified-mac-source-manifest.json
- /tmp/kinetra-world-invocation-protocol-qualified-linux-source-manifest.json
- /tmp/kinetra-world-invocation-protocol-qualified-verification.json
- /tmp/kinetra-world-invocation-protocol-qualified-final-*.log
- /tmp/kinetra-world-invocation-protocol-qualified-linux-*.log
- /tmp/kinetra-world-invocation-protocol-qualified-mac-recording-path
- /tmp/kinetra-world-invocation-protocol-qualified-linux-recording

下一步在认可的现有 platform/worker 边界组合显式视觉模式和实体调用，
用 owner 当前目录形成 World Skill 的 typed intent，通过独立 authority、
intent/command safety、设备与反馈验证执行，再完成资源与三流监督归档。
原始完整愿景持续实施，不以这个协议检查点缩减或标记完成。
