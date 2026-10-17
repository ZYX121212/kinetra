# 0.8 原会话的只读物理与任务因果重放

日期：2026-10-06。沿用 worker 既有离线检查入口、protocol 有界档案和 runtime 验证契约；在现有模块及 tests/fixtures 中增加普通文件，没有新 crate、目录、依赖或依赖方向，原 Cargo 测试目标集合不变。

公开进程入口为 `kinetra-worker --brain-sim-replay <单独保留的原起点文件> <原会话档案目录>`。两项参数都必须显式提供，不能从待检查目录推导信任。入口在设备初始化之前分派，仅构造共享的有限仿真验证配置，读取原对象并做历史重建，不创建仿真设备或运动 orchestrator，不进入控制循环，不产生当前执行权限或动作。原配置从 startup 提取为纯函数共用，保持同一任务命名域、能力配置、地图、置信度和目标反馈阈值，避免重放使用另一套常量。

先依原起点读取 session-close、command-close 和明确数量的命令记录、最终任务/世界前缀及按序物理子档案；全部仍使用原规范编码、摘要和容量限制。重建原绑定逐字节比较，保留独立命令关闭来源并要求完整历史。最终 World 历史单独验证。每个物理子档案独立重建 World 来源与物理结算，再提供给原任务转换重放器；后者重新生成每项转换的完整字节，验证原阶段、预算、子步骤、实际结果及原目标反馈。不是重新运行技能，也不把任务载荷里的成功声明当成已验证结果。

输出分别报告历史任务阶段、目标是否具备验证证据、重放的物理子数量，明确标识 historical_replay=true、new_execution=unavailable、model_decisions=not_evaluated。取消后的安全停止保留目标未完成；缺失或未知 producer 结束不升级为完整历史。根对象和 producer 来源仍需独立信任，摘要不是认证。这里不验证模型请求/决策/工具的完整因果关联，不等于云端大脑、Memory 或实机验收；愿景 goal 保持活动。

两项新实际子进程行为验证：完整三步原目标的独立物理与任务重放、文件集与全部字节不变、缺失子档案拒绝；修改原最终结果 claim 并重新发布有效任务档案和有效关联记录，明确证明结构检查通过后仍由任务完整字节重建拒绝。另一项验证零 World/零物理步骤的原取消、目标仍未完成、外域起点拒绝、重新发布的未知输入结束拒绝和缺失参数拒绝。现有 18 项实际会话行为保留，现 20 项定向测试通过。首次编译发现内部 read 函数的可见性不足以重导出至进程入口，已明确为 crate 内可见，原失败日志 /tmp/kinetra-session-replay-focused-clippy.log 保留；修正后的定向严格检查通过。

原会话集成测试文件增加这轮行为后将超过 1000 行，已按原契约审视测试边界。与最终档案关联及离线重放相关的四项行为和夹具移入现有 tests/fixtures 的普通文件，以原集成目标的私有模块编译；原入口、目标、依赖和命令/执行测试职责保留，未新建目录。原文件现 777 行，新夹具 347 行，新离线实现 168 行。全部行为仍在原 brain_session 测试目标内。

冻结 985 项原输入完成 macOS 全工作区 all-targets 的格式、编译和严格检查，worker/supervisor 与原回放示例构建通过；原命令的五项成功退出均在中断前观察到。全工作区 all-targets 测试范围分阶段完成，共 1,892 项 / 45 组，零失败、零忽略，原 91 个 native 验收标识各出现一次。原 Cargo 全量命令在 39 组 / 1,759 项完成、brain_session 目标仍不完整时随轮次中断；句柄消失及系统对应进程不存在经实查后，保留全部原日志，只续跑未完成的六个目标。原不完整会话目标的部分已通过测试不计入总数，完整的 20 项目标由补跑覆盖。

首次按单个 worker 包续跑六目标也通过，但核对发现其构建变体不同于原工作区选择。该日志与资格单独保留为定向证据，不并入最终工作区范围。随后在同一冻结源码、原工作区包选择下仅运行 brain_session、deployment_recording、joint_archive、joint_native_owner、learning_session、supervised_sim 六个目标，全部通过；目标名、完整测试目标集合及六个原构建变体逐项与原资格核对一致。最终范围为原完整 39 组加工作区选择的完整六组，不称为原单次全量 Cargo 命令成功。原错误、部分输出、单包结果及工作区结果分别保留。

Linux 在同一固定源码、固定镜像和离线依赖上通过 protocol all-targets 207 项 / 11 组与实际 Brain 会话 20 项 / 1 组，包括两项新离线因果重放与两项原组件关联行为。这是 Linux 定向复验，不称为新增 Linux 全工作区资格。631 项 crate/Cargo/资源输入与当前工作区逐字节一致，冻结原输入全程一致；专用容器已停止、移除并独立确认不存在。

完整独立复核为 `/tmp/kinetra-session-replay-independent-verification.json`，macOS 分阶段资格为 `/tmp/kinetra-session-replay-qualification.json`，Linux 定向资格为 `/tmp/kinetra-session-replay-linux-qualification.json`。原中断日志 `/tmp/kinetra-session-replay-test.log` 和各原检查、复制与驱动输入保留于 `/tmp/kinetra-session-replay-initial-logs`；工作区六目标日志 `/tmp/kinetra-session-replay-workspace-resumed-targets.log`，明确标记分阶段的完整范围日志 `/tmp/kinetra-session-replay-test-complete.log`。原单包六目标日志 `/tmp/kinetra-session-replay-package-focused-six-targets.log` 及对应资格保留，未用于最终范围。完整范围日志 SHA-256 为 `b0322baba862d68c8540371c83d44b55d68f6e6e82f02d7ff6a18f797945aa47`，Linux protocol 为 `31c302bfd544bdf0f2c31acba1f38b9756f421a1246ecf5c41535121adf8a0a4`，Linux 会话为 `808c4f77686c0922188c8dd3c39c1271b1caf01dabcef22bafaa0190890255ad`。原编译可见性失败日志摘要为 `ec80910cb79de735d4d8bc98a17d38fffa874283ac47ea6b14f858d10511bd69`，原中断、补跑、全部原保存文件及两平台成功日志摘要已独立核对。

后续[原模型动作关联](audit-0.8-model-action-association.md)校验规范化原模型对象和动作绑定，完整跨记录预算、状态和 worker 关联继续推进。
