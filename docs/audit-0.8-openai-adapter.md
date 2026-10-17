# 外部 OpenAI 适配器实现检查点

日期：2026-10-04。状态：首批适配器/SDK接口及双平台整仓库资格通过；尚未验收阶段A。
项目所有者已明确认可[阶段A架构方案](proposal-0.8-real-gpt-autonomous-simulation.md)，
认可原话为“同意 继续吧”。新增边界按该方案执行，没有继续重复请求视觉认可。

## 当前实际实现

新增一个 model-adapter crate `kinetra-openai`，只直接依赖 core、protocol、
Agent；Supervisor增加该向内依赖并同步机器声明。根workspace、AGENTS和
架构说明同步；架构工具强制新适配器允许集合和layer，拒绝其他crate反向
组合OpenAI。当前Supervisor旧入口保持原语义，尚无持续GPT任务生产入口。

供应商库、认证header、HTTPS和JSON只留在适配器。生产客户端固定访问
OpenAI Responses endpoint，只允许HTTPS，禁止redirect及自动retry；最大
网络操作15秒、连接5秒，并服从调用者原deadline。没有公共监听端口、
相机、ROS、Zenoh或设备API。阻塞客户端必须放在独立非控制线程；它内部
使用网络runtime，不把“blocking”错误表述为没有Tokio或没有后台线程。

ApiKey限定长度并验证header，标记sensitive、Debug redacted。from_env不
输出值；不宣称安全擦除堆内存。HTTP错误不保存或输出供应商错误body。
现在没有配置API key，没有真实OpenAI请求、模型回复或账户访问成功证据。

Tool allowlist最多5个唯一工具；发现、state、progress/cancel和World skill
提案使用固定strict schema及parallel_tool_calls=false。状态query为类型化
枚举；实体、Skill/context ID为非零规范hex，skill revision/state version
非零。未知工具/字段、重复字段、超长arguments、非法ID和坐标参数被拒绝。
所有模型输出都是提案，不能自行授予Authority、permit或task成功。

Conversation最多24次尝试，累计实际usage最多100k token，单响应请求输出
2000 token。输入/continuation最多64KiB、单response先按128KiB有界读取，
最多16个output item、最多一个tool call。请求前以UTF8字节保守估算并执行
8k输入预算；估算不是精确tokenizer。实际usage缺失、不一致或超限均拒绝。
opaque reasoning continuation保留原items用于协议连续性，不读取内部思维链；
Debug不暴露context/items。原call_id工具结果仅一次，重复/异参身份不能恢复
成新调用；旧provider response/call ID拒绝。HTTP或解码失败使该conversation
不确定并关闭继续，而非盲目网络重试。这不是跨任务/进程的完整去重journal。

完整response必须是固定候选snapshot、completed、无error/incomplete_details，
item显式status不能处于运行中。模型无tool输出不等于任务完成。最终decode
与commit前核对原deadline，过期不能提交新continuation。拒绝/容量错误保留
原pending tool与原输入，不清空它以重新运行物理动作。

`ToolCall::bind_world_move_to`绑定原public SDK response、实际公布skill与route、
原context/revision；invocation/session/correlation/time/deadline由本地scope
提供。使用原SDK delayed selection接口，不从模型生成坐标、source或校准；
保持原observed_at/valid_until，并保留具名SDK错误及原因链。构造request之后
仍需真正Agent admission、当前World/calibration/lease及双层安全。Object/
Human/Obstacle不可因云端选择变成可导航Landmark。绑定不执行、不发Stop、
不生成Accepted/receipt，也不证明原World catalog仍为当前版本。

## 依赖审查

所有新直接依赖通过cargo add加入：reqwest0.12.28（关闭默认feature，blocking
和rustls-tls）、serde1.0.229（derive）、serde_json1.0.151。Cargo.lock保留
实际解析版本；锁文件包含113个新增registry package，不把它们都宣称为
当前host已激活的依赖。检查实际reqwest feature集合，没有default/native-tls/
default-tls/http3。TLS采用rustls/ring，无新增OpenSSL vendor SDK或HTTP服务。

reqwest声明Rust1.64，Cargo本轮按workspace声明1.85选择兼容解析（部分ICU
新版本因更高MSRV未选择）。实际资格用当前固定1.96工具链，不冒称另跑了
1.85编译。第三方Rust/C依赖含unsafe实现，未作认证安全证明；workspace
自有代码继续forbid unsafe。没有把第三方库加入core/runtime/Agent的直接图。

