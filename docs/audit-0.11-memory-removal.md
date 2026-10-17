# 0.11 第三十九检查点：显式持久删除、墓碑与真实旧引用撤回

日期：2026-10-14。既有管理边界新增 Memory 删除入口：按原 scope/expected revision 原子发布墓碑，当前仓库清除被删正文，旧查询保持历史原字节，下一 Context 明确撤回旧引用。真实 DeepSeek 在删除发生后仍用新状态完成两个目标/home；冷重开和后续任务经验追加均不复活该条目。完整来源联合回放通过，2,213 项测试通过。完整愿景仍未完成。

## 已认可边界内的入口

沿用[第三十八检查点](audit-0.11-live-memory-correction.md)的显式普通管理路径，只修改六个既有 Worker 实现/测试文件，没有新 crate、目录架构、依赖边或协议 schema。模型工具仍只读，不获得删除、文件、认证、设备或执行许可。

```text
kinetra-worker --memory-remove REPOSITORY ROBOT_ID MEMORY_ID EXPECTED_REVISION ORIGIN_FILE
```

两个 ID 必须为规范 32 位小写 hex，revision 为规范非零十进制。独立原 TaskOrigin 提供操作者选择的用户作用域断言，与显式 RobotId 组合；不是重开该历史任务的权限或远端认证。原文件须通过既有有限读取、完整解码、绝对/规范父路径、0700 目录及 0600 单链接文件检查，提交前再次核对原完整字节。

管理进程取得现有 MemoryArchiveStore 唯一写者，冷加载当前完整仓库，在准确 expected revision 删除记录，保留 revision+1 墓碑并推进仓库 generation。删除时间使用实际本地 realtime 时间，独立于原观察时钟；不翻译、刷新或续期历史任务。原子发布后再次冷加载核对，才输出实际发布时间、原因果 ID、原/新 revision/generation/归档摘要和 removed_at 的提交回执。execution_authority=false/new_execution=false。

删除不要求物理来源仍可读取，因此缺失来源不阻止操作者清除对应 Memory。它不删除或改写原物理 Episode、已交付查询、模型日志或独立旧归档；删除范围是当前 Memory 仓库的条目正文及标签，registered binding 本来只保存固定关联正文，不留原 Memory 正文副本。墓碑消耗原有限身份容量，不能将容量回收或通用 GC 视为已实现。

## 生产行为测试

三项新增测试通过实际 Sim Worker、普通管理进程及冷文件验证：

- 原已交付查询随后在 Context 变为 WithdrawnOrChanged，新查询为明确健康空结果；墓碑冷重开、正文缺席、原查询和物理来源字节保持，重复删除和旧身份重插入拒绝。
- 旧 revision、非规范十进制/hex、错误机器人、相对路径、损坏原根及活动唯一写者拒绝，原仓库字节不变。
- 原来源缺失时仍可删除，后续另一个实际任务追加新经验后墓碑保持、被删身份缺席；纠错入口不能复活它。

初次并行测试暴露既有 fixture 仅用粗粒度时间作目录名的碰撞，已加入测试线程身份。没有放宽原“证据目录必须新建”检查或删除断言。三项定向测试重新通过后，冻结全部源码再执行全仓资格。

## 本轮真实删除与模型任务

使用第三十七检查点原 warehouse 的独立字节副本，不修改原目录。新实际模型读取任务目录为 `task-e`，其原 root/task/session/clock 与原 B 均不同。runner 的末行显示文案沿用旧 “Task-c” 标签；所有核验以实际原 root、身份和文件路径为准。

真实源 `tmp/deepseek-memory-removal-live-2026-10-14-1791941790458446000/`。Task E 首次 literal 查询原 B 的失败 execution，Available 并实际交付唯一 revision 1。外部有限脚本确认反馈提交后短暂暂停非控制 supervisor，确认原 Worker 未暂停；通过显式管理入口删除，再恢复同一模型进程。原任务/查询 deadline、clock、预算及 owner 均继续，未重启或退款。

实际管理提交约 21.1ms，仓库 generation 8→9，七个记录变为六个记录和一个 revision 2 墓碑。删除后完整当前仓库所有文件中不存在原条目的完整正文；原失败及全部 registered binding/origin/World 源仍逐字节保持。旧实际 query archive 和工具反馈 SHA 不变。

随后完整 Context 保留原 query cause/digest/charge=[1,1]，并把原 MemoryId/revision 1 标为 Excluded/WithdrawnOrChanged。模型取得每步新 State 后完成目标4、目标5和原 home。

| Task E 原实际记录 | 结果 |
|---|---:|
| admissions / accepted decisions / confirmed feedback | 8 / 8 / 8 |
| 原 reservation | 80,000 / 100,000 |
| 所有 reported input+output | 40,618 |
| 最大 reported input | 6,835 / 8,000 |
| physical children / verified success | 3 / 3 |
| 最终目标 / stationary | Completed / true |

Task E 结束后的三个经验追加使仓库 generation 9→12，墓碑保持原 revision 和 removed_at，原被删身份仍缺席。新的实际只读 Worker 冷打开当前仓库，查询该删除身份：首次原查询 Expired，第二次新的收费原文查询返回健康空 snapshot、generation 12；未退款或续期。该探针 provider=none/new_api_calls=0，零动作 Stop/停稳，仓库前后字节一致，不冒充第二个模型任务。

独立复制 Task E 的 task-root/model-root/model-close，完整闭合模型历史、物理及 Memory/Context/fresh State/动作联合回放全部 exit=0，原目标满足。新只读 Worker 的原 command/physical 回放为 Stopped、goal=false、physical_children=0。初始、删除后及最终三份完整归档、墓碑、原因果提交回执、旧查询、旧源、新查询和模型动作逐项核对；全部原来源 SHA 不变。所有回放 new_api_calls=0/new_execution=unavailable。

初始化查询词和管理删除时机由操作者指定，删除不是模型 mutation、学习或内部推理证据。凭据仅经不回显终端进入进程内存，未持久化、未进 Worker/管理进程。

## 固定源码资格与未完成要求

资格目录 `tmp/memory-removal-qualification-2026-10-14/`：固定完整输入 1,160 个，编译/架构输入 749 个，相对第三十七/三十八检查点六个既有文件变化，没有新增或移除编译输入。Worker/supervisor 构建、Episode example 构建、协议生成一致性、fmt、all-targets check、严格 all-targets Clippy、all-targets test 七阶段全部 exit=0。macOS 使用原限定 ONNX runtime；2,213 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构检查通过。

完整固定输入、当前编译集合/SHA、七阶段日志及全部既有/新增标记经独立核对。当前构建重新回放旧 nominal/recovery、六条较早闭合模型历史、v1/v2 原拒绝尾、第三十五/三十七完整 A/B 及第三十八原实际纠错案例，保持原成功/失败与预算；旧未消费 State 的严格回放仍拒绝。文档完成后再次核对源码、二进制和全部原证据。

此删除入口仍沿用原发布的 durability-unknown 边界，没有新增独立 mutation journal 或跨文件崩溃恢复协议。完整 Task/Knowledge 生产来源、三类生命周期、保留/墓碑压缩、长期容量、学习/创作、OpenAI/GPT 实际 API、实机/相机继续实施，目标保持 active。生产读取当前仍主要核验 Episode 经验，不能用本次删除案例代替完整三类 Memory。
