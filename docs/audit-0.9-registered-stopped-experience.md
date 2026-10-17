# 第六十一检查点：停止失败来源注册和实际 Worker 查询

本轮沿用已认可的 Worker 仓库、普通工作线程、来源检查与只写者边界，在既有模块内增加停止失败注册和查询组合。没有增加 crate、依赖、协议格式或设备权限。完整愿景仍 active。

## 注册合同

显式操作入口只接受已经存在的私有 Memory 仓库、完整 scope、expected generation、独立 UnknownRecording 关联、原 Episode 与独立选定的 runtime/generation/device。它不自动创建/修复仓库，不是模型写工具。采用既有平台 sole writer 和原子 compare-and-set；活动写者、过期 generation、未解决 pending/recovery、损坏/不完整/非私有或符号链接输入均拒绝。输入关联仅允许单一 Experience、FIRST revision、原 recorded_at、固定 stopped-source-binding-v1 文本/标签和 body 1。这里是现有本地 Sim commissioning，固定 setup MotionVerifier；不允许模型/源选择容限或跨身体升级。

先按原字节/完整 SHA 与显式停止配置重新验证失败，再构造有限历史记录；在注册任何文件之前插入有界索引，拒绝重复 ID、墓碑复活和容量超限。三个来源文件是 common binding、完整 stopped Episode、canonical stopped-root；根保存固定版本和原 runtime/generation/device 与 binding SHA。根的 JSON 采用严格完整字段和 canonical 重编码；文件后缀 .pb 沿用本仓库命名，不表示根是 protobuf。正文、源时间和原任务保留；civil retention 使用现有一天策略，不刷新物理状态。

输入重读一致后，来源以 exclusive immutable 文件写入并同步目录，冷重开并 inspect，再原子发布仓库并冷读取对照。根/摘要检查不认证生产者：操作者负责独立 commissioning 和输入来源。崩溃可能留下未发布的不可变孤立来源；它们不被自动认作已发布 Memory。pending/写锁恢复需要既有显式审查，不自动覆盖或清除。停止来源尚无专用 GC，有限目录上限仍会拒绝继续添加。

## 查询与撤回

既有普通 Memory source capture 按私有注册文件识别 World/Stopped 格式，禁止依赖查询记录标签选择解码器；同摘要双格式冲突或缺少 stopped root 拒绝。缓存保存格式、binding/root 摘要，后续每次读取在原 deadline 内重新打开三个当前文件并核对 UID、权限、单链接、目录身份与完整摘要。缺失、损坏、格式变化、冲突不能沿用旧缓存，也不静默退回健康的旧格式。停止投影仍不生成 World selection、当前状态或执行权。

实际 Worker 测试启动独立任务 B，从实际持久仓库查询原任务 A 的真实已保存失败 Episode。它不调用模型、不产生新运动；不同任务/时钟与新 retention 不改变原来源。另验证每份来源分别丢失/损坏/恢复、双格式冲突、独占写者/过期 generation/重复/截断输入拒绝、非私有输入/符号链接/pending 拒绝、删除后热查询和冷任务查询均为空、原来源不改写且墓碑不可复活。

## 验证范围

原字节来自第五十九检查点已保存的真实失败试演，SHA 6eb62cc2a695ea40a7e536e1ccfb9b801f0796befa71704c79c850d354745913。独立 association 为第六十检查点保留的明确测试元数据，robot=77/body=1 是本地委托配置；这不是生产身份认证。保存实际 operator receipt、当前三来源、完整 Memory/query/task-origin 档案，供独立重开核验。首次冻结之后发现测试保存的发布回执可能被其他独立测试覆盖，改成从本次独立输入目录复制与快照对应的回执，再重新完整七阶段；首次冻结测试主动中止，日志和 superseded-run-interruption.json 保留，不作为最终输入证明。开发期 Clippy 曾发现编排函数 103 行超过 100 行限制，拆出 pending 检查后修复；未扩大 lint 容限。

最终资格结果见 tmp/registered-stopped-experience-qualification-2026-10-16-r2/。最终七阶段和 13 crate 架构检查通过：2,306 tests / 60 groups，零失败/ignored；792 编译输入、1,227 冻结输入，七既有编译文件修改、四份普通文件新增，四个资格二进制摘要复核一致。23 个独立脚本通过，核对七份新增保存档案，包括 canonical root/binding/完整 Episode 摘要、原时间、不同 task/session 的实际 Worker 查询、发布回执与完整快照 SHA/retention anchor 对应及公共只读投影重开。独立脚本首次错误地将 civil epoch 的 16 字节数组与整数比较；按原编码解码后核验通过，未改产品代码或源档案，首次脚本/失败日志/结果保留。原视觉 Deadline/Memory 容量首次失败和未确认根因继续保留。本轮注册/查询样本 API=0、运动=0；全回归仍运行既有仿真执行测试。

这一步完成的是实际持久注册和普通 Worker 查询。学习 Supervisor/模型 read_memory 路由、完整参考/候选上下文束、真实模型跨任务迁移、视频/训练/实机验收仍未完成，不宣称 L3 学习完成。