材料：`/tmp/kinetra-openai-reviewed-features.log`、
`/tmp/kinetra-openai-reviewed-metadata.json`及Cargo.lock。
官方协议来源沿用[Function calling](https://developers.openai.com/api/docs/guides/function-calling)
和[固定模型快照说明](https://developers.openai.com/api/docs/models/gpt-5.4)，
核对strict tools、原call_id以及必须保留的continuation；不是其他provider模拟API。

## 开发验证与限制

新适配器15项受控测试通过：真实loopback TCP/HTTP编码与原response/tool ID，
redirect不跟随，声明长度/实际chunked body超限，过期无请求，secretredaction，
nestedJSON重复key，strict参数，原result单次，未知/多工具、不完整response/
错误model/缺usage，duplicate ID、commit expiry、尝试/usage容量，以及原SDK
选择/本地scope绑定和非Landmark/domain拒绝。loopback使用明确假key和假模型
response，不联系OpenAI；这些是协议/故障资格，绝不是大脑自主任务验收。

开发中修正CorrelationId Option处理、fixture descriptor移动和Clippy风格。
最初正向binding fixture误选Object，真正SDK以UnsupportedClass拒绝；改为
合法Landmark，并独立增加其他class拒绝case，未放宽原SDK规则。
原13 passed/1 failed日志保留 `/tmp/kinetra-openai-initial-binding-failure.log`。

所有新增文件不超过500行，职责分为HTTP、key、conversation、strict JSON、
tools、SDK binding和typed errors，lib只做窄出口。没有把云端协议塞进已有
1643行state模块、控制owner或入口，也没有为Task/Memory单独新建crate。

最终完整资格（同一固定源码，RUST_TEST_THREADS=1、固定原生ONNX1.23.2启用）：

| 检查 | Mac | Linux固定镜像 |
| --- | --- | --- |
| fmt/check/clippy -Dwarnings/test all-targets | 四项通过 | locked/offline check/test通过；无fmt/clippy工具 |
| 完整workspace | 1726 passed / 38组 / 0 failed / 0 ignored | 同左 |
| 新适配器受控测试 | 15项通过 | 15项通过 |
| Worker/native视觉及原生矩阵 | 150 Worker、83视觉、89条矩阵各一次 | 同左 |
| Agent native / ONNX native | 27 / 16，无跳过 | 同左 |
| 原源码/schema/model/frozen输入 | 556，前后不变 | 完全相同 |

Mac还完成Protoc35.1全部已提交DTO逐字节核对及13crate元数据检查。两端
原实际Check/Run/监督/公开入口、原SDK重开、部署联合档案、原生4096概率
逐位重现及原事件全量核对通过。未用新适配器测试数替代这些旧执行链回归。
Linux固定镜像仍为
`sha256:4732ca96fd086cb9be682050c3f0176288eebaac2b80aa2bcefccfaf198e1950`，
readonly源码/registry/native库、无网络、私有IPC。容器
`71526728e536f147b417fb35ef304b916a53b9f0431910cb1ae9722afefe96db`
已stop/rm且独立inspect不存在。第三方依赖已先fetch，再在离线容器编译。

相对上次SDK资格恰好新增OpenAI的Cargo及8个Rust文件，并改变根Cargo.toml/
Cargo.lock和Supervisor Cargo；旧Rust/control/schema/model源码均未改变。
架构工具和AGENTS/docs另外更新，不含在上述556个专用source/schema清单中。
校验结果另保存机器架构工具SHA-256；Cargo.lock及依赖解析记录保留新包版本。
本轮未重跑四线程压力资格，不把上次547输入的并发证明冒充新556输入资格。

原资格脚本/log/input清单与独立校验结果位于：

- `/tmp/kinetra-openai-adapter-qualified-mac.py`
- `/tmp/kinetra-openai-adapter-qualified-linux.py`
- `/tmp/kinetra-verify-openai-adapter.py`
- `/tmp/kinetra-openai-adapter-qualified-final-test.log`
- `/tmp/kinetra-openai-adapter-qualified-linux-test.log`
- `/tmp/kinetra-openai-adapter-qualified-mac-source-manifest.json`
- `/tmp/kinetra-openai-adapter-qualified-linux-source-manifest.json`
- `/tmp/kinetra-openai-adapter-qualified-verification.json`
- `/tmp/kinetra-openai-adapter-qualified-verification.log`

这些是本机可核查原始证据，不宣称已发布为持久CI工件。

## 未完成的目标

持续同一设备的多步骤task owner/有界总账、复用SkillPlanCoordinator的子计划、
完整context来源/任务作用域、跨provider新call ID的物理去重、持久任务证据与
离线联合重开、Supervisor生产GPT入口、真实API正常/恢复/停止验收都仍待完成。
现有conversation计数不能替代父任务累计预算，原SDK binding不能替代执行。
任务内有限conversation不等于三类Memory；阶段B/C/D及真实硬件仍无完成证据。
不把这个适配器检查点称为阶段A或完整愿景完成。
