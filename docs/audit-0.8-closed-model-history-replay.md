# 0.8 已封存模型历史的只读回放

日期：2026-10-06。在既有模型模块内增加 BrainClosedHistory 与 BrainClosedEvidence；无新目录、crate、依赖、Cargo 目标或依赖方向。普通线程重开有限原对象，不连接 provider、不取得设备、不开新时钟、不重建预算、不写原记录。

读取器从独立选择的原 close 取得至多 145 个固定种类/attempt，读取已知文件名，不遍历目录或采用清单里的路径。重新核对原完整字节、顺序、scope、clock、时间、阶段和数量，并要求目录内 root 与独立选择的原 root 一致。

每次原请求，包括失败或 pending 尾部，都核对原 checked 时间、deadline、原固定最大预算、精确规范化请求字节、累计预留、turn/tool 计数，以及从原上下文、原 assistant 和已确认反馈重建的完整消息。失败或未确认结果不会推进对话，也不会重置预算。accepted response 沿用独立预算验证；已有动作绑定亦验证。拒绝的 proposal 以原错误反馈续接；仅接受不含明文的 opaque reasoning，连空明文 reasoning 也拒绝。

生产端请求额外保留原 AllowedTools schema 快照；它不改变发送给模型的请求或预算计算。所有原请求快照须一致，offered schema 必须匹配已知 schema 且属于原清单。旧记录缺少快照时保持 unknown，只允许验证可解析的已提供工具，不补造被拒绝 proposal 的原权限。记录一致不等于来源认证或当前执行许可。

公开命令：kinetra-supervisor --brain-model-replay ABS_TASK_ROOT ABS_MODEL_ROOT ABS_MODEL_CLOSE MODEL_CLOCK32 ABS_RECORD_DIRECTORY。独立 TaskOrigin 只用于选定 task/session；模型 clock 显式选择。输出原对象/请求/已接受决定/已确认反馈、原预算、快照是否已记录及原尾部状态，同时明确 tail_decisions/state_authority/physical_feedback/real_provider=not_evaluated、historical_replay=true、new_execution=unavailable。原 --brain-sim-replay 的单动作物理关联检查保留，不能据此推断整个模型历史与全部物理来源已关联。

六项模型行为测试覆盖实际两回合 journal、拒绝后修正、opaque 与空明文拒绝、独立 root/缺失来源、替换后重算摘要仍拒绝消息或预算或工具清单变化、实际 provider failure 与 dropped invocation，以及旧快照 unknown/缺失原 checked 时间。新增公开 CLI 测试使用真实 Worker TaskOrigin 与明确的受控模型历史，验证只读、PendingProvider 保留与缺失请求拒绝；该 fixture 不是真实 provider 调用证据。

验收：固定源码 /tmp/kinetra-closed-model-history-source 共 1,003 个文件；当前工作区 642 个编译和资源输入与固定副本一致。macOS Worker/Supervisor、验收示例构建及 fmt/check/严格 Clippy 全部通过，单次 workspace/all-targets 完整测试 1,915 项/45 组，零失败、零跳过。原有 91 项原生运行标记各出现一次。新增六项模型行为与公开 CLI 用例均在完整运行中通过。

同一源码、锁定 Linux 镜像 sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950、网络关闭：Worker/Supervisor 构建通过；protocol 全目标 207 项/11 组、model 全目标 57 项/1 组、Worker brain_session 22 项/1 组，共 286 项/13 组，零失败、零跳过。未声称 Linux 全工作区或 Linux Clippy；所属容器已停止、移除并由独立查询确认不存在。

macOS 完整日志 /tmp/kinetra-closed-model-history-test.log 的 SHA-256 为 7dfb155b8666cadd63774a2c4bcfaaeed68e3bdfe3fada359ce4ab3c7af77d06。独立复核报告 /tmp/kinetra-closed-model-history-independent-verification.json 的 SHA-256 为 2a5a601a2a71e6b160e9893937288448e1fd09306dcc7d69322b9a525fbaa872；复核原关键用例、六项新增历史用例、公开 CLI、全部检查结果、原生运行标记、源码和 Linux 容器清理。

初步 focused.log 的私有字段访问、focused-3.log 的 ReasoningPart 字段及 focused-4.log 的数值格式严格检查错误已修正，原失败日志保留；focused-5.log 严格检查和初步 57 项模型测试/公开 CLI 通过，但这些初步结果没有替代上述最终资格。原记录测试文件 1,000 行仍属同一共享 fixture/test 职责，本次历史实现和测试放在各自既有模块内普通文件；无新架构边界。

真实模型、摄像头、Memory、自主学习与所选硬件完整闭环仍未由本改动证明，整个愿景保持未完成。
