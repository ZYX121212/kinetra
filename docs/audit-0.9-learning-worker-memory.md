# 第六十二检查点：原学习任务的非阻塞历史查询

完整愿景仍 active。第六十一检查点提供实际仓库注册与普通 Worker 查询，本轮让学习 Worker 使用自己的 DanceTaskDeclaration/TaskIdentity/原 TaskWorkBudget 消费这些来源；不伪造导航任务来套用旧 AgentMemoryQueryRequest。模型学习工具白名单和旧 bounded-learning-v1 记录规则不变，尚未接通学习 Supervisor/model read_memory。

## 执行与来源合同

显式现有仓库与逻辑机器人配置采用：

```text
kinetra-worker --learning-sim-session --memory-repository ABS_REPO --context-robot ROBOT32
```

没有配置时保留原学习启动。成对参数、canonical private 0700 仓库、UID/600/单链接/有界原文件和完整 Memory scope 在启动前核对；缺失、损坏、外 scope 或不安全仓库不自动创建/修复。只有已确认静止且非终态的学习 Owner 可开始读取。原学习 task/session/principal/simulation clock、180s exclusive deadline、8s 完整目标、三 cue 下限与全部七项原预算进入查询档案；原始任务文件和 bootstrap 也保留实际 TaskLimits。

查询与 body 读取共用原 StateQuery 总额度 48，Memory 本身另有至多 48 次限制；失败、disabled、取消、超时不退款，不增加候选、试演、模型或运动额度。累计 total ordinal 生成当前任务的 causal query ID，不能通过重建 façade 或新 reader 重置。记录原请求时刻、100ms 或剩余原期限中更短者、当前 body 1/skill 1 的固定 local Sim compatibility、独立 realtime retention clock。原来源的 task/session/time/digest 仍完整保留；不是刷新原物理观察或授予执行权。

沿用既有独立来源线程、八个总 IO 名额、当前仓库与每次来源重查。学习循环仅轮询，仍处理原期限、Stop 和输入断开；试演/正式动作中的其他输入沿用原取消规则，控制执行不等待文件线程。读取线程卡住不释放其名额、不替换线程，也不让取消加入等待。过期 pending 转为 retired；实际返回后才回收名额。不得把“请求超时”解释成底层 IO 已停止。

Memory 扩展只使用明确的 local frame v2：`{"version":2,"command":{"type":"memory","query":"stopped-motion-v1"}}`。其他旧命令仍仅 v1；旧 v1 Memory、v2 Stop/body、重复/未知字段、外 scope 参数和非法关键词拒绝。既有 Agent/Episode/Memory 格式不改变，不增加 crate 或依赖边。

## 可核验档案与输出

已收费查询在提交来源 IO 前写入 exclusive admitted 档案，结果准备后写入 exclusive completed 档案；取消只在 Stop 响应之后的结束阶段尝试写入独立 cancelled 档案。完整 canonical JSON payload 及其 SHA 保留身份、原预算/收费、查询与期限、结果健康/排除原因及完整 MemoryArchive。原 learning evidence 目录中的这些文件不是来源生产者认证，也不构成持久恢复或执行许可。断开/退出可能只留下 admitted，不能推断结果或交付。

输出包含完整 sealed receipt 对象，避免重复十六进制编码整个对象。历史 snapshot 上限 5,000 bytes，完整准备反馈上限 15,000 bytes，给现有 16,384-byte 进程响应及固定 status 留出空间；超限明确 Capacity，不截断后宣称成功。Available 与 Disabled/Unavailable/Expired/Cancelled/Capacity 分开，存储失败不成为健康空结果。

completed 表示读取结果已准备并保存；`caller_delivery_verified=false`，不是调用方确认收取。档案同步与输出本身属于普通阶段，当前模型端的最终交付时限/关联核验尚未实现，不能将准备时间冒充模型收取时间。只有未来独立模型日志与原响应交付链闭合后，才能认定模型使用了这些历史结果。

## 验证与局限

新增实际学习进程在原 dance goal 下查询第五十九检查点已保存的真实失败 Episode，来源 SHA 6eb62cc2a695ea40a7e536e1ccfb9b801f0796befa71704c79c850d354745913。不同新 task/session/时钟读取旧历史；原 body/skill 与 source clocks 不变。分别核验 root 丢失、损坏、恢复、删除后热查与新学习进程冷查为空。首次/末次 body 反馈与六份 Memory admitted/completed 原档案证明共用原查询额度。另验证 Disabled 不冒充健康空结果、47 次 disabled + 一次 body 用尽 48 总查询后拒绝、无重置/退款，以及启动参数/外 scope/损坏/权限拒绝。

三个受控 runtime tests 用已确认 parked 的普通线程验证精确 exclusive deadline 拒绝、IO 名额保留和非阻塞取消；额外将证据目录变为不可用，验证取消准备不做文件 IO，Stop 确认先于结束阶段取消归档；归档失败保持非成功退出，不反向取消已经确认的停机。线程由测试明确释放，不将超时视为完成。这些 tests 不代表真实模型、网页、硬件或生产者认证。

开发期修正了 CorrelationId 访问方法和 120 行编排函数 lint；通过拆出原 body/reference 操作保留行为，没有放宽 lint。发现完整档案再次十六进制会超过现有响应上限，改为 sealed 对象与固定容量，并增加实际响应长度核验。首次冻结后源码复核发现取消确认前存在同步证据写入，主动中止旧快照测试并保留日志；调整 Stop 确认顺序后重新完整资格。最终七阶段、13 crate 架构与 24 个独立核验全部通过。2,313 tests / 60 groups，零失败/ignored；795 编译输入、1,231 冻结输入，七既有编译文件修改/三普通文件新增，四份资格二进制 SHA 最终一致。22 份新增保存档案独立核对完整原目标/limits、六次查询与两次 body 的共享收费、admitted/completed canonical SHA 链、缺失/损坏/恢复/删除与来源原字节、公有只读投影及现有响应行上限；controlled Worker 查询、parked IO 和 Stop 确认顺序证据与真实模型验收分开。旧真实模型/物理基线、首次视觉 Deadline 与 Memory 容量失败和未确认根因继续保留。最终七阶段与独立核验结果记录在 tmp/learning-worker-memory-qualification-2026-10-16-r2/。

本轮新增注册/查询样本 API=0、运动=0；完整回归仍运行既有仿真执行。真实模型 Memory 工具与封闭交付记录、完整参考/候选上下文束、跨任务迁移、视频、训练和实机仍未完成。
