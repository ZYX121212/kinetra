# 0.11 第三十二检查点：显式历史读取策略与真实 DeepSeek A/B 边界

本检查点在既有 supervisor 的非控制组合入口增加显式历史读取策略，并保留真实供应商失败记录。没有新增 crate、依赖边、schema、设备句柄或执行权限。完整愿景仍 active，B9 未完成。

## 行为

配对指定 `--memory-repository ABS_CANONICAL_PRIVATE_DIR --context-robot ROBOT_HEX` 后，可选择一个互斥策略：

- `--memory-export-only`：原 Worker 继续按原完整执行证据自动导出经验；模型不获得 Memory/Context 读取工具和查询 binding，每轮仍以新状态和原类型化 Skill 提案完成目标。
- `--memory-before-state`：开始只开放 ReadMemory；可用或降级的完整快照反馈成功记录后，只开放 ReadContext；完整已记录 Context 成功反馈后，开始原新状态/Skill 提案交替。拒绝、缺失或不可用反馈不推进阶段。读取完成后不重复开放可选历史工具。
- 没有指定新旗标时保留原 Optional 行为。缺少配对仓库、重复或冲突策略均拒绝。

这是操作员选择的工具策略。具体查询文本、是否命中、动作顺序和全部提案参数仍由实际模型返回；不能称为模型自主判断是否需要读取经验。策略只控制原有工具可见性，不赋予历史数据当前真实性或执行权。Available 空快照也可推进，不能因此声称读取到经验。原 24 attempts、48 tool calls、170 秒、8k estimated/report input、2k output、100k 累计保守预约均不放宽、不重新开始。取消和本地停止仍独立于模型预算。

## 控制验证

新增三项策略测试覆盖原窄工具白名单、每阶段唯一工具、拒绝不推进、原默认可选读取、导出不读取、重复/冲突及无仓库配置。标记：

```text
model_history_policy ordered_memory_context_state=true one_offered_tool=true refused_history_not_advanced=true original_allowlist_retained=true execution_authority=false provider=none
```

这是策略反馈头的控制测试，不是独立 Memory 来源或真实模型证据。既有实际双 Worker / supervisor Memory/Context 桥、原来源和完整查询回放测试全部保留。

## 真实供应商记录

实际 provider catalog HTTP 200 确认 `deepseek-flash`，随后以用户授权凭据在原有非控制模型边界调用。凭据只保存在进程内存/供应商环境，Worker 显式移除凭据变量；证据目录逐文件核对没有凭据。

首次记录 `tmp/deepseek-memory-live-2026-10-08-1791465106686953000/`：Optional 模式模型首次返回两个并行 read_state，整批在执行前被拒绝，Task A exit=2，Task B 未开始。原失败 scope 没有重开。分别使用原公开 `--brain-model-replay` 和 Worker `--brain-sim-replay` 独立选取任务/root/close 回放，均 exit=0：原闭合记录一项 admission、零接受提案，设备停止、任务未完成、零 physical children。拒绝响应原文保留；回放的 reported=0 不抹去拒绝响应中保存的 provider usage，也不证明供应商计费为零。

新策略单独新 scope 记录 `tmp/deepseek-memory-policy-live-2026-10-08-1791466651884793000/`：

- Task A，ExportOnly：exit=0，六次实际 model admissions，三项已验证原动作，两个目标加原 home、stationary、goal=true；原预算预约 65,649，实际返回累计 usage 16,615，最大 reported input 4,515。公开完整模型闭合回放和含全部 planning observations 的模型/Worker/实体动作回放均通过，三 physical children。原实际 sources 和注册经验保留于私有仓库。
- Task B，BeforeState：exit=2。实际模型先以指定关键词 ReadMemory；冷准备原查询 Expired 拒绝。第二次仍是实际模型提出的新收费查询，但它增加了 `previous task landmarks`，导致三条经验均被关键词过滤，Available 快照 records=[]。不能声称实际历史经验已被选中。随后 ReadContext、ReadState、InvokeSkill 完成第一目标，再 ReadState；下一轮在供应商调用前出现原 Capacity 拒绝，没有第七项 model admission。已记录六次预约总量 77,996、实际累计 usage 22,623、最大 reported input 6,525。Worker 安全停止，goal=false，第二目标与 home 未完成。

Task B 原完整模型闭合和全部已交付动作/反馈及 Worker 物理因果回放分别通过，一 physical child。最终原 ReadState 未消费；严格含 Memory/Context 与完整已消费 planning 的联合回放拒绝 Binding，这一拒绝也保留。不能以动作回放通过代替完整 Memory/Context 联合链通过。生产失败日志仅报告 Capacity，未保存下一候选的细分拒绝 metadata，因此不声称已独立证实它具体触发哪一个容量子条件。

所有回放是原字节的只读历史核验，new_execution=unavailable，没有新增 API 调用。供应商网络行为和目录记录由实际过程采集；独立回放明确 real_provider=not_evaluated，不是供应商身份认证证据。旧 2026-10-07 实际 nominal/recovery 两链用本轮构建只读回放通过，311 原来源摘要不变。

## 全仓资格

macOS 配置实际 ONNX runtime 后，Worker/supervisor 构建、回放 example 构建、协议生成一致性、全仓 fmt/check/严格 clippy/test 七阶段均 exit=0。2,191 项测试 / 56 组通过，0 失败、0 忽略；13 crate 架构 metadata 通过。固定源码 1,145 个输入，其中 742 个编译/架构输入；相对第三十一检查点 3 个编译输入变化，包括 1 个现有模块内普通实现文件。Cargo.lock、依赖图和协议版本不变。独立验证固定源码完整清单、七阶段日志摘要、全部既有及新策略行为标记，以及旧实际 DeepSeek 两链与本轮实际 A 成功/B 部分失败/首次并行拒绝的来源、日志及明确回放边界。最终文档更新后再次核对编译源码。

## 下一步与边界

跨任务查询应在有限重试时保持原匹配约束，并独立证明实际选中源记录；需要完整、可回放的供应商兼容原 checkpoint/窗口机制和原累计预算，不能截取最近几轮、丢弃 opaque reasoning、恢复执行权限或重置预算。容量拒绝的候选 metadata 和未消费状态失败尾也需要可验证记录。B9、学习效果、新观察纠错、Memory 生产 retention/GC、真实硬件/摄像头验证均未完成。当前策略与真实部分进展不构成自主学习、训练或 AGI 完成证据。
