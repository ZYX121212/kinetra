# 0.8 原始规划观察与消耗上下文关联

日期：2026-10-07。在既有模型记录边界内增加 BrainClosedHistory::verify_worker_observations，复用完整模型历史与 Worker 命令历史验证，逐一匹配 read_state 的原始完整响应字节和本地写入完成记录，再核对下一动作的上下文、技能、修订、场景版本、状态版本、目标及绑定调用身份。观察只能使用一次，查询与动作之间仅允许原模型额度命令；原 schema 修正保持为反馈数据。

联合回放可显式增加 `--model-close ABS_MODEL_CLOSE --planning-observations`。选定的完整模型档案、Worker 原始命令及物理因果回放全部通过后才输出观察关联标记。旧的选定动作和完整动作反馈回放保持各自的范围，不自动获得观察声明。

受控记录测试覆盖原始空白字节、失败动作反馈保留、独立时钟、遗漏/替换/重复/重排/插入观察、错误查询入口、全部参数差异及消耗上下文重用。实际 Worker 联合入口增加缺少模型观察和缺少独立模型关闭来源时的拒绝检查。当前未提供实际 Worker 观察的成功联合入口验收；受控模型不是真实 API。

本次关联不核实观察元数据的新鲜性、物理来源真实性或几何真值，不授予当前执行权限。原字节中的元数据不会被更新，也不会变成新的观察。公共检查仅支持已记录导航 read_state/invoke_skill 及 schema 修正；不是任意工具的通用回放。私有实现和测试文件属于原记录边界，无新目录、crate、依赖或依赖方向。

验收完成：固定源码 `/tmp/kinetra-observation-association-source` 共 1,014 文件。Mac Worker/Supervisor 与回放示例构建、全工作区格式、编译、Clippy、单次完整测试均退出 0；完整测试 1,935 项、45 组，0 失败、0 忽略，原 91 项原生标记各出现一次。完整测试日志 SHA-256：`108b1ce0c330f1339c296b5c82aea7573551176c733864fa1e2227aaeddda892`。

相同固定源码在隔离 Linux 构建通过，协议 207、模型记录 64、owner 5、Supervisor 记录 9、实际 Worker 会话 26，共 311 项、15 组，0 失败、0 忽略。该范围不是 Linux 全工作区或 Clippy 验收。固定镜像、只读依赖、无网络；自有验证容器 `2cc441d3d672488dd4649f061587928d9e98642ab22ac7bcd7447882112d52a0` 已停止、删除，并独立再次确认不存在。

独立复核 `/tmp/kinetra-observation-association-independent-verification.json` SHA-256：`badd00d5e1cfcced1586a37bfe2cf310ca0c73d3dc9c6c36b288cd30b2969ad2`。核对全部构建和完整/限定范围测试日志、原 91 项标记、新四项观察关联及既有实际 Worker 联合入口、历史/关闭/消息/额度/恢复/几何/通信用例。647 项编译输入及资源与当前工作区一致；最终复核另存 `/tmp/kinetra-observation-association-final-live-comparison.json`。

保留初步测试中调用不存在的关闭记录访问方法，以及文档格式和入口长度静态检查失败日志；修正测试访问路径、文档标记，并复用私有入口参数解析辅助函数。聚焦检查全部通过后再固定源码，未改写 Worker 原始记录或弱化拒绝规则。

整体愿景仍未完成。当前进程未配置 OpenAI/DeepSeek API，真实模型多步调用及反馈驱动恢复尚无本轮证据；Memory、相机和实机也仍待独立验收。

实际 Worker 原观察与公共规划回放的正向验收见 [验收记录](audit-0.8-actual-worker-planning-replay.md)，模型决策仍为明确标注的受控输入。
