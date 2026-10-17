# 0.11 第五十四检查点：显式原子到期清除

完整愿景未完成。本轮补齐已认可 Memory 保留策略中的到期正文清除。查询排除过期条目与实际持久清除正文是不同事实；新操作由普通可信操作者入口执行，模型没有写入工具，本地控制不等待维护。

## 规则

MemoryIndex::expire 接受显式可信 realtime 时间，对最多 256 条记录做有界全批检查。过期边界为 now≥原 expires；每条先准备原 revision+1 墓碑与下一 generation。缺时间、非 realtime、不同 epoch、早于任一原 retention anchor、记录或 generation 溢出，均在修改之前拒绝整个批次。后续才一次移除过期正文、加入墓碑并更新 generation。未过期条目、已有墓碑、原创建、retention 与来源引用保持逐字段相同。

墓碑保留身份，不回收身份名额；清除 256 条仍留下 256 个墓碑，不允许借到期复活旧 ID，也不宣称解决无限长期容量。原 Episode、Task、Knowledge 来源文件及已交付查询不被此操作删除。来源 GC、身份代际/长期容量策略仍需独立实现和验收。

## 可信入口

```text
--memory-expire ABS_REPOSITORY PRINCIPAL32 ROBOT32 EXPECTED_GENERATION
```

仅 open 既有 canonical/private 仓库，不因缺失、损坏、权限或范围错误而创建空替代。显式 scope、expected generation、原 sole-writer lock、当前完整 archive 与原子发布/同步契约继续生效。时间取自本地 realtime epoch 1，不接受命令行伪造 now；发布前再次确认未回拨和仓库未变。零过期条目返回 committed=false，准确保留原 generation/SHA，不重写仓库。提交后的结果须冷重开相等，回执记录因果 ID、检查时间、前后 generation/SHA、清除/保留数量和无权限/无新执行。

没有新 crate、依赖或依赖边、实时协议字段。新增普通文件仅位于已认可 Worker 模块/fixture 中。来源清理不在本次操作范围内。

## 行为验收范围

领域行为覆盖三类记录的批量到期、未过期原文/时间/来源不变、已有墓碑、准确边界、冷重开与防复活、零变更、整批时钟拒绝、后续 revision 溢出时无部分前缀、256 满容量及墓碑名额不释放。

实际 Worker/独立操作者进程覆盖已纠错 Knowledge revision 2 在真实有限保留期前交付 Memory/Context，实际到期后原子清除正文、墓碑 revision 3、旧 Context 撤回、空查询、来源文件字节不变、幂等重试及相同 ID 插入拒绝。另检验旧 generation、异用户/机器人、活跃写者、损坏仓库和未来 anchor 导致的回拨不确定，均拒绝且旧仓库/来源不变。陈述是合成 fixture，provider=none，无运动或新 API。

最终冻结源码七阶段全部通过：Worker/Supervisor 构建、archive example 构建、协议生成一致性、fmt、workspace check、Clippy -D warnings、workspace 全目标测试。2,275 tests / 58 groups，零失败与 ignored；13 crate 架构检查通过。775 个编译输入、1,202 个全冻结输入，相对第五十二检查点为七个既有编译文件修改、两个普通实现/fixture 文件新增，无依赖、crate 或协议边变化。

16 个独立重放/核验脚本全部通过。新增到期核验独立检查 94 份原文件：原 generation 3→4、Knowledge revision 2→墓碑 3、原五秒有限 retention、原 creation 和两份完整来源、到期回执前后 archive SHA、已交付 Memory query、旧 Context 撤回和删除后的空查询。原 first/second/reader 三个完整 Worker 记录分别只读重放成功，均无物理 children、不构造目标成功。实际冷重开的到期操作准确返回 committed=false、generation/SHA 不变；全部原文件 SHA 不变。

第五十三检查点两个真实 DeepSeek Knowledge 任务用本轮构建再次完成四条原 model/Memory/Context/planning/physical 重放；六项原查询缺失/替换/异 robot 验收拒绝仍通过。原八/十次调用、六动作和预算保持，不重新调用模型。第五十一检查点真实进度任务和更早失败/兼容记录也已串行核验；原严格拒绝没有弱化。

验收目录：`tmp/memory-expiration-qualification-2026-10-15/`。`qualification.json`、`expiration-verification.json`、`knowledge-real-model-verification.json`、`independent-verification.json` 与最终 `checkpoint-summary.json` 记录准确范围。编译输入和三个核验二进制的 SHA 在收尾重新确认一致。本轮零新 API、无新真实模型任务；新行为的仿真 fixture 无运动。

本次补齐显式到期正文清除，不代表来源 GC、身份容量再利用、自动知识更新、学习创造、真实感知或硬件完成。完整愿景继续 active。
