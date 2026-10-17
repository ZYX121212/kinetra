# 视觉来源与授权期限边界：已验证停止和物理未确认

上轮已完成发送端双重错误保留。本轮首先用同一冻结源码、真实原生库和并发2
重新运行71项视觉测试：全部通过，237.02秒，75个行为标记各出现一次；537个
输入指纹仍与上轮一致。日志 /tmp/kinetra-vision-concurrent-typed-causes.log，
独立核验 /tmp/kinetra-vision-concurrent-typed-causes-verification.json。这是一次
并发通过，不是历史偶发拒绝已经定位或修复的证明。

## 期限实验和不能放宽的边界

视觉来源、原有限grant和独立初始lease存在共同的exclusive期限。原四秒任务
留有有限停止时间，但这不能保证控制进程在长时间未调度后仍拥有有效许可。
本轮明确注入延后的控制决定，未声称真实相机、宿主调度器或物理设备发生卡顿。

初始实验误以为原source/lease到期时仍一定能证明stationary Stop。原生记录
实际显示WatchdogExpired、FallbackStarted、CommandAllowed之后，原许可使用
被过期guard拒绝，终止回执为Failed(Permit, FallbackUnavailable)，没有Stop
命令/ACK/反馈/验证。完整原三流仍能保存重开并因果回放为非成功。原命令安全
允许不等于原执行许可允许；不能追加虚构的许可、静止反馈或成功结果。

首次失败和完整原末尾事件保留在
/tmp/kinetra-source-expiry-dev-native.log 与
/tmp/kinetra-source-expiry-dev-original-guard.log。调整实验以精确检查真实边界，
不修改production许可、期限、authority、Stop、World检查或父端接收规则。
该结果体现运行时不能替代硬件急停、驱动保护和安全PLC的既有工程契约。

## 九个原生边界和原始证据

新增一个既有fixture测试，三个原执行阶段（首次命令前、第一命令ACK后反馈前、
第一次反馈后下一dispatch前）乘三个决定时间（原期限前1ns、精确原期限、后1ns）。
真实原生来源、真实simulation owner、独立原World/calibration/proposal/grant/lease
和有界Ingress始终相同；明确注入control clock，不依赖宿主睡眠制造期限结果。

期限前1ns：原任务已超过其四秒deadline，但grant、source、calibration和lease
仍有效。实际独立reserved Stop使用原有效许可，真实反馈stationary，原终止
仍为Failed(Policy, DeadlineExceeded)。原完整profile、sender资格、原socket
精确最终ACK、四个独立收尾策略和原三流重开/回放均通过；所有不完整前缀拒绝。

精确期限/后1ns：原exclusive lease到期先记录，原过期许可拒绝fallback使用，
原回执Failed(Permit, FallbackUnavailable)。保留所有已实际写出的运动命令和
已记录的反馈；cause后没有Stop许可使用、prepared、dispatch、ACK、Observed
或FallbackVerified。没有静止/成功证明，不把原三流归档当作物理停止。
sender严格拒绝交付，并保留原执行与proof拒绝两个cause。四个父端独立策略
均对原最终receipt返回Receipt(UnprovenTermination)，原前缀原子不变、不给出
最终ACK结果、后续poisoned重试仍拒绝。不能用取消/关闭策略救活过期许可。

九例专项通过，0.68秒；日志 /tmp/kinetra-source-expiry-dev-boundary-fixed.log。
首轮边界重写还发现Timestamp构造和accumulator方法名拼写错误，修正为既有
公开方法，未扩大模块可见性；日志 /tmp/kinetra-source-expiry-dev-boundary.log。
严格lint要求import先于语句，已移动fixture内局部use，未放宽lint；开发日志
/tmp/kinetra-source-expiry-dev-clippy.log。一个补丁的字符串断言失败，未写入源码；
随后用精确补丁完成导入调整。

## 代码和资格范围

只修改既有vision_tests.rs，无production行为、crate、目录、模块树、依赖、
schema、模型、原RGB或配置修改。大型原生fixture维持测试例外；本轮补充了
实际严重期限延迟导致的物理未确认证据，不冒称新增了可靠硬件停止机制。

最终资格每个平台只运行一次启用真实原生库的完整workspace/all-targets测试，
同时捕获原日志。再精确提取Worker、Agent native_visual_motion和ONNX native_vision
各自原Cargo段落，核对测试总数、完整标记和未跳过状态，不重复运行同一专项。
Worker完整139项中的72项视觉测试独立核对名称唯一和全部成功；独立记录
实际FileCheck/local Run/监督入口与SDK回放。macOS并发2，Linux并发1。

## 最终冻结验收

macOS fmt/check/clippy（零警告）/test全部通过，完整并发2；Linux locked/offline
完整check/test和原生执行通过，并发1。两端各1,679项/37组，零失败、零ignored。
从各自原完整日志严格提取Worker 139项（含唯一72项视觉测试）、Agent原生
26项和ONNX视觉16项，76个完整行为标记各出现一次。Worker段耗时macOS
240.92秒、Linux 355.48秒，不把这个完整139项耗时称为单独72项专项耗时。

原Mac驱动全部Rust命令、生成/12 crate元数据检查、实际入口与SDK命令均退出0；
随后日志提取用未包含可执行文件目录的header匹配表达式失败。未重新运行已
通过的测试，使用修正提取器读取原完整日志并严格核对139/26/16项与72个视觉
名称。恢复日志 /tmp/kinetra-source-boundary-qualified-mac-recovery.log，恢复器
/tmp/kinetra-source-boundary-recover-mac.py；原驱动失败traceback保留。537个输入
另在已确认仍活跃的Mac完整测试期间冻结保存，恢复时再次逐项核对不变；不
宣称这份持久化Mac清单早于完整测试启动。Linux清单正常在运行前后逐项核对。
两端最终537个指纹与当前源树完全一致，只变更vision_tests.rs一个既有源文件。

独立验收器还发现串行nocapture会把行为输出插在测试名与裸ok之间，旧连续
`... ok`查询误报缺失；按原Cargo测试段的明确通过状态解析后核验成功，不
修改原日志、不从行为标记推断测试通过。原失败日志
/tmp/kinetra-source-boundary-verification-first-parser-failure.log保留。独立验收器
/tmp/kinetra-verify-source-boundary.py成功；报告
/tmp/kinetra-source-boundary-qualified-verification.json，最终日志
/tmp/kinetra-source-boundary-qualified-verification.log。

实际监督入口均Verified、stationary、完整stream/最终精确ACK、Clean/reaped。
macOS generation `abaf99da520086358b3f5c16c0123d88`、物理事件2323；Linux
`72a106887306c5626a0a60dc08977608`、物理事件2413。独立SDK原World 3项、calibration
1项和全部物理流Completed/Verified；scope仍world-calibration-physical，
model_deployment=not_evaluated。原FileCheck/local Run兼容、目录不覆盖、错误
输入/模型拒绝亦通过独立核验。完整日志为
/tmp/kinetra-source-boundary-qualified-final-*.log 和
/tmp/kinetra-source-boundary-qualified-linux-*.log，原日志未重写为推导结果。

专属Linux容器只读挂载、断网、独立IPC，固定原ARM64镜像和原生库；容器
`a44bd6fa4bff6bdcc03c7336a8acee231b3c9929ff6a39c51d3518ace57e7eda` 已停止、删除
并独立确认不存在。原SDK/录制证据和开发失败日志保留。

完整愿景goal继续active，工程总体估计约63%。真实相机/硬件验收、硬件故障
安全路径、其他未证明失败组合、认证及独立依赖提案保持原状态。
