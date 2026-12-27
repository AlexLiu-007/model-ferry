# mf-proto

ModelFerry 多协议翻译纯库（REQ-041）：无 IO / 网络 / 时钟 / 随机；依赖仅 `serde`、`serde_json`、`thiserror`。网关（`gateway/`）复用它完成三入口协议与三上游协议之间的解析、翻译、流式事件转换与错误格式化。

## 模块

| 模块 | 职责 |
|---|---|
| `ir` | 统一 IR：`ChatRequest`（system/messages/tools/tool_choice/采样/max_tokens/stop/stream/thinking/extra）、`Message`/`Role`、`ContentBlock`（Text/Image/ToolUse/ToolResult/Thinking）、`Tool`/`ToolChoice`/`ThinkingConfig`、`ChatResponse`（content/finish_reason/`usage_raw`）、`StreamEvent`（MessageStart/ContentDelta/ThinkingDelta/ToolCallDelta/Usage/MessageStop/Error）、`FinishReason`、usage 映射与合并辅助 |
| `error` | `ProtoError`（InvalidRequest / MissingField / UnsupportedCapability / UnknownProtocol / InvalidResponse / InvalidEvent）与可渲染的 `ProtocolError { http_status, code, error_type, message, param }` |
| `capabilities` | 三协议能力声明 `Capabilities`、请求特性 `required_features` 与入口×上游能力交集校验 `check_request`（不满足返回 `unsupported_capability`，不静默丢字段） |
| `entry::{openai_chat,openai_responses,anthropic_messages}` | 入口适配器：`parse_request(Value) -> ChatRequest`、`render_response(&ChatResponse) -> Value`、`render_error(&ProtocolError) -> (u16, Value)`、有状态 `StreamEncoder`（实现 `SseEncoder`） |
| `upstream::{openai_chat,openai_responses,anthropic_messages}` | 上游适配器：`build_request(&ChatRequest, upstream_model, stream) -> Value`、`parse_response(Value) -> ChatResponse`（原始 `usage_raw` 捕获）、有状态 `Decoder`（实现 `StreamDecoder`）、`map_error(status, body)`、`endpoint_suffix(protocol)` |

协议常量：`OPENAI_CHAT = "openai_chat"`、`OPENAI_RESPONSES = "openai_responses"`、`ANTHROPIC_MESSAGES = "anthropic_messages"`；`IMPLEMENTED_PROTOCOLS` 列出三者。

## 映射规则（MVP）

| 概念 | OpenAI Chat | OpenAI Responses | Anthropic Messages |
|---|---|---|---|
| system | `messages[role=system]`（多段以 `\n\n` 合并） | `instructions`（或 input 中 system/developer 消息） | 顶层 `system`（字符串或 text 块数组） |
| max tokens | `max_completion_tokens` / `max_tokens` | `max_output_tokens` | `max_tokens`（上游缺省 1024） |
| stop | `stop` | 不支持（显式 `unsupported_capability`） | `stop_sequences` |
| tools | `tools[{type:function,function:{name,description,parameters}}]` | `tools[{type:function,name,description,parameters}]` | `tools[{name,description,input_schema}]` |
| tool_choice | `auto`/`none`/`required`/`{type:function,function:{name}}` | `auto`/`none`/`required`/`{type:function,name}` | `{type:auto/none/any/tool,name?}` |
| thinking | `reasoning_effort` | `reasoning.effort` | `thinking:{type:enabled,budget_tokens}` / `disabled` |
| 响应内容 | `choices[0].message.content` + `reasoning_content` + `tool_calls` | `output[]`（message/reasoning/function_call）+ `output_text` | `content[]`（text/thinking/tool_use） |
| 流式 SSE | `choices[].delta` + 末尾 `data: [DONE]` | `response.created` / `output_text.delta` / `function_call_arguments.delta` / `output_item.done` / `response.completed` | `message_start` / `content_block_start` / `content_block_delta` / `content_block_stop` / `message_delta` / `message_stop` |
| 错误体 | `{error:{message,type,param,code}}` | `{error:{message,type,param,code}}` | `{type:"error",error:{type,message}}` |

