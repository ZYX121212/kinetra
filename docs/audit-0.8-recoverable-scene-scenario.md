# 0.8 公开大脑入口的可恢复场景变化

日期：2026-10-06。沿用已认可的持续 SimMobileBase、World 来源、原任务恢复和记录契约；无新目录、crate、依赖、Cargo 目标或依赖方向。仅增加显式操作员选择的开发仿真场景，不引入真实摄像头、硬件或模型执行权限。

Worker：kinetra-worker --brain-sim-session [--evidence-directory ABS_NEW_DIR] --scene-change-once。Supervisor：kinetra-supervisor --brain-sim ABS_WORKER openai|deepseek MODEL [ORDER_INSTRUCTION] [--record-directory ABS_NEW_DIR] --recoverable-scene-change。默认仍为 nominal；重复或未知选项拒绝。场景不能由模型工具开启、重新设置或扩大预算。

仅在实际运动产生至少 1 厘米位移后，对首个选择的访问目标改变一次仿真真值位置。固定三个来源实体通过既有有界 World recorder 发布新版本、原来源和观察时间；原选定对象仍指向旧版本，既有 dispatch/verification 检查检测变化并使用原许可的 fallback stop。没有伪造执行失败、姿态或停稳反馈，没有重置设备、deadline、原 home、动作或恢复额度。来源发布失败先请求原安全停止，保持原失败，不产生成功声明。

原结果保留 simulation_scene_change 标记和原 phase/recoveries/真实姿态反馈。任务在 RecoveryReady、目标未访问且实际停稳时才可继续：大脑必须重新查询新状态，改用新版本和新的 InvocationId，重新进入可信链。重复原调用返回原失败字节；场景不再重复。初始 bootstrap 标识 nominal/scene_change_once，Supervisor 验证实际场景匹配；所选恢复场景必须出现 verified=false、RecoveryReady、stationary=true、task_completed=false 的原反馈，不能只凭最终目标声明合格。

新增五项行为验收：虚拟时钟下实际 Sim 两种首选顺序的运动/一次变化/原停止/一轮恢复预算；实际记录化 Worker 场景变化后重查并完成原目标及四个原物理子记录只读重放；实际失败后取消而无第二动作；Supervisor 场景选项仅传递到自有 Sim 子进程且初始化失败先停止/回收；拒绝把仅最终目标或未停稳反馈作为恢复场景证据。CLI 与故障测试使用受控刺激，不是真实大脑自主选择或 live API 验收。完整模型历史与全部物理上下文关联也不由此补造。

文件职责审视：既有 brain_session 负责单一有限本地命令生命周期，新增私有场景刺激仍在该 owner 入口；未增加架构边界。World 来源发布提为共享固定大小私有辅助函数，普通查询仍保留原 StateQuery 消耗与阶段检查，控制路径不等待模型、文件或网络。

验收：固定源码 /tmp/kinetra-recovery-scenario-source 共 1,004 个文件；当前工作区 642 个编译和资源输入与该副本一致。macOS Worker/Supervisor 与验收示例构建、fmt、check 和严格 Clippy 全部通过；单次 workspace/all-targets 完整测试 1,920 项/45 组，零失败、零跳过，原 91 项原生运行标记各一次。新增五项行为均在完整运行中通过，默认 nominal 的所有原会话用例也通过。

同一固定源码、锁定 Linux 镜像 sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950、网络关闭：Worker/Supervisor 构建通过；protocol 全目标 207 项/11 组、model 全目标 57 项/1 组、Worker brain_session 24 项/1 组、所选场景 owner 单元 1 项/1 组、Supervisor recording_tests 6 项/1 组，共 295 项/15 组，零失败、零跳过。未验证 Linux 全工作区或 Linux Clippy。所属容器已停止、移除，并由独立查询确认不存在。

macOS 完整日志 /tmp/kinetra-recovery-scenario-test.log 的 SHA-256 为 9f1b8eba36c67089882ca9133619c78881d12d7ccfee3321af59e44c5a444af6。独立报告 /tmp/kinetra-recovery-scenario-independent-verification.json 的 SHA-256 为 40856ff363b1b4bf6ae6e562b619d5bc34f5018fbf4ff36ae8bc87e45f87fdf4；核对全部 Mac 检查、原关键用例、五项新增行为、91 个原生标记、Linux 六项结果、固定源码摘要、当前编译输入和容器清理。

首次 /tmp/kinetra-recovery-scenario-unit.log 因只在 Active 阶段触发而失败，原日志和摘要保留；修正为涵盖 AwaitingObservation/AwaitingVerification 后 unit-2.log 通过。初步实际会话两项、入口六项与严格检查通过，但未替代本次固定源码资格。

最终环境只检查密钥存在与否，OpenAI/DeepSeek key 均未配置，未读取或输出密钥。本场景不能替代真实 GPT 反馈驱动恢复、Memory、实机或完整愿景验收；目标保持 active。
