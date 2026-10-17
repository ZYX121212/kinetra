# World 独立父端来源准备验收（2026-10-03）

## 结果与范围

已实现 `WorldPreparedEvidence`，把父端校验预期的来源从单条 publication 提取升级为独立完整 World/校准前缀校验。实际视觉 executable 十二例的父端在发送实体调用之前读取两个已落盘来源，并按原始独立启动模板、父端指定代际和已检查握手时钟核对完整准备元数据；不会从消费物理事件反推来源或静态策略。

本轮接通的是实际子进程原生测试父端的独立来源准备，以及公开平台准备 API。production WorkerSession World monitor 尚未接通；真实 stream 父端仍明确 `parent_profile=retained_only`，新来源准备标记明确 `physical_profile=not_evaluated`。原始调用/授权/短初始 lease 的可信时刻传递、生产父端最终原子回执、非成功证据交付和完整视觉 supervisor 继续实施。

## 实现与不变量

普通 companion `crates/kinetra-platform/src/process/world_preparation.rs` 为275行，负责一种已限定的初始部署来源：3项单实体 visual frame 和1项 owner calibration acceptance。没有模拟器、runtime、模型或设备句柄，不改变依赖图，也没有引入通用消息/发现/网络系统。

`new` 接收独立 launch trust 和 handshake control clock，以及分别解码的 World/CalibrationSourceArchive：

- 两个来源必须同 runtime/generation，Episode/execution 彼此独立；所有原始 evidence/recording 时间必须在正确 Monotonic clock，记录不早于证据。
- 顺序必须是 publication → entity → commit，初始scene从0推进一次；实体、publication选择、完整frame边界、commit ID和序号都必须相连。
- publication执行来源、bulk generation、数值projection、独立模型/calibration profile、control frame与confidence限制必须一致。
- owner calibration revision从1开始，配置与独立trust和publication一致，并在publication发生前实际被记录；不能用历史 accepted_at 使迟到的记录追溯可用。

`from_simulation_launch` 在上述校验前把 prepared profile 与原始模板逐项比较。唯一允许的已批准变换是父端指定新generation，以及原始calibration版本+1、在握手control clock上的观测时间和精确60s窗口；模型、camera/geometry、source角色、frame、资源profile、confidence和运动验证限制保持独立模板值。不是直接接受 prepared profile 作为信任配置，也不把元数据一致性称为认证。

`bind` 把可信 typed proposal、device/body frame及有限permit策略接到来源，拒绝不同选择、来源execution复用、publication之前或已失效的调用。既有所有父端原始World成功/会话/socket/原子回执fixture改用这个构造接口。`validate_consuming_episode` 拒绝物理Episode与任一来源Episode别名；实际stream测试在返回ACK前调用它。

准备函数保留原时间、配置和source有效期，不续期、不重新推理。来源文件I/O和校验发生在父端普通路径、发送selector之前；设备owner控制仍不等待AI、文件或父端通信。

## 原生行为证据

新增两项行为测试：

1. 两份真实原生已持久来源正确构造准备结果；五种 checksum/standalone archive结构仍有效的替换（外来generation、合法但与entry不符的commit边界、publication记录时间改写、source execution改写、缺失entity但保留完整commit尾）均被拒绝。原始calibration历史相同但实际记录晚于publication也拒绝。来源Episode及execution复用均拒绝。
2. 真实 local Run 准备和运动之后，父端按其原始模板核对初始来源；新generation及完整source join通过。七类独立模板替换（复用模板generation、confidence限制、运动验证容差、foreign clock、calibration revision、61s窗口、camera geometry）均拒绝。

既有实际视觉 executable 十二例已在调用前新增独立来源准备；成功、取消、看门狗、启动/握手失败、缺失/错误/迟到ACK仍回归通过，实际Stop、完整终态保存、独立SDK回放和子进程回收保留。新增标记不升级其实际物理父端profile范围。

## 最终冻结资格

macOS fmt/check/clippy/test、protoc35.1生成一致性和12 crate架构声明全部通过；Linux locked/offline build/check/test及原生专项通过。两端各 **1667项 /37组 /零失败 /零ignored**；视觉过滤各64项，54个原生标记逐项匹配。测试并发均2，未修改控制、source、task、lease或交付deadline。

**531个源码/schema/模型/资产/模板指纹**两端与当前源码一致。相对上一轮绑定receiver资格仅五个输入变化：platform process及validation导出、world_validation模块入口、新world_preparation和worker vision_tests。既有生产worker发送路径、wire schema/version、模型和crate依赖图未变化。

初次开发编译/lint及有意替换构造被核心commit约束提前拒绝的日志保留于 `/tmp/kinetra-world-preparation-dev-*`；测试改为合法独立commit边界与entry不符后通过。最终源冻结后双端执行完整资格，期间未改实现。新模块单一准备职责，现有集中原生fixture的局部行数例外保留独立原始证据与篡改过程；没有生产lint放宽。

实际本地 Run 与独立SDK回归：

|平台|独立代际|物理事件|World|校准|结果|
|---|---|---:|---:|---:|---|
|mac|75e3ef4c1d609c15851be5545f1ebe58|2174|3|1|Completed / Verified|
|linux|67d060c20e2ff7556a45d2cc6a48103b|2309|3|1|Completed / Verified|

原始RGB、完整12288项张量、4096项概率输出、Check兼容、入口拒绝/不覆盖均独立检查。Linux Agent26、ONNX16与既有普通运动supervisor Verified/stationary/Clean/reaped通过；普通运动监督不代表完整视觉监督。

资格harness全部exit0，开发harness均终态。唯一owned Linux容器 `96e62b9fdf698b831923e023866f04309054803557e5aad295d261db90117acd` 已停止、移除并独立确认不存在。

最终证据：

- `/tmp/kinetra-world-source-preparation-qualified-verification.json`
- `/tmp/kinetra-world-source-preparation-qualified-{mac,linux}-source-manifest.json`
- `/tmp/kinetra-world-source-preparation-qualified-final-*.log`
- `/tmp/kinetra-world-source-preparation-qualified-linux-*.log`
- `/tmp/kinetra-world-source-preparation-qualified-mac.py`
- `/tmp/kinetra-world-source-preparation-qualified-linux-bounded.py`
- `/tmp/kinetra-verify-world-source-preparation.py`

## 剩余工作

独立来源准备现在可供生产父端使用。下一步需要建立调用/授权/初始lease原始时间的独立pre-admission元数据契约，再把 production WorkerSession World监视器和实际stream最后ACK接入绑定receiver；不得从消费运动事件建立这份预期。非成功证据发送、完整视觉supervisor、来源/模型/部署联合离线重跑、持续视觉、公开Agent及真实硬件仍需完成。CLI→Agent与supervisor→runtime独立提案状态不变。

完整原始愿景目标active，整体工程估计仍约63%，不按测试数量换算。
