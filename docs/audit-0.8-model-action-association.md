# 0.8 原模型对象与动作绑定的只读关联

日期：2026-10-06。沿用 kinetra-openai 模型记录与 protocol/agent 依赖边界，增加原模块中的普通实现文件；没有新目录、crate、依赖、依赖方向或测试目标。这个适配层仍不拥有设备、socket、认证服务、本地控制循环或当前执行权限。

公共 BrainActionBinding::verify 接收调用者以独立 task/session/clock 重开的 Root、Request、Response、Decision、ActionBinding。校验同一原 scope/clock、同一原 attempt、正确阶段、原记录时间不逆序；检查规范化模型对象、原配置/请求/响应模型引用、确实提供 invoke_skill 工具、单一原调用、原始参数文本和结构化参数一致、精确接受决定以及原响应/调用标识。六个动作参数依既有工具解析器验证并与原动作绑定逐字段相等；零 invocation、变更参数、额外字段或 execution_authority=true 拒绝。

返回原 scope、响应/调用标识、六项已校验参数及原 worker invocation。结果仅表示原对象关联，不是已接受的当前 ModelTurn、执行许可或当前状态。invocation 仍须与原 worker 提供的标识及命令记录独立关联。这里不回放跨轮次预算、工具 offer 的原状态依据、原截止时间 admission、物理结果或生产者认证；这些缺口保留，不能称为完整模型因果重放、真实云端大脑或完整愿景完成。

原发布端 bind_action 与只读关联共用精确动作载荷构造，原字段和字节形式保持不变；内部模型引用方法仅放宽至 crate 内父作用域，未改变公开配置接口。既有原记录的 IO、同步、关闭、重开、私密推理拒绝与 continuation poisoning 保留；关联 API 做有界对象处理，不创建 provider、不采样或续期时钟、不写记录。

新增三项行为测试使用实际原记录 producer、受控 provider 响应和公共关闭重开：原关联返回 typed 参数且不产生第二个 provider attempt；16 项 canonical 单对象替换及拒绝决定、没有提供工具、typed raw-argument 不一致均拒绝；错误模型、并行原工具调用、未提供工具名称与 namespaced 私密推理拒绝。所有六项参数均有独立替换，原 36 项回归保留，模型适配 all-targets 定向 39 项通过。测试是受控响应，不是真实 API 或硬件证据。

最初编译拒绝复用模块私有模型引用方法，已明确内部可见边界；新增夹具若干分支缺少分号曾被严格检查拒绝，均已修正。原日志 /tmp/kinetra-model-association-focused-clippy.log、focused-clippy-2.log 和 focused-clippy-5.log 保留；focused-clippy-6.log 的修正后严格检查通过。新关联实现 223 行，原记录夹具约 746 行仍为同一有界记录生命周期，审视职责未引入新架构层。

固定源码验收已完成：987 项源码输入保持原哈希；当前工作区的 632 项编译输入和资源与验收快照一致。macOS 的 worker/supervisor 与示例构建、全工作区格式、编译、严格 Clippy 均通过；单次完整全工作区测试通过 1,895 项、45 组，零失败、零忽略。原 91 项 native 检查标记各出现一次，既有命令历史、关闭、独立物理/任务因果重放和新增三项模型关联行为均保留并通过。

Linux 使用相同固定源码、无网络容器和已审核的离线 native 资源，定向通过协议 207 项、模型适配 39 项、worker 会话 20 项，共 266 项、13 组，零失败、零忽略。这是定向资格，不是 Linux 全工作区验收。新增三项模型关联行为在两个平台均通过；本轮拥有的容器已停止、移除并独立确认不存在。

原始日志与退出结果保存在 /tmp/kinetra-model-association-qualification.json、/tmp/kinetra-model-association-linux-qualification.json 及对应日志；独立核对报告为 /tmp/kinetra-model-association-independent-verification.json。完整 macOS 测试日志 SHA-256 为 e72fdcd42deda871bc491ec7a8172a06b1fa3ecec89cfe32ebf5c19c9555cfde。原日志计数、案例、输入哈希和容器清理已逐项核对，没有将部分运行拼接成完整运行。

目标保持活动。下一步仍需关联原 worker 命令与回执、模型工具 offer 的原状态依据，以及完整历史中的预算与截止时间判断；真实 API、反馈驱动恢复、Memory、真实摄像头和物理硬件证据未由本轮建立。
