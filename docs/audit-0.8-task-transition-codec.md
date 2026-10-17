# 0.8 原任务转换完整编码与实际持久接入

日期：2026-10-06。沿用已认可的 runtime / protocol / worker 边界，不新增 crate、目录或依赖。

## 本轮实际改变

前一检查点的 `TaskTransitionArchive` 保留不透明字节，本轮在 worker 组合层实现
`KTR1` 版本的 World 任务转换编码。它覆盖现有八类 accepted 转换，包括原序号、
原时间与完整时钟域、预算类别/序号、完整 descriptor、计划和子身份、租约身份/时间/
renewed 状态、完整 World 选择及浮点位模式、能力证据和状态、完整激活 proposal、
结算引用/时间/分类、完整 receipt/ledger、任务及父计划 phase、停止身份/原因和目标引用。
解码产生的是不可信操作声明，不提供 sealed 物理结算或 accepted 记录构造器。

格式使用固定大端整数、16 字节身份、二进制 float 位模式和显式枚举/option 标识。
`KTR1` 后依次为 u16 序号、时间、u16 长度的操作段和 u16 长度的结果声明段。
时间为一字节 clock kind、16 字节 clock id、u64 纳秒。结果声明需要独立重放后
重新编码整条记录进行逐字节比较；不能单靠解析结果声明接纳回执或完成状态。
操作段重编码需与原段一致；截断、尾随内容、未知标签和超限会被拒绝。
记录及条数沿用前一协议上限；descriptor 和 ledger 在复制前另作有限元素检查。

能力状态以独立原 capability registry 和原证据/时间重新计算。租约通过现有受检
构造和续约方法恢复原元数据，既不读取新时间，也不恢复执行许可。重放不仅比较
全部重建记录字节，还与独立 sealed 物理结果逐字节比较完整激活 proposal，避免
Rust 数值相等把 `+0.0` 和 `-0.0` 当成同一份原证据。

实际 `--autonomous-sim-check --evidence-directory` 入口在每个步骤已结算、无 active
设备步骤后保存 `task-prefix-0.pb` 至 `task-prefix-2.pb`。每份前缀独占发布、同步、
关闭和重开，结合已重开的原 World/physical 子档案重建历史，并比较原状态和 goal。
正常三个前缀分别保留 5、10、15 条原转换，原物理结果分别为 1、2、3 个。
记录失败直接返回原错误，入口不会接纳下一步；旧文件和失败前缀不覆盖或删除。
控制循环中没有增加文件读写或模型等待。

入口新增的 `task_transition_archive=true` 只表示上述 accepted 转换保存机制。
原物理资格标识保留；另明确输出 `model=none full_task_journal=false task_acceptance=false`。
调用模型的 session 尚未接入这一持久捕获器，机械资格入口不能替代模型自主选择验收。

## 行为证据与发现

六项新测试覆盖实际持续 Sim 的三个原前缀发布重开及原目标重建；逐字节改变所有
结果声明并重新生成档案校验和仍被拒绝；删除完整原 receipt 而保持相同操作被拒绝；
逐前缀截断和尾随内容拒绝；缺失/重复原物理来源拒绝；取消与完成区分；原过期桥接
拒绝和累计恢复预算；原能力拒绝/期限处理及 renewed 租约元数据；有符号零原位模式
保留，以及同时改变计划和激活记录的物理位模式替换拒绝。重放没有驱动设备或更新
原版本/反馈。父任务原 home 的时限没有因读取或重放而更新。

已有实际子进程档案测试增加三个任务前缀的独立打开、原起点/计数/字节一致性、
0600 权限和不覆盖验证；仍完整执行原 World/physical 子档案及来源替换拒绝检查。
新增文件数为七个，输出四行；原三份物理档案和原起点仍保留。

首次篡改探针错误地要求所有操作字节改动都必然拒绝，在 plan 的 renewed 元数据位
处失败。一个与独立源不矛盾的、自洽但来源未经认证的历史不能被 checksum/replay
凭空认证。原失败日志 `/tmp/kinetra-transition-codec-focused.log` 保留，后续测试按
原记录比较契约分别验证结果声明完整比较、与 sealed 物理源的位模式一致性，并明确
不宣称 checksum 是身份认证。后续生产接入仍需认证原记录生产者和绑定完整根历史。

## 完整资格

固定副本 `/tmp/kinetra-task-transition-codec-source` 包含 963 个原文件，检查期间完整
原字节不变。macOS 完成 fmt、workspace all-targets check、clippy -D warnings 和 test；
Linux 完成 locked/offline workspace all-targets check 和 test。两平台各 1,844 项测试、
45 组，0 失败、0 忽略。两边六项新测试、原九项运行时历史重放、四项协议存储测试及
实际子进程档案测试通过；原 91 项 native 标识在各完整日志中各恰好出现一次。
Linux 的 608 个所选 Rust/proto/模型/训练输入与 macOS 同一完整副本一致，13 crate
的架构 metadata 检查通过，没有新增依赖方向。

Linux 全量测试通过后，旧验收脚本另一处仍要求 `176 passed`，实际为 187 个 worker
案例，因此脚本中止。原 check、19 场景退出回归、完整全量 test 日志和源码 manifest
hash 均保留不变；修正计数后新容器只接续构建/入口/SDK/档案导出与基于原完整日志的
native 复核，没有重跑原全量 test/check/退出回归。原失败脚本和全部首轮日志另保留
于 `/tmp/kinetra-task-transition-codec-first-linux-logs` 和对应 first-linux-driver 文件。
原 SDK 的 4096 项完整输出位模式、原事件、Check/Run/公开监督入口、原物理回执及
13 类回执通信故障验证保持通过，档案已导出；两个 Linux 容器均已确认停止、移除。

独立复核 `/tmp/kinetra-task-transition-codec-independent-verification.json` 验证全部
原通过案例、原日志 hash、963 文件原字节、两个平台的 91 个标识、原 Linux 成功日志
与失败历史、源码一致性和两个容器已不存在。原完整日志为
`/tmp/kinetra-task-transition-codec-test.log` 及
`/tmp/kinetra-task-transition-codec-qualified-linux-test.log`。
复核时共享目录的全部原文件与副本一致，没有删除；本段及链接文档为资格之后的
文档更新，Rust/proto/模型输入不变。

## 未完成的原目标

本轮实现的是现有 World accepted 转换的完整记录格式和实际机械入口的持久接入。
完整 task journal 还需要原模型 request/response/context、调用去重、拒绝入口、通信
与水位历史、生产任务身份认证，以及公共 Agent/SDK 的任务重开入口。
真实模型自主查询、选择多步技能和反馈重规划尚未因此获得验收；Memory、实机、
真实相机/标定、长期运行与学习闭环仍按原愿景推进，整个 goal 保持活动状态。


后续检查点：[模型调用与反馈的原记录门槛](audit-0.8-brain-call-recording.md)已接入
可选 Brain 模拟入口。它保留完整允许的规范化模型对象和原反馈，仍需与本文件的
worker accepted 转换及独立物理来源组合成完整任务历史；不更新本轮既有资格结论。
