# 视觉模型部署与原始物理记录联合回放

2026-10-04。在已认可的视觉方案及既有Agent归档读取职责中实现，未新增crate、
模块、依赖或设备接口。保留默认三流模式的model_deployment=not_evaluated。

## 校验范围

公开VisualDeploymentExpectation由独立可信部署Episode和协调资源构成，
VisualEpisodeTrust::replay_with_deployment先完成原三流因果校验，再检查部署
generation/model/resource及独立Episode、恰好成功initial-load/unload两条回执，
最终没有活动或回滚版本。所有物理WorldVisualPublicationBound必须与原
VisualAttemptArchive的原始请求、完整投影、原生完成时间、artifact和字段一致。
原推理区间交给已有ModelDeploymentHistory活动版本校验；物理SkillInvoked
必须在实际卸载完成后。错误是具名类型，保留底层原因。

示例增加成对的--deployment/--attempt选项。有限worker身份为独立已核对的
Episode 0xfb12、资源0xfb10/generation1/capacity1，绝不从待验证流反推预期。
流必须通过完整footer验证后才能成为journal；原三流失败发生在部署文件读取
之前，所有联合校验完成后才读取可选输出元数据。成功报告
model_deployment=verified_original_interval。升级/回滚不属于这一有限worker契约。

原始推理时间与原始候选不会重建或续期。回放不运行模型/设备，不检查原始输出
文件hash、不证明live health或存储真实性；已有原始输入/输出及原生重放保持
各自范围。没有放宽权限、来源期限、停止许可、严格父端回执或最终ACK。

## 行为验证

新增实际原生推理/sole Sim owner测试：原模型先卸载，物理任务实际到达并停止，
重开原三流、原部署流和原推理结果，经独立SDK executable联合校验。
被拒绝的原始attempt、缺失部署流和截断footer均失败。没有新增Worker到Agent
依赖；通过现有独立SDK示例验证公开读取行为。

开发阶段先修正事件名称为实际SkillInvoked，测试改用fixture独立trust文件，
并修正严格Clippy的闭包语句分号。开发失败日志保留于/tmp，不能作为最终资格。

最终双平台串行（各RUST_TEST_THREADS=1）完整资格各1685项/37组，零失败和
ignored；Worker142项含75项视觉测试、79个原生场景标记各出现一次，Agent原生
26项和ONNX原生16项通过。macOS完成fmt/check/严格Clippy/test全部workspace/
all-targets；Linux固定ARM64镜像完成check及全部同范围测试。固定protoc35.1
生成与12crate依赖元数据校验通过。Worker组macOS380.70秒、Linux521.06秒。

作业前后538项源指纹与当前源树逐项一致；相对已验证模型生命周期基线仅
Agent frame.rs/lib.rs/episode_archive示例和Worker既有vision_tests.rs四处变化。
最终作业/tmp/kinetra-deployed-replay-qualified-{mac,linux}.py；日志
/tmp/kinetra-deployed-replay-qualified-{final,linux}-*.log；独立核验器
/tmp/kinetra-verify-deployed-replay.py返回0，报告
/tmp/kinetra-deployed-replay-qualified-verification.json。

两端原FileCheck、local Run、supervisor执行和默认三流SDK兼容性通过。
实际supervisor均Verified/stationary、完整事件流/精确最终ACK、Clean/reaped；
显式部署SDK均Completed/Verified、world3/calibration1，报告
model_deployment=verified_original_interval。macOS generation
3eee1ecb28ae397cf8cf8c42843485c2、物理2341项；Linux generation
dd6ca2cc1e85b36eeaeddba7d8d70ef4、物理2584项。

独立SDK另外读取前次已保留的受管理模型记录，七例包括成功、外来generation
部署流、外来attempt、缺失attempt、截断footer、损坏历史、不成对参数。
均得到预期结果，原录制指纹不变；这组属于当前SDK对独立保留历史的检查，
不替代两端新启动的端到端验证。报告
/tmp/kinetra-deployed-replay-development-sdk-refusals.json。

本次第一次macOS完整测试使用两个测试线程，既有
native_visual_worker_session_supervises_entity_success_and_truthful_failure
在case0读取结果遇到Protocol(Io(UnexpectedEof))，整组141通过/1失败。
失败日志保留在/tmp/kinetra-deployed-replay-concurrent-failed-final-test.log，
不能被最终串行通过覆盖。单独串行复核和最终完整串行资格通过，但未定位
并发根因，未声称修复；并发稳定性仍是开放问题，没有放宽成功证据或停止断言。

Linux固定镜像/原ONNX Runtime1.23.2、只读挂载、断网和独立IPC。专属容器
0dc662d33c9dd7563ca1a7c9fb3818199caa6b1a504d5d9b5e92949b7217ed20
已停止、删除并独立确认不存在。原始日志与录制保留。
完整愿景仍active，整体工程估计约63%；真实相机/硬件与现场安全资格仍未完成。
