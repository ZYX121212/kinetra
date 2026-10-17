# 0.8 所选模型动作与独立物理/任务重放组合入口

日期：2026-10-06。公开入口为：

```text
kinetra-supervisor --brain-sim-replay ABS_WORKER ABS_TASK_ROOT ABS_MODEL_ROOT MODEL_CLOCK32 ATTEMPT ABS_RECORD_DIRECTORY INPUT_INDEX
```

全部来源和 worker 均显式提供绝对路径；原 task root 和原模型 root 分别独立留存，不从记录目录自动发现信任。模型 scope 来自独立 task root，模型时钟由调用者独立选定，attempt 小于 24、输入序号小于 64。入口只读取指定轮次所需的 request/response/decision/action-binding/tool-result/tool-result-decision，以及 worker 有界 command-close 声明的完整命令历史。

先以现有 BrainActionBinding 校验所选模型对象和动作参数，再校验其与原 worker 输入、本地完成写入和模型反馈续接的关联。随后调用显式选定 worker 的既有 --brain-sim-replay，针对同一独立 task root 验证原 session-close、物理子 Episode、最终 World 和任务转移的完整因果重放。只有关联、独立重放、原有界状态行和子进程成功退出均成立，才输出组合结果。仍分别报告 selected_model_action/feedback、whole_model_history=not_evaluated、历史任务状态/目标判断、physical_children 和 new_execution=unavailable。

组合不授予执行权限，不创建模型 client、不读取凭据或连接 provider；子进程 stdin 关闭，移除模型 API 环境变量，只选择只读重放模式。普通入口线程读取文件；异步子进程 IO 与等待使用原 10 秒观察期限，失败时杀死并在独立 5 秒内回收所拥有进程，不把超时改写成完成。新增普通实现和测试文件留在现有获认可模块中，无新目录、crate、依赖、依赖方向或 Cargo 测试目标；没有 supervisor-to-runtime 或 worker-to-openai 边。

新增公开端到端行为测试使用受控规范化模型 JSON 夹具及实际运行的仿真 worker，保持真实原动作、回执及关闭历史。一次实际子动作后 EOF 的历史目标仍为 false，同时可验证原动作/反馈关联和一个物理子 Episode；原 worker 文件集合和所有字节在离线验证前后相等。随后破坏物理记录，模型关联本身仍成立，但独立因果重放拒绝且 stdout 不输出组合成功；替换模型反馈记录也拒绝。受控夹具不代表真实模型调用、整段模型历史或自主任务验收。

严格检查首次拒绝过长入口函数，已按只读文件关联和独立子进程生命周期拆成两个函数；原失败日志 /tmp/kinetra-combined-replay-focused-clippy.log 保留。增加完整字节检查后的测试函数也触发长度检查，已将原输入定位抽为测试帮助函数，/tmp/kinetra-combined-replay-focused-clippy-3.log 保留；最终 /tmp/kinetra-combined-replay-focused-clippy-4.log 严格检查通过。公开端到端测试已在两个平台通过。固定源码包含 991 项输入，验收后与当前工作区比较的 634 项编译输入和资源均一致；仅更新验收文档。macOS 的执行程序/示例构建、全工作区格式、编译、严格 Clippy 和单次完整测试均通过。完整测试 1,898 项、45 组，零失败、零忽略；原 91 项 native 检查标记各出现一次。原命令历史、关闭、物理/任务重放及模型/反馈关联回归均保留，新增公开组合端到端案例也在同次原始运行中通过。

Linux 使用同一固定源码、无网络容器及离线 native 资源，实际构建 worker 与 supervisor 后定向通过协议 207 项、模型 41 项、执行端会话 21 项，共 269 项、13 组，零失败、零忽略。Linux 范围为这些定向目标及实际组合入口，不是全工作区验收。所有本轮拥有的测试容器已停止、移除，并独立确认不存在。

原结果及日志哈希保存在 /tmp/kinetra-combined-replay-qualification.json、/tmp/kinetra-combined-replay-linux-qualification.json 和对应原始日志；独立核对报告为 /tmp/kinetra-combined-replay-independent-verification.json。macOS 完整测试日志 SHA-256 为 a5eb5a39c4cc0d6ff0b7b4e46ad12bf91d33800248d2df95cbaf9ee16675a261。独立验证脚本派生时曾将协议预期计数 207 错写为 217，已依据原协议日志和原 207 项库存修正预期；未修改产品、原日志、测试范围或测试结果。

本轮仍未校验完整模型历史的预算、deadline admission、每次工具 offer 的原状态来源或所有跨轮次引用，也没有真实 API、反馈驱动恢复、Memory、相机和硬件证据。组合入口是独立验证组成部分，整个愿景目标保持活动。
