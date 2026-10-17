# V0.7 World 监督证据验证基础验收

日期：2026-10-03。范围承接已认可的视觉 worker 集成提案。
状态：独立平台验证器及原子有界保留接口完成，本地实际 Run 成功路径已采用；
World 的跨进程调用、会话监督和完整来源转交尚未接通。

## 问题与实现

既有坐标运动验证器要求 MotionIntent、Simulation clock 和至多 64 条事件。
视觉执行包含原始 Monotonic 时间、World/校准检查及数千条事件，不能通过
删去视觉事件、改写时钟或伪造坐标提议来满足旧验证器。

platform/process 新增独立 WorldEvidenceExpectation、具名拒绝原因、
validate_verified_world_evidence 和 WorldEvidenceAccumulator。只依赖已有
core/protocol；不访问 runtime、模型、设备、文件或网络，不授予执行权限。
普通坐标验证器仅将字段关联逻辑提为私有共用辅助函数，原有行为保留。

期望值来自调用准入前的 typed World proposal、独立 World 发布、独立校准
接受及实际记录时间、已审阅配置、设备/body frame 和 worker 原始时钟。
校准 owner/版本不一致或接受记录晚于场景发布均拒绝，不能追溯接受。

完整成功轮廓要求 11 条准入事件、每周期 9 条 World/视觉/命令/ACK/观测事件
和 3 条最终验证事件。逐条核对原始选择与任务预算、权限、Intent Safety、
permit scope/期限/次数、状态来源/版本、World 与校准决策、原始目标、命令
身份、设备反馈及实际 Stop；最后 receipt 必须对应原始最终周期，达到独立
验证误差/速度阈值。每次 World/视觉判断按原始来源和当次时间重新计算。

限额为 4,096 条事件、400 个控制周期，permit use limit 至多 402。
未知布局、来源更换、额外 heartbeat、clamp、取消或其他非成功轮廓不会被
此成功验证器接受；既有 runtime 三流回放和非成功归档路径仍各自处理。

## 原子保留与执行接入

WorldEvidenceAccumulator 在接收前预分配 4,096 条容量，每批至多 13 条。
同批全部事件解码、检查身份/顺序/原始时钟/时间后才提交，随后才返回可 ACK
的连续序号。末项错误不能留下部分批次；错误锁存，重试不能恢复为成功。
批次 receipt 标志只检查互斥和类型，保留本身不接受物理结果；最终 typed
receipt 必须另经完整验证。消息头、原始帧限额、会话、代际与来源认证仍由
调用组合边界负责，不能将本接口视为完整传输验证器。

本地 owner 保留准入前原始请求及其时钟。实际停止后，在控制之外将真实
完成 receipt 转为协议领域类型；归档成功前必须通过平台 World 验证，随后
仍保存、关闭、重开全部三流并完成 runtime 因果回放。没有以新验证替换旧
回放，也没有给 Agent 或模型任何设备句柄。批次保留/评估不进入实时控制。

新增 world_validation.rs（534 行）专责有限成功轮廓和关联评估，
world_retention.rs（147 行）专责原子批次保留。已审视前者超过 500 行的职责，
它仍为一个一致性评估边界；没有机械拆分或引入新层。既有大测试夹具保持
测试例外。两文件属于获认可 process 责任内的普通实现文件。

## 行为证据

新增两项真实 native 视觉测试，经过原始采集、推理、卸载、独占 Sim 执行、
实际 Stop 和归档重开后评估原始事件。控制决策时间在原始来源纪元内按
10ms 注入推进，明确不将其声称为真实经过时长。生产 Run 另用实际单调时钟。

正例逐批 wire 编解码，保留所有 World 事件，ACK 精确对应已完整提交的末项；
原始完整 receipt 通过，旧坐标验证器明确拒绝，评估不增加 native reader 读取。
反例覆盖每个不完整前缀、11 类独立期望替换、7 类单字段事件替换、批末
损坏/重复 ID/错序/外来时钟/超批量/错误 receipt 标志、外来执行或时钟、
锁存后重试及已保留前缀不变。合成元数据补齐至 4,096 条后拒绝第 4,097 条，
且不会将合成尾部判为物理成功；这些元数据不声称额外物理动作。

macOS 必需 fmt/check/clippy/tests 全 workspace/all-targets 均通过；固定
protoc 35.1 生成一致性与十二个 crate 的架构元数据检查通过。Linux 固定
镜像、只读源/cache/native、无网络、私有 IPC，locked/offline 的全 workspace
check/tests/build 与实际入口检查均通过。

两端各 **1,640 项 / 37 组 / 零 ignored**；视觉过滤各 46 项，35 组原生
标记逐项一致，无跳过。Linux 原有 Agent26、ONNX16 和普通运动监督
Verified/stationary/Clean/reaped 均保持；普通监督不冒称视觉监督验收。

实际 Run 均通过新增平台验证和独立 Agent example 三流回放：

| 平台 | 独立运行代际 | 物理事件 | World | 校准 | 回放 |
|---|---|---:|---:|---:|---|
| macOS | 5d191eb4b19c1c241b1157416d9859e7 | 2039 | 3 | 1 | Completed / Verified |
| Linux | 1f00ae4d4ba68b2862ff16bc9d2fadd7 | 2354 | 3 | 1 | Completed / Verified |

两端 RGB、原始张量及完整 4,096 项概率文件逐项检查，代际各不相同且不复用
模板。Check 兼容和 Run/Check 已有目录、错误 RGB、错误模型、缺失配置、
错误参数拒绝均通过，无成功输出或覆盖。独立 example 的验收范围仍仅为
World/校准/物理三流，没有声称它完成模型部署/资源历史或 native rerun。

524 个源/schema/模型/资产/模板指纹两平台和最终当前源完全相同。相对上一
本地执行基线仅改动 platform/process.rs、validation.rs、两项新普通辅助文件，
以及 worker/vision_motion.rs、vision_execution.rs、vision_tests.rs，共七项。
没有新 crate、依赖、schema、供应商、相机或网络。先期验收被测试格式规范
错误终止，修复后重新完整验收；先期日志留作历史，不计入最终证据。

最终资格任务均终态，容器
1012c7a2cff97b8e158fa0428947d07c2ffbe3c03acfd488be1d7e7be74bd577
已停止/移除，由独立验证再次确认不存在。最终证据：

- /tmp/kinetra-world-parent-evidence-qualified-mac-source-manifest.json
- /tmp/kinetra-world-parent-evidence-qualified-linux-source-manifest.json
- /tmp/kinetra-world-parent-evidence-qualified-verification.json
- /tmp/kinetra-world-parent-evidence-qualified-final-*.log
- /tmp/kinetra-world-parent-evidence-qualified-linux-*.log
- /tmp/kinetra-world-parent-evidence-qualified-mac-run-recording-path
- /tmp/kinetra-world-parent-evidence-qualified-linux-run-recording

## 仍需实施

WorkerSession/transport/supervisor 的实际 World 请求分支、视觉能力广告、独立
来源期望转交、取消/watchdog/退出监督及三流归档转交继续实施。公开 Agent
接入、持续视觉/多实体、模型/资源历史和硬件等完整愿景仍未完成；独立依赖
提案状态不变。原始目标 active，整体工程估计仍约 63%，不能用测试通过率
当作整体愿景完成度。
