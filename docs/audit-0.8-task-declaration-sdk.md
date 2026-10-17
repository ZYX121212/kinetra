# 0.8 原始任务声明格式与 SDK 绑定检查点

日期：2026-10-05。属于已认可 proposal-0.8 的 protocol agent/schema 与 Agent
任务投影范围，沿用已认可的 core TaskDeclaration/TaskLimits。不增加 crate、
依赖、传输、认证或设备权限。

## 实现

Agent schema 增加独立 version=1 的 TaskDeclaration 和七类 TaskLimits。
格式完整保留 task/session/principal、原 declared_at/deadline/clock、全部目标
与 home 实体身份、累计 motion/recovery/model/query/search/candidate/trial 上限。
学习上限缺省零仍禁止学习，解码不推断额外权限。声明目标顺序原样保存，
不规定机器人执行顺序。旧 InvokeSkill 与 control 1.40/header/message kinds
保持原定义；这里尚未注册新的 live task 消息或接受持续任务会话。

protocol 的 encode/decode 使用现有 domain 校验，不复制业务规则；解码前
执行1024字节上限，再要求完整 Protobuf canonical 重编码相等，拒绝未知/
重复字段、非最小 varint、非规范字段排列和截断。所有 u32 预算检查转换到
u16，不截断整数；目标最多8个，原预算必须覆盖完整访问和返回，不能裁剪
目标来接受。命名 AgentTaskError 保存原 Protobuf/metadata/domain 错误。
声明本身不是认证、授权、已接受任务或完成回执；历史解码不会续原有效期。

AgentTaskBinding 的初次 SDK 绑定匹配可信适配器提供的完整 TaskIdentity，
并检查实际接收时刻在原半开窗口；初次目标/预算来自外部已认证 owner 的
完整声明，SDK 本身不认证该来源。随后接收声明必须与全部原合同相等，
包括目标、身份、学习/运动额度与原时间。已接受接收时间不能倒退或跨时钟；
失败不推进接收游标。原合同只暴露共享借用，没有设置完成、增加额度、
替换目标、设备或 socket API。这个 SDK 游标不替代可信 owner 的预算总账。

新增5个 protocol 与3个 SDK 行为测试覆盖完整最大配置/目标往返、旧学习
额度零、未知/重复/截断/超大字节、整数溢出与各类资源上限、空/重复/home
混同/过量目标、错误版本/身份/原期限/跨时钟，以及修订企图替换合同和
拒绝后的游标原子性。8项局部测试通过。

schema摘要随原 proto 更新，使用固定 protoc35.1 重新生成提交DTO，并将
对生成原字节、机器依赖图与全部原生执行入口进行最终核验。

## 最终资格

原Mac/Linux整仓库all-targets运行各1776项/41组，0失败/0忽略；开始时
578个选定输入相同。然而运行期间另一项0.10 Runifold迁移改变Cargo/adapter
源码并引入新文件，Mac最终source_unchanged断言失败，Linux测试后重新构建
遇到缺少新依赖的离线错误。两项driver均非成功退出，自有Linux容器已回收。
这些运行不能成为当前工作区的整仓库资格，也不能将通过的测试数改写为
完整批次通过。原fmt/check/clippy曾通过，但不覆盖随后提高的Rust最低版本。

为了停止追逐共享目录变化，在/tmp/kinetra-task-wire-immutable-checkpoint
保存了927个文件的完整独立验证副本（排除构建/输出/临时目录），复制前后
摘要相同，副本逐文件与捕获摘要一致；未回滚或覆盖任何现场并行改动。
在同一固定副本上，Mac与固定Linux镜像的Agent/protocol all-targets check
及新增5+3项实际测试通过。Mac这两个crate的格式检查、固定protoc35.1
生成字节核对及13个crate依赖元数据核对通过。Linux网络禁用，固定镜像
sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950，
专用容器已停止、移除并独立确认不存在。

固定副本的严格clippy仍失败：新的workspace Rust1.88最低版本使既有core
中11处collapsible_if触发-D warnings。没有放宽警告或声称其已修好；固定
副本整仓库fmt也显示并行brain文件仍在格式修改中。Runifold合并后的全局
检查必须在源码完成后重新运行，当前明确未取得完整仓库资格。

独立复核再次读原测试日志，确认两平台各8项、无忽略，并核对固定927输入
不变；6个新增生产/schema/测试文件仍与现场相同。证据：
/tmp/kinetra-task-wire-immutable-checkpoint-manifest.json、
/tmp/kinetra-task-wire-immutable-own-verification.json、
/tmp/kinetra-task-wire-immutable-linux-verification.json、
/tmp/kinetra-task-wire-immutable-independent-verification.json。
上述作用域明确排除整仓库与Runifold验收，不代替native/任务持久证据。


## 仍需实现

这里仅交付原任务合同的明确格式与 SDK 不可变绑定，并非持续 task 通信、
模型 call-ID 去重、root task journal、物理 Episode 关联与独立因果重开。
持久任务记录和生产 GPT 入口继续实施；实际模型自主访问与恢复尚未验收，
阶段A、后续Memory/实机/现场视觉与完整愿景均未完成。


## 后续固定合并资格（2026-10-05）

随后[起点档案检查点](audit-0.8-task-origin-archive.md)完成固定合并版本的
Mac四项检查和双平台各1792项/43组资格，包含此处SDK代码。原先失败记录
保留为历史结果。最终共享目录4个模型接入文件又发生变化，所以仍不能
宣称当前不断变化的整个目录具有同一资格。
