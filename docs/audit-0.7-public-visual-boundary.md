# 公开Agent实际视觉进程边界核对

日期：2026-10-04。原愿景第一闭环明确包含Camera→Perception Model→World→
Agent→Skill→Intent→Safety→Controller→Robot及Episode记录。本核对保留完整
目标，不将内部实体调用、同进程SDK测试或离线验收工具称为公开Agent进程完成。

## 当前权威实现

| 要求 | 当前来源 | 判定 |
|---|---|---|
| Agent保留完整选择、身份及关联 | agent/lib.rs LocalAgentAdapter与service.rs begin_world_owner；protocol/agent.rs World参数编解码 | 已有实现，不能降级为坐标 |
| 同一调用只由一个可信owner认领 | runtime/orchestration/world_motion.rs begin_agent；agent/service.rs exact_selection测试 | 原pending请求经原会话交付，录制后认领；第二owner拒绝 |
| 当前场景与原记录/时间重新检查 | runtime/world_entities.rs validate_selection；World owner begin及命令前检查 | scene revision和完整record必须相同，原观察时间和clock保留；可信当前决策时间由实际owner提供 |
| 断开后不启动owner | agent/service.rs disconnect_after_frame_acceptance测试；runtime begin_agent当前会话检查 | 已有实现；Accepted不能代替实际执行 |
| 公共帧保留请求与结果因果身份 | agent/frame.rs、protocol/header.rs公共消息种类 | SDK有界codec已存在，不拥有socket/设备 |
| 实际视觉进程使用公共接口 | worker/transport.rs消息分支、worker与supervisor Cargo.toml及机器元数据 | 未完成：当前WorldMoveToSkillInvocation是内部实体请求，生产两端均未依赖Agent |
| 实际发现、World读取、原selection调用及公共最终回执 | 尚无公开视觉进程模式 | 缺少实际进程实施与资格，不能用26项同进程native测试替代 |
| 原始记录及可重复模型/物理回放 | 视觉原事件与工具双平台资格 | 已证明有限冻结RGB仿真；不是真实相机或公开Agent进程资格 |

本次核对没有发现已证实需要修正的SDK选择降级缺陷；这不是一般无缺陷证明。
请求携带的读时间不能充当未来在线服务的当前新鲜度证明，尚待实施的实际
owner必须采样自己的决策时间。SDK trusted composition接口的authority/state/
config/current来自可信调用者，不是公共消息字段。

## 下一项必须实现的连接

已有具体[公开视觉Agent方案](proposal-0.7-public-visual-agent-process.md)指定：

1. worker与supervisor分别增加Agent生产依赖并同步允许元数据，Agent仍只依赖
   core/protocol/runtime，platform仍只依赖core/protocol。
2. 实际进程新显式模式完成最多一次公共发现、一次World读取、一次完整选择
   调用；保留原session/invocation/correlation/revision/deadline和原selection。
3. owner以自身时钟、当前World和校准重新核对，调用原begin_agent可信移交；
   沿用唯一设备writer、权限/双层安全及实际Stop和测量验证。
4. 父端独立验证原物理证据后才精确ACK，再发布与原调用绑定的公共最终回执；
   真实超时、断开、过期、篡改、乱序、队列压力和清理失败不能变成公共成功。
5. 原RGB/张量/完整输出、模型生命周期和三流记录仍通过独立联合回放/原生重现；
   完成实际双平台进程资格和规定Rust门槛。

既有公共Agent消息种类/完整选择编解码已经存在；目前没有证据要求先改协议
版本。实施时若仍发现缺失字段，须明确版本和兼容边界后继续，不做静默退化。

## 当前实施门槛

现有获认可的视觉worker方案明确“不新增crate、生产依赖”，并保持独立依赖
方案状态。新方案需要两个额外生产依赖，不能根据旧方案自动认定认可。
AGENTS.md要求“Directory and crate changes require an approved architecture
proposal”，并要求依赖修改同步机器声明、在同次审查检查完整依赖图。
新方案尚未获得针对这两个边的明确认可，当前没有应用生产实现或依赖变更。

核对时539份已资格Rust/冻结输入SHA逐一不变；沿用双平台各1692项/37组，
不冒称本次重新执行全量测试。此前原生EOF仍无已证实根因，本核对没有提供
新的复现或修复证据。真实相机、现场校准、硬件、远程认证和长期多调用依旧
未完成；完整目标active，不能标为实现完毕。


## 所有者认可后的实施检查点

2026-10-04所有者明确回复“认可”，解除上述两个依赖门槛。依赖、机器元数据
和工程合同已按方案更新；父端完整公开请求/Accepted与原准备证据的绑定API
及14项结构有效的替换拒绝已经双平台验证。见
[调用绑定验收](audit-0.7-public-visual-call-binding.md)。本文前面的“待认可/未
应用依赖”描述记录认可前的核对时点，不代表当前授权状态。公开实际进程模式
仍在实施，尚未通过最终新模式资格；完整愿景保持active。
