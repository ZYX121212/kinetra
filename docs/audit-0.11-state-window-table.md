# 0.11 第三十七检查点：历史来源表与真实 Memory 故障恢复完成

日期：2026-10-13。真实 DeepSeek 在同一有限任务中完成“跨任务经验 → 完整 Context → 新状态 → 实际故障 → 重观察与恢复 → 两目标 → 原 home”。最后 reported input=7,949，原 8k 输入上限及 100k 累计 reservation 均未改变；完整 Memory/Context/State/动作/物理来源联合冷回放通过。此结果仍不是完整三类 Memory、持久纠错、学习收益、实机、相机或完整愿景验收。

## 从原失败到有版本的历史来源表

[第三十六检查点](audit-0.11-memory-source-preparation.md) 的真实首次 Memory 已直接命中，模型在故障后完成两个目标，但最后 home 提案 reported input=8,098，被原 8k 检查拒绝。该任务的原失败、100k reservation、未执行 home 和严格未消费状态拒绝继续保留。

离线原型从这份原 request 的完整窗口 metadata 构造来源表，并独立展开核对全部历史字段：三个历史引用的可读 guide 从 1,318 bytes 降为 888 bytes，完整规范 request 从 25,576 bytes 降为 25,102 bytes。原型明确 runtime_request=false/admitted=false/new_api_calls=0；字节减少不能证明实际 token 上限通过。原请求 SHA 和原型结果保存在 `tmp/state-window-table-experiment-2026-10-13/`。

正式实现只修改既有 `kinetra-openai` 的 `brain_window.rs` 与测试文件，没有新增 crate、模块目录、依赖边、schema、设备句柄或控制路径等待。新 root 声明 `consumed-superseded-state-v3`，继续只表示已消费且被同域更新状态替代的旧 State。最新 State、全部 Memory/Context、动作提案及成功/失败回执保持原生消息原样；完整原 native messages、journal producer extent 和来源摘要继续保存。

v3 可读 guide 用九列历史来源表保存原状态轮次、消费动作轮次、context/state/scene、clock/frame 引用、原观察与失效时间。时钟字典同时保留 clock ID 与 clock kind；坐标系字典保留原 frame，按值共享重复域，不做坐标变换或时间翻译。每行均可精确展开为 v2 的全部历史标量；未删失效时间、未刷新旧状态或恢复权限。完整 request metadata 仍保存每条完整原来源、native-pair SHA、call/invocation 绑定和完整原消息 SHA。

原 v1 完整 guide、v2 对象 guide 和没有 profile 的 legacy 原完整消息继续分别按原规则回放。版本必须由原 root 声明，不能混用、把旧记录重开为 v3，或重算原拒绝/预算。opaque/reasoning 或无法可靠划分完整原生对时，仍保留原完整前缀。

## 行为与固定源码资格

三项新增测试验证：多条历史标量完全展开、同 clock ID 的不同 clock kind 和不同 frame 不混淆、重复域共享、最新原生状态及完整动作/回执保留；原 v2 完整文件重开和 40k 原预约不变、混入 v3 拒绝；在重封装 producer extent 且重新计算一致输入估算后，错列、错索引、错 clock kind/frame、多行、缺失 expiry、修改 expiry 和版本混用仍拒绝。新旧八项状态窗口定向测试及严格 all-targets Clippy 通过，provider=none 的受控测试不冒充真实 API。

最终资格目录 `tmp/state-window-table-qualification-2026-10-13/`。固定完整输入 1,158 个，编译/架构输入 749 个；相对第三十六检查点仅两个既有编译文件变化，没有新增或移除编译输入。Worker/supervisor 构建、Episode example 构建、协议生成一致性、fmt、all-targets check、严格 all-targets Clippy、all-targets test 七阶段全部 exit=0。macOS 使用原限定 ONNX runtime，2,210 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构检查通过。

完整固定输入、当前编译输入集合/SHA、七阶段日志及全部既有/新增标记经独立核对。当前构建重新回放旧 nominal/recovery、第三十二至三十四检查点六条闭合原模型记录、第三十五检查点完整 A/B 联合来源、第三十六检查点原模型及物理记录，以及 v1/v2 原成功与拒绝记录；原来源 SHA 不变，第三十六检查点原 B 的未消费 planning State 仍拒绝。最终文档更新后再次核对编译输入和 SHA。

## 本轮真实 DeepSeek 与独立结果

真实目录 `tmp/deepseek-state-window-table-live-2026-10-13-1791880449274411000/`。沿用上一轮原任务指令和故障设置，在新的私有 warehouse、独立 task/session 中执行；原模型 `deepseek-flash`、8k input/2k output/100k reservation、24 attempts、48 tools 和任务期限均保持。凭据由不回显终端仅送入进程内存，不写入文件/argv，也不交给 Worker；runner 检查完整本轮证据未持久化凭据。

| 原实际记录 | Task A：export-only | Task B：Memory + 恢复 |
|---|---:|---:|
| admissions / accepted decisions | 6 / 6 | 10 / 10 |
| 原 reservation | 60,000 | 100,000 |
| 所有响应 reported input+output | 13,705 | 60,575 |
| 最大 reported input | 2,960 | 7,949 |
| physical children / verified success | 3 / 3 | 4 / 3 |
| recoveries | 0 | 1 |
| 最终目标 / stationary | Completed / true | Completed / true |

Task B 首次 literal Memory 查询即 Available，选中一条原 Task A 的 Experience，来源 task 与实际 A 身份精确一致。随后读取完整 Context，第一目标动作受原实际 scene_change_once 影响，反馈 verified=false；模型获取新 State，以新 context/state/scene 参数恢复，完成两个目标，再获取新 State 返回 home。失败与恢复动作均保留原独立物理来源，不把第一次失败改写为成功。最终任务四个 physical children、一次 recovery、三个 verified success，且满足原两目标/home 和停稳条件。

Task B 最后输入只余 51 token，十次 admissions 的原 reservation 已达 100k。此前失败的 8,098 与本轮 7,949 是两次独立运行的实际供应商报告，不能视为确定的 token 节约量、账单验证或任意长任务的容量保证。本地完整 request 仍有 64KiB 等原容量限制；新的较长指令、更多历史或更多恢复仍可能明确拒绝。

独立复制的原 task/model-root/model-close 与完整原目录联合核验：A 的 34 个原模型对象、六个 admissions/decisions/feedback，以及 B 的 55 个原对象、十个 admissions/decisions/feedback 均闭合；end CallerReturned、tail Ready。两个任务完整模型、物理及 fresh planning 回放均 exit=0。B 还通过原 Memory 查询/Worker 交付、nested Memory/Context、全部新状态消费、全部动作及实际物理结果的完整来源联合回放。Python 独立展开每份实际来源表，与其完整 metadata 的全部历史标量逐项相等。回放 new_api_calls=0/new_execution=unavailable。

## 完整愿景仍待完成

本次证明一个有限真实云端模型与仿真场景中，Memory、Context、可恢复失败和完整原目标能在原预算内共同完成。初始化策略及查询词仍由任务指令明确给出，不证明模型自主判断检索需求、学习收益或通用自主能力。

后续继续真实新观察驱动的持久纠错、完整任务/知识/经验三类 Memory 生命周期和长期容量、自主参考学习与技能创作、OpenAI/GPT 实际 API，以及选定真实机器人、真实相机/标定和实机故障停止验收。完整目标保持 active，未以这一个场景替代愿景。
