# 0.8 Worker 反馈正文与原记录的字节一致性

日期：2026-10-06。检查真实入口发现：Worker 的原 TaskCommand Response 保存传给 writeln! 的正文，Supervisor 的有界读行返回值却包含末尾 LF；BrainCallJournal 原封保存该结果，而独立动作反馈关联要求与 Worker 原正文完全相同。原受控关联 fixture 已去掉 LF，故没有揭示真实入口的这一差异。此前回放机制和受控测试不能替代真实传输正文验收。

修正仅在既有非控制 Supervisor 读行边界移除一个 LF 分隔符。正文中的前后空格、CR、UTF-8 和 JSON 内容保持逐字节一致，不使用 trim、不放宽原反馈关联、不改写旧记录。原 16,384 字节完整帧上限、完整 LF、UTF-8 校验、调用期限、失败和 EOF 行为保持；没有完整帧时不提供部分反馈。模型/反馈记录与原预算使用当前实际正文，旧 LF 记录不被补造或自动转换为已验证。

共享读行亦用于 learning_sim bootstrap，仍只改变运输分隔符；不新增供应商、搜索、试演或 Memory 权限。组合离线入口用 println! 恢复输出行的传输分隔符，原内容及只读结果范围不变。无新目录、crate、依赖、Cargo 目标或依赖边。

新增三项行为测试：受控子进程的原正文空格/CR/UTF-8/转义 JSON 与最大帧边界；无结束 LF、EOF 或过大帧拒绝并回收子进程；实际 Worker 的 record、state、完整 invoke-once 动作走生产读行和实际 Sim 可信路径，动作真实验证且停稳，父端 EOF 后独立重开原关闭和完整命令历史，逐字节核对三个响应正文。此处动作/查询为固定刺激，不是实际云端大脑选择；不声明阶段 A 或全部模型因果关联完成。

职责审视：brain_sim 是既有非控制桥接入口和共享桥接 fixture；新增读行和实际 Worker 来源测试在同一职责内，原来源重开采用窄私有测试辅助函数。没有增加架构边界。

验收：固定源码 /tmp/kinetra-frame-body-source 共 1,005 个文件；当前工作区 642 个编译/资源输入与固定副本一致。macOS Worker/Supervisor 与验收示例构建、fmt、check 和严格 Clippy 全部通过，单次 workspace/all-targets 完整测试 1,923 项/45 组，零失败、零跳过。原 91 项原生标记各一次；三项新增正文回归、原模型反馈关联、场景恢复及组合离线入口均通过。

同一固定源码、锁定 Linux 镜像 sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950、网络关闭：Worker/Supervisor 构建通过；protocol 全目标 207 项/11 组、model 全目标 57 项/1 组、Worker brain_session 24 项/1 组、所选场景 owner 1 项/1 组、Supervisor recording_tests 9 项/1 组，共 298 项/15 组，零失败、零跳过。未验证 Linux 全工作区或 Linux Clippy；所属容器已停止、移除且由独立查询确认不存在。

macOS 完整日志 /tmp/kinetra-frame-body-test.log 的 SHA-256 为 d3a3423bf514b3e19093389b0f08f24ba44fc34a0225112b98121ef147771a92。独立报告 /tmp/kinetra-frame-body-independent-verification.json 的 SHA-256 为 1f2fedce240b4090e6a2fb658fa32772e5853baafcf979fe340f6facfa298bee；核对全部 Mac 检查、原关键用例、原生标记、三项新增正文案例、Linux 六项结果、源码摘要、当前编译输入及容器清理。

初步 focused.log 严格检查报告空 String 写法、108 行测试和可合并分支；tests.log 的临时闭包借用返回值导致编译失败。修正为窄的原来源辅助函数及显式借用函数后 focused-3.log 和 tests-2.log 通过，原失败日志保留；初步九项 bridge recording_tests 不替代最终固定源码资格。

最终只检查环境密钥存在与否：OpenAI/DeepSeek key 均未配置，未读取或输出密钥。真实 API、完整模型/物理上下文关联、Memory、摄像头和实机仍需独立完成验收，目标保持 active。
