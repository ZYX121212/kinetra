# 0.8 原命令历史的一致性检查

日期：2026-10-06。按既有记录边界推进组合重开，在 protocol 内增加普通实现文件 task_command_history.rs，没有新目录、crate、依赖或依赖方向。worker 控制与执行路径不变。

公共 TaskCommandExtent 明确要求独立提供原记录数与输入数；不是通过发现文件自行推断完整性。TaskCommandHistory::verify 对有序单项记录检查原 task/session/clock、连续 producer sequence、连续输入序号、单调记录/接收时间，以及同一输入不可改变的接收时间。固定 64 项借用输入表，不复制响应或输入大对象；最多检查声明记录数加一，超额或无限迭代来源拒绝。最多 384 项记录的原格式上限不变。

每个输入可保留一次拒绝或接受控制；响应必须遵循 response → local-write-prepared → completed/failed，禁止缺少输入、阶段乱序、重复阶段、控制后响应或在尚未拒绝的不完整输入上响应。部分前缀可包含尚无处置的输入或尚未完成的本地输出，摘要分别保留这两项数量，不把有效前缀改称终态或远端 delivery 成功。

引用重复原结果时，要求完整响应原字节与此前首次、已完成本地写入的原调用完全相同，并保留各次输入的真实原字节。禁止引用尚未写完、写失败、另一次重复输出或不完整输入。响应比较完整字节，不只比较摘要、长度或结果字段。等价命令可能有不同空白，历史格式不解析或推断其语义；原不可变调用参数由既有应用绑定独立验证。检查不解析动作、不授予许可、不封装物理成功，也不重新执行历史。

五项公共行为测试覆盖执行中延迟输入、原重复响应、诚实开放前缀、缺项/尾部缺失/乱序/超额及无限迭代、身份/时间变化、输入重复、阶段冲突、重复结果替换与不完整输入、重复链、真实写失败分类与 64 项容量。实际子进程新增一项行为：明确独立五输入/20 记录，完成原一步及重复提交，含空白不同而参数相同的重复输入，只产生一个物理子档案；公开重开原历史成功，省略中间项拒绝，独占保存并重开自身仍有效的替换响应后，整段历史拒绝替换。同时把已有目标/异参拒绝、畸形/半行/超长输入与真实断管档案接入整段检查，各夹具独立给定明确记录/输入数；14 项实际 Brain 会话测试和定向严格检查已通过。

初次检查发现 Timestamp 故意不提供跨时钟排序；现先匹配独立 scope，再比较同域原纳秒值。严格 clippy 发现五处分号风格问题，已修正；原失败日志保留在 /tmp/kinetra-command-history-focused-check.log 与 -focused-clippy.log、-focused-clippy-2.log、-focused-clippy-3.log。新增文件含测试超过 500 行，已审视单一职责仍是只读、有界、原命令历史的一致性检查。

固定 978 项原文件的副本完成 macOS fmt、全工作区 all-targets check、严格 clippy、全工作区 all-targets test；1,882 项 / 45 组，零失败、零忽略，原 91 个 native 标识在完整日志中各出现一次。Linux 待 macOS 结束后使用同一固定源码、原固定镜像和离线依赖，完整 protocol all-targets 共 203 项 / 11 组及实际 Brain 会话 14 项 / 1 组均通过。新增五项公共历史行为及一项实际重开/替换拒绝案例双平台通过，已有三项观察档案的整段检查也通过；Linux 此轮范围不称为新全工作区资格。独立比较全部 627 项 crate/资源/Cargo 输入与当前工作区一致，冻结全部原文件全程一致；专用容器已停止、移除并独立确认不存在。

这是组合任务档案的一个只读组成部分，尚无 producer 终端计数/认证、公共模型+任务转换+物理子档案的完整组合重开。声明匹配不证明没有未读取输入或后续记录；独立计数缺失时不能宣称完整。模型/API 实际多步及可恢复失败、Memory、实机、感知和学习的完整验收仍未完成，愿景 goal 保持活动。

复核发现输入原字节比较会误拒绝原 worker 已允许的等价空白命令，已删除这一错误要求；各次原输入保持原样，响应与首次引用仍作完整字节比较，参数身份仍由应用绑定验证。中间固定版本的验证在全量测试之前主动停止并保留日志，不作为最终资格。

独立复核为 `/tmp/kinetra-command-history-independent-verification.json`；macOS 资格为 `/tmp/kinetra-command-history-qualification.json`，Linux 定向资格为 `/tmp/kinetra-command-history-linux-qualification.json`。完整 macOS 日志 SHA-256 为 `484490f10dfbee15911ff90f9e084c1ddb9739472571af0e7f03e5515987eea0`，Linux protocol 为 `367ffdab902fc2d82129403a3d6ad81be64580c1960c7f4d4e073565dea54b8c`，Linux Brain 会话为 `d2dcea6b4709ea5f8b82bfa52db1cbf92a4a3aa755a44f060072ad14e90bf992`。中间冻结源码与日志保留于 `/tmp/kinetra-command-history-intermediate-qualification` 并核对原摘要，未作为最终资格。局部修正曾遗漏一个响应模式中的 bytes 字段，已补回，原 -focused-clippy-6.log 保留；最终严格检查通过。

当前运行进程未配置 OPENAI_API_KEY 或 DEEPSEEK_API_KEY；这里只验证固定刺激和实际本地仿真，不构成真实模型 API 或自主恢复验收。

后续 [有限命令关闭验收](audit-0.8-command-close.md) 提供原 producer 数量、结束原因/时间和可选 ingress 关闭证据。完整有限命令历史检查拒绝未捕获输入、开放阶段与晚到来源；None 保持未知，上限与解析失败不变成底层 EOF 或物理成功。组合模型/任务/物理档案与认证仍需完成。