- 思考档位与 Anthropic 预算换算：`low=1024`、`medium=2048`、`high=4096`、`xhigh=8192`、`max=16384`；`minimal→low`、`ultra→max`；`thinking.enabled=false` 不下发思考参数。
- 工具参数保持原始 JSON（字符串无法解析时保留原字符串），`tool_result`/`function_call_output` 映射为 IR `ToolResult` 并在上游按消息角色重排（Chat `role=tool`、Responses `function_call_output` item、Anthropic user `tool_result` 块并合并相邻同角色消息）。
- 图片：Chat `image_url` ↔ Responses `input_image` ↔ Anthropic `image.source`（data URL 拆为 base64 source，http(s) 使用 url source）。

## usage 原始捕获与流式合并

- 上游适配器解析响应/流式事件时**原样保留**上游 `usage` JSON（不裁剪自定义字段）：
  - `ChatResponse.usage_raw` 非流式直接保留上游 `usage`；
  - `StreamEvent::Usage(Value)` 在流式每个携带 usage 的事件上原样产出（如 Anthropic `message_start` 的输入 usage 与 `message_delta` 的输出 usage）；
  - `ir::merge_usage_docs` 提供 last-non-null 递归合并，供调用方（网关）汇总流式原始 usage 用于计费。
- `ir::map_usage_for(entry_protocol, raw)` 仅用于把上游原始 usage 映射为入口响应中的展示字段（chat `prompt_tokens/completion_tokens/total_tokens`、responses `input_tokens/output_tokens/total_tokens`、anthropic `input_tokens/output_tokens` 及缓存字段）；计费始终使用原始 usage + 上游协议模板。

## 流式编码器约定

- `SseEncoder::encode(StreamEvent)` 对增量事件立即输出入口协议 SSE 帧（不整包缓冲）；`MessageStart` 首个事件产生协议起始帧（Chat role chunk / Responses `response.created` / Anthropic `message_start`）。
- `MessageStop` 仅记录结束原因，**终止帧在 `SseEncoder::finish()` 输出**（Chat 最终 chunk + usage chunk + `[DONE]`；Responses done 事件 + `response.completed`；Anthropic `content_block_stop` + `message_delta`（含 usage）+ `message_stop`）。这样上游 usage 晚于 `finish_reason` 到达（OpenAI Chat 常见）或分片到达（Anthropic）时仍能完整带入 usage。
- `StreamEvent::Error` 输出入口协议流式错误帧并终止编码器。
- `SseEncoder`/`StreamDecoder` 均要求 `Send`，可跨 `tokio::spawn` 流式任务使用。

## 能力与错误

- 入口/上游能力：`openai_chat`、`anthropic_messages` 全支持；`openai_responses` 不支持 `stop`。`check_request(&ChatRequest, entry, upstream)` 对请求实际使用的特性（stream/tools/image/thinking/system/max_tokens/stop）做交集校验，不满足返回 `ProtoError::UnsupportedCapability { field, protocol }`，`to_protocol_error()` 映射为 400 `code=unsupported_capability`、`param=field`。
- `ProtoError::InvalidResponse/InvalidEvent` 映射为 502 `upstream_error`；`MissingField` 映射 400 并带 `param`。
- 上游错误 `upstream::map_error(protocol, status, body)` 按协议提取 code/type/message/param，HTTP 状态原样保留。

## 测试

```bash
cargo test -p mf-proto
```

`tests/matrix.rs` 覆盖：
- 入口解析等价 IR（三协议 fixture：system/工具调用/工具结果/max_tokens/stop/thinking）；
- 上游请求构造映射（system/tools/tool_choice/max_tokens/stop/thinking/stream；Responses `stop` 显式 `unsupported_capability`）；
- 3×3 非流式响应矩阵：原始 usage 捕获（自定义字段保留）+ 按入口协议渲染（chat/responses/anthropic 形状、finish_reason、usage 字段）；
- 3×3 流式矩阵：上游 SSE 解码（文本/工具调用/usage/结束）→ 入口 SSE 编码（文本拼接、工具参数拼接、usage/终止事件）；
- 错误格式（OpenAI `{error}` / Anthropic `{type:"error",error}` 与状态→错误类型）、上游错误映射、请求错误显式化、thinking 往返、Anthropic `max_tokens` 默认值。
