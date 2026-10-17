# V0.7 视觉 owner 会话控制与停止验收

日期：2026-10-03。状态：可信会话范围与有界信号应用已在原生视觉/私有仿真 owner 中验证；真实 endpoint 和完整视觉子进程监督继续实施。

## 实现与安全边界

在已认可的 vision_motion/execution 职责内增加普通实现文件 vision_session.rs。WorldSessionScope 将独立启动 AuthorityEvaluation 与 SessionLease 绑定，拒绝零身份、错误能力/设备、交叉时钟和超出授权的初始 lease。入场另核对原始 proposal 的 principal/session、实际决定时间、租约有效性，以及任务期限后的 100ms Stop 区间。Authority 和 permit 有效期取独立授权与原始 World 源有效期的交集；请求和模型不能自行授予权限。

run_controlled 每次有限状态转换最多消费一个已经路由的信号：Continue、保留原始接收时间的 Heartbeat、匹配 invocation 的 Cancel、匹配 session 的 SessionEnded。心跳不得来自未来或延长独立启动授权；底层领域接口继续拒绝过期、旧或非延长心跳。它只更新会话 lease，不更新实体来源、任务期限、权限或 permit。原始接收时间与实际应用时间分别记录。

同一 owner 检查 watchdog，取消/会话结束/精确租约到期走可信 Stop、实际观测和验证。首次触发停止后锁定结算，避免重复 watchdog 打断停止验证。无效活动信号保留原始错误，并走独立 Shutdown Stop 恢复；结算失败仍保留主错误和清理错误。动作 ID 与正常控制、验证、错误恢复区间分离。

控制内不调用模型、网络或文件；存储仍在入场前预分配，最多400周期/806转换，journal与归档限定4096事件。非阻塞信号回调是可信组合约束，任意回调不会自动获得实时保证。普通操作系统 pacing 不构成硬实时证明。

本地生产 Run 复用此执行器，但其信号仍为 Continue；保留首次实际时钟采样供入场使用，避免重写历史 lease/permit 时间。新增信号类型的生产 dead_code 例外有明确原因，待实际 endpoint 接线后删除。此 scope 是可信配置，不能当作外部认证。

## 原生行为证据

新增三项原生测试共15类场景，每个 fixture 真正执行冻结 RGB 捕获、原生推理、模型退休和持久 World/校准交接；动作由唯一私有 SimDevice owner 执行，控制决定时间注入，不能声称真实墙钟故障检测。

- 四类停止：调用者取消、会话结束、精确150ms lease 到期、原始100ms心跳延至300ms后250ms取消。均保留已发生的运动、实际 stationary 观测、正确非成功终态及保存重开后的三流因果回放；只产生一次对应停止/心跳决策。
- 六类入场拒绝：外来 principal/session、已过期 lease、不足任务预算的 grant、错误时钟、未来 grant。均不激活权限或动作。
- 五类运动中信号拒绝：外来 heartbeat session、未来接收时间、超出 grant 的续期、外来取消 invocation、外来会话结束。均保留移动前缀和原始错误，不记录已接受心跳，通过实际 Shutdown Stop 后重开三流回放。

这不是实际 socket→owner 信号链路或父进程丢失检测证明。现有 socket 实体入口与普通运动监督回归证明仍分别保留。

## 冻结源双平台资格

macOS 与 Linux 均使用 RUST_TEST_THREADS=2，未改变生产期限、源TTL、输入或测试数量。macOS 完整 fmt/check/clippy/test、protoc35.1 生成一致性与12 crate依赖元数据通过；Linux locked/offline 完整 check/test、实际原生库与进程回归通过。两端各 **1651项 /37组 /零ignored**，视觉过滤各50项，39个原生行为标记逐项一致，无原生跳过。Linux另通过Agent26、ONNX16及普通监督 Verified/stationary/Clean/reaped；后者不证明视觉监督。

526个源/schema/模型/资产/模板指纹在两端和当前源一致。相对 World watchdog 基线只变更 vision_execution.rs、vision_motion.rs、vision_session.rs、vision_tests.rs；无新crate、依赖、schema或目录架构边界。execution538行经审视仍是同一有限owner执行/结算/归档职责；session134行只承接可信范围与信号；tests3309行是集中原生fixture例外，新增长测试仅有针对完整事务证据的局部lint说明。

本地生产 Run 与独立 Agent example 三流回放重新通过：

| 平台 | 独立代际 | 物理事件 | World | 校准 | 回放 |
|---|---|---:|---:|---:|---|
| macOS | fabbcb1b30ffd73508450b63ef5aa9f4 |2165|3|1|Completed / Verified|
| Linux | 2c9e04a11ba755de9f6c3dcdca390e6c |2345|3|1|Completed / Verified|

两端检查原始RGB、完整预处理张量与4096概率文件；Check兼容、Check/Run负例及不覆盖原记录继续通过。Agent example 的检查范围是World/校准/物理，模型部署/资源历史不在此证明中。所有资格任务终态，唯一 owned Linux 容器 a027af785ad4a7ba4673f51417ebe48c70c9bb94b59cc9447638bca9a4a85069 已停止/移除，独立检查确认不存在。证据保留：

- /tmp/kinetra-visual-session-control-qualified-verification.json
- /tmp/kinetra-visual-session-control-qualified-mac-source-manifest.json
- /tmp/kinetra-visual-session-control-qualified-linux-source-manifest.json
- /tmp/kinetra-visual-session-control-qualified-final-*.log
- /tmp/kinetra-visual-session-control-qualified-linux-*.log
- /tmp/kinetra-visual-session-control-qualified-mac.py
- /tmp/kinetra-visual-session-control-qualified-linux-bounded.py
- /tmp/kinetra-verify-visual-session-control.py

开发期失败日志保留为 dev-clippy4/dev-test2 等；修正仅为fixture局部lint与每个拒绝场景独立新owner，避免测试倒退设备时钟。最终使用固定的新源全量重新资格，没有删除失败证据。

## 未完成范围与下一步

生产 endpoint 仍未将真实接收的 heartbeat/cancel/父进程丢失信号接入该 owner。下一步组合现有 World lane、独立启动 scope、有限信号邮箱与 WorkerSession，随后补齐视觉子进程监督。平台严格 World 成功证据 profile 当前仍拒绝 heartbeat/短初始lease及未知终态布局；本轮没有绕过成功验证器，受控终态使用既有三流 runtime 回放。需要明确扩展父进程 profile 和独立预期，才能声称完整受监督归档成功。

持续视觉、公开Agent闭环、模型资源/部署联合历史、硬件和完整愿景继续推进。独立依赖提案状态不变。完整目标保持active，整体工程估计仍约63%；该比例是工程估计，并非测试数量换算。
