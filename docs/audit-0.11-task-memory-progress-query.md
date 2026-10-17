# 0.11 第四十五检查点：Task 进度的当前双来源查询核验

实施：2026-10-14；复核：2026-10-15。完整愿景未完成；本轮将第四十四检查点完整来源接入既有普通 Memory 查询服务，自动生产/发布和真实模型读后决策仍待实现。

## 实现

Task source reader 根据独立 private file 的 whole digest 与 magic 分流：原 TaskOrigin declaration reader 保持原语义，新 TaskProgressArchive 经过完整 canonical/World/physical/Task 重建保留原 root bytes 与事实 witness。原 TaskOrigin 解码仍受 4 KiB 契约，完整进度归档 IO/重哈希使用原 64 MiB 来源上限；新固定 8 KiB scratch hasher 不误用 World 组件的较小总文件上限。无 crate/依赖边/第三方依赖/live schema 或控制逻辑变化。

两源 progress record 的来源引用按 first/current 角色联合核验，两份完整源必须分别当前存在、安全、digest 相同且重建通过，再逐字节比较完整原 TaskOrigin（含 runtime/generation、原 home measurement/scalars 和完整声明）。first 的独立 whole digest 冻结原 root，current 自报 root 不能替代它。只通过后才调用 prefix extension witness 并核对当前记录的正文/类别/creation/tags/来源；Task 不提供 World geometry 或执行权。

原 ordinary source thread、八个总 outstanding credits、preparation、query cache、100 ms original wall/task deadline、当前 Memory snapshot 前后比较和来源交付前 recheck 保持。candidate Task isolation 先于查询来源 IO；启动 preparation 没有 Task query，可能私下准备同用户/机器人下其他 Task 的来源，不能声称全部 foreign-source IO 都被禁止。Agent finish 接收 immutable non-IO CapturedMemory，两个来源的 Missing/Corrupt/Unchecked 状态联合排除，不能只核验请求的其中一条引用。所有原 Task/World/physical 时间、query 收费和期限不被更新/退款。

## 行为证据

四项 provider=none 测试由真实持久 Sim 三动作、完整 initial/current Task/World/physical 源和 revision 2 构造私有仓库样本；source files 由 fixture 手工登记，不是自动 producer。调用真实 production recapture/ordinary service。

- 原 100 ms deadline 的 warm query 只返回准确当前 revision，first/current 任一文件实际删除→Missing、损坏→Corrupt、原字节恢复→可用；cache 不能绕过当前文件 recheck。
- candidate scan 后删除 initial 文件，最终 CapturedMemory 明确排除；两个文件缺失的 foreign Task 查询在 source inspection 前被 Task scope 排除，proofs 为空。
- first 与 current 分别能独立完整回放、同 TaskIdentity/声明/home/事件/目标全部相同，但 current runtime header 改为 99：纯领域 witness 可延续，query 的完整 root byte comparison 必须拒绝。此测试证明不能把相同 task identity 或当前源自身 origin 当作独立锚点。
- 既有 source worker 真正启动线程、预准备、提交一个原有 100 ms query credit、交付 immutable current view，再 outstanding=0 并完整回收；没有新设备/动作/模型调用。

## 最终资格与独立复核

第二轮目录 `tmp/task-memory-progress-query-qualification-2026-10-15/` 保存固定源码、全部日志与独立验证结果。固定 1,177 项完整输入，其中 759 项编译输入；相对第四十四检查点修改七个既有源码/测试文件，新增一个既有模块内普通测试文件。Worker/Supervisor build、archive example build、protoc 35.1 生成一致性、fmt、workspace check、严格 Clippy、workspace test 七阶段全部通过：2,239 项测试 / 58 组，零失败、零 ignored。独立架构检查通过 13 crate。当前编译输入与资格快照逐项一致，回放前后三个已资格二进制 SHA 相同。

独立验证器核对四项新查询标记及原投影/更新/字节来源标记。完整实际 Sim source 为 557,817 bytes，包含 15 个原 Task 记录和三个完整 World/physical children；独立 root、whole SHA、嵌套 checksum、原目标/预算/时间与全部记录逐项验证，实际 CLI 成功，错误摘要/根/多余参数均 exit 2。原来源字节保持不变。

全量测试终止后串行回放旧真实 DeepSeek H：模型、物理和 Memory/Context/planning 三条独立根入口全部 exit 0；原八次 model admissions、80,000 reservation、45,990 reported tokens、三次验证动作、完整目标与返回确认及原仓库字节保持。此轮没有新 API 或执行，只建立旧记录兼容性，不能作为真实模型读取新进度的证据。最终 `independent-verification.json` 明确查询来源 backend=true，automatic publication/model progress query/live acceptance=false。

## 后续必须完成

在可信 Worker idle 边界自动生成/私有登记完整 source、meaningful progress 触发版本发布和预准备，明确无法发布/容量/取消的降级结果；query/context 自身收费不能触发新 revision，避免撤回刚交付引用。须在实际 Worker 模型工具路由检索这些记录，验证原 Context 旧引用撤回与每次动作 fresh State，再做真实模型读后决策与原预算目标完成验收。手工样本的查询服务通过不等同这些路径已验收。Task/Knowledge 全覆盖、生命周期/长期容量、学习、OpenAI/GPT、实机/相机及其他愿景要求仍未完成。


## 首轮资格失败留存

首轮固定源码七阶段在 workspace test 阶段出现一个既有 OpenAI 模型/Context/Worker 联合校验 Binding（102 passed/1 failed），同轮并行 H model replay 被独立脚本的 45 s 进程期限终止。原失败目录 `tmp/task-memory-progress-query-qualification-2026-10-14/` 完整保留，不能计为全量通过；两者是否同因尚未证明。没有更改原 Task/query/model 期限、预算、联合校验要求或物理事实。

同源码单独运行该失败用例通过，随后 103 项整个 OpenAI 模块单线程诊断也通过；只读 H 诊断回放通过，无新 API/动作。不能仅据此断言已定位或修复原失败原因。发现原 test Fixture 在 panic 时会删除模型/Worker 目录，本轮仅修正测试清理策略：panic 时保留并输出原目录，正常结束仍删除自己创建的 fixture，便于后续再次失败时定位。修改后的当前源码必须重新冻结并跑完七阶段；最终兼容回放在全量测试终止后串行执行，不与时限测试混跑。
