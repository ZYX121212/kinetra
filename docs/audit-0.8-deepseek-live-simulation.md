# 0.8 DeepSeek 真实模型仿真验收

日期：2026-10-07。项目所有者本轮明确授权使用 DeepSeek 凭据；运行既有已认可的 provider-neutral Runifold 边界，选择实际可用的 deepseek-flash。此前阻塞的真实模型调用条件已解除。这是 DeepSeek 验收，不是 OpenAI/GPT API 验收，也不代表整个愿景完成。

## 实际调用与执行

官方 models 端点实际返回 HTTP 200，并列出 deepseek-flash/deepseek-v4-pro。按既有模型配置运行非思考工具调用；全部保存的请求均含 thinking.type=disabled，保留原单工具约束、原任务期限、预算、状态查询与执行权限隔离。官方接口依据见 [Chat Completions](https://api-docs.deepseek.com/api/create-chat-completion/) 和 [Tool Calls](https://api-docs.deepseek.com/guides/tool_calls/)。未生成脚本替代模型决策，未使用本地模型替身。模型输出仅是提案，实际动作仍由原仿真 Worker 按可信执行链完成。

| 场景 | 实际模型调用 | 原执行绑定 | 模型报告输入/输出 token | 原累计保守保留量 | 结果 |
| --- | ---: | ---: | ---: | ---: | --- |
| 正常访问两个目标并返回起点 | 6 | 3 | 15,055 / 570 | 61,602 / 100,000 | Completed、原目标验证、停稳、进程退出 0 |
| 注入一次场景变化并恢复 | 8 | 4（1 次失败、3 次验证成功） | 25,545 / 764 | 97,796 / 100,000 | 恢复 1 次、Completed、原目标验证、停稳、进程退出 0 |

正常运行约 18.616 秒，恢复运行约 20.372 秒。以上由运行进程和原模型/Worker 记录核对，token 保留量是字节加输出额度的本地保守值，不能称为精确 tokenizer。两次均未触及 24 轮、原期限或累计预算，不放宽限制。

恢复任务的第 1 次动作收到 verified=false、simulation_scene_change=true、RecoveryReady、stationary=true、task_completed=false 的实际反馈。模型重新调用 read_state，再次生成调用提案：context_id 从 1 到 3，scene_revision 从 1 到 3，state_version 从 2 到 11。失败目标未冒充已访问目标；之后该目标、另一目标和起点均由实际执行反馈验证。状态和几何是真实仿真观察，记录关联不宣称来源认证或当前授权。

## 独立重开核对

对两次运行分别独立选择原任务、模型 root 和 model close，使用公共 --brain-sim-replay --model-close --planning-observations 入口重开全部原模型请求、响应、反馈与 Worker 命令记录。正常末动作选原 attempt 5/input 12，恢复末动作选原 attempt 7/input 16；公共入口同时核对全历史，不仅最后动作。

两次回放均退出 0，分别核对 3/4 个原动作及原物理子记录，输出 task_phase=Completed、task_goal_verified=true、original_commands=closed、original_bytes=verified。规划观察关联输出原 Worker 字节与被消耗的上下文一致。离线回放仍诚实输出 real_provider=not_evaluated、observation_authority=not_evaluated、new_execution=unavailable；真实模型声明来自本轮联网执行，不能由回放推导。原始文件前后哈希一致。

证据从临时目录复制到本仓库运行数据目录：`tmp/deepseek-live-2026-10-07-1791378376584079000/`。保留两次原模型/Worker 日志、物理记录、独立 roots/close、回放日志与源文件哈希清单。复制后再对保存的文件独立回放通过。见 [运行摘要](../tmp/deepseek-live-2026-10-07-1791378376584079000/acceptance-summary.json) 和 [保存后验证](../tmp/deepseek-live-2026-10-07-1791378376584079000/saved-source-verification.json)，后者 SHA-256 `7a94e3f9bddb1e7cce3aa9317934fc746c8e24bb48124af1338f82ee133812fe`。首次复制后的进程检查脚本因 ps 表头解析报错；随后正确按本轮进程组核对，已确认两个组及凭据运行器均退出。这一辅助错误不改写为首次全部通过。

凭据经无回显输入仅放入运行进程内存和独立供应商环境，不传给 Worker，不写入源码或证据。运行器对原记录执行密钥字节扫描，复制后另做凭据模式扫描，均无命中；输出错误信息也先脱敏。完成后退出运行器，未持久保存凭据。

## 边界与剩余工作

本轮没有 Rust 实现修改。650 个编译输入和资源与此前资格源码一致；复用已通过的 Mac 1,941 项/45 组、格式、check、Clippy 和 Linux 限定范围 317 项/15 组证据，不把它说成本轮重跑。这两次真实网络与仿真验收仅在 Mac 运行，Linux 真实 DeepSeek 网络验收未执行。既有越权、过期、重复、超时、取消和失联测试仍是标注的受控故障验收，不能宣称全部故障都做过真实供应商测试。

真实 DeepSeek 正常任务和一次反馈驱动恢复已取得原始证据。近期回执上下文窗口、压缩来源、三类跨任务 Memory、认证的生产边界、选定真实机器人、实机故障、真实相机/标定及更广泛学习能力仍按愿景推进；未标记整个目标完成。用户本轮允许 DeepSeek，未请求 OpenAI/GPT API 调用，后者无新增验收证据。
