# 0.8 GPT 加密续接兼容

日期：2026-10-07。检查实际锁定的 Runifold 0.10.1 源码发现：OpenAI Responses 的 reasoning 输出项被解码为 ProviderOpaque/input_item；既有 Kinetra 模型桥接只接受 Text、ToolCall 和无明文的规范化 Reasoning，因此实际 GPT 返回加密续接项时会在第一轮接受阶段失败。使用实际 SDK 解码器和编码器的受控回归先复现 InvalidResponse，再实现兼容。

既有模型适配器内增加私有续接校验：仅接受与模型供应商一致的 openai/input_item/reasoning，要求原身份、非空有界 encrypted_content、空 summary，content 仅可缺省/null/空数组，status 仅可缺省/null/completed。未知字段、明文、缺失加密内容、未完成状态、错误命名空间或逃逸类型拒绝；不支持的 reasoning 数据在记录前拒绝。其他原生供应商工具不获得权限。完整历史、预算、消息及导航 ActionBinding 使用同一校验，原加密项不转换、不解密、不篡改。

依据官方 [Reasoning models](https://developers.openai.com/api/docs/guides/reasoning) 与 [Responses input items](https://developers.openai.com/api/reference/resources/responses/subresources/input_items/methods/list)。连续工具调用需要保持最近用户输入以来的完整 reasoning/function-call/result 序列。先前试验的“直接保留最近 4 轮”不满足该要求，已撤回；自己的试验源码和清单保留在 `/tmp/kinetra-context-window-rejected-experiment`，不是生产验收结果。原 64 KiB 上下文、24 轮、100k 原任务预算和期限继续取严限制；超限停止，不通过丢弃必要续接、重置额度或复活旧许可来继续。近期回执窗口和独立上下文压缩尚未完成，后续需要保留压缩来源及供应商兼容证据。

五项受控测试使用实际 pinned SDK 的原生 SSE 解码器、累加器与 Responses 编码器：连续 7 轮原 reasoning/call/result 顺序和字节、完整关闭及独立原始前缀核对；导航绑定和 Worker 反馈关联仍独立，缺观察仍拒绝；11 类明文/缺失/超量/未完成/命名空间/未知字段拒绝且不落盘；其他原生工具继续拒绝；可选空字段不补写，并拒绝跨供应商续接。受控输入不是实际 GPT API 或自主任务成功证据。

私有实现与测试属于已认可的模型适配器边界，无新目录、crate、依赖、依赖方向或控制权限。

完整验收已通过：冻结 1,017 个源码与资源文件，Mac 单次全工作区 fmt、check、Clippy（-D warnings）及 test 全部退出 0；45 个测试组、1,940 项通过，0 失败、0 跳过，原有 91 个原生验证标记各出现一次。Linux 同一冻结源码的限定协议、模型、恢复场景和实际 Worker 会话范围共 15 组、316 项通过，0 失败、0 跳过；不宣称 Linux 全工作区验收。独立核对日志哈希、退出状态、新增 5 项测试及原有行为；649 个编译输入与资源仍与当前工作区一致，测试容器已移除。

证据保存在本机临时目录，重启或清理后可能丢失：

- Mac：`/tmp/kinetra-encrypted-continuation-qualification.json`；全测试日志 SHA-256 `12da0c0ba9a38fe56c64a43a5e816044bdc1c886a0f97084a4a1840fd4c1478d`。
- Linux 限定范围：`/tmp/kinetra-encrypted-continuation-linux-qualification.json`。
- 独立验证：`/tmp/kinetra-encrypted-continuation-independent-verification.json`，SHA-256 `2e0a7156766f54568ef95352d19480f4c70124aa3dcc47197e20fe105516742b`。
- 修复前 InvalidResponse 回归、首轮 Clippy 失败与撤回上下文窗口试验均保留，未改写为通过。

整体愿景保持未完成，真实模型调用、Memory、相机及实机证据仍缺。
