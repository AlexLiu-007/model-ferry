# mf-proto

ModelFerry 多协议翻译纯库（REQ-041）：无 IO / 网络 / 时钟 / 随机；依赖仅 `serde`、`serde_json`、`thiserror`。网关（`gateway/`）复用它完成三入口协议与三上游协议之间的解析、翻译、流式事件转换与错误格式化。

## 模块

| 模块 | 职责 |
|---|---|
| `ir` | 统一 IR：`ChatRequest`（system/messages/tools/tool_choice/采样/max_tokens/stop/stream/thinking/extra）、`Message`/`Role`、`ContentBlock`（Text/Image/ToolUse/ToolResult/Thinking）、`Tool`/`ToolChoice`/`ThinkingConfig`、`ChatResponse`（content/finish_reason/`usage_raw`）、`StreamEvent`（MessageStart/ContentDelta/ThinkingDelta/ToolCallDelta/Usage/MessageStop/Error）、`FinishReason`、usage 映射与合并辅助 |
| `error` | `ProtoError`（InvalidRequest / MissingField / UnsupportedCapability / UnknownProtocol / InvalidResponse / InvalidEvent）与可渲染的 `ProtocolError { http_status, code, error_type, message, param }` |
| `capabilities` | 三协议能力声明 `Capabilities`、请求特性 `required_features` 与入口×上游能力交集校验 `check_request`（不满足返回 `unsupported_capability`，供路由能力选择）；canonical `build_request_with_report` 按目标协议白名单构造请求，不能映射的字段丢弃并通过 `BuiltRequest::dropped_fields` 上报；passthrough 不经过构建器，保持原样 |
| `entry::{openai_chat,openai_responses,anthropic_messages}` | 入口适配器：`parse_request(Value) -> ChatRequest`、`render_response(&ChatResponse) -> Value`、`render_error(&ProtocolError) -> (u16, Value)`、有状态 `StreamEncoder`（实现 `SseEncoder`） |
| `upstream::{openai_chat,openai_responses,anthropic_messages}` | 上游适配器：`build_request(&ChatRequest, upstream_model, stream) -> Value`、`parse_response(Value) -> ChatResponse`（原始 `usage_raw` 捕获）、有状态 `Decoder`（实现 `StreamDecoder`）、`map_error(status, body)`、`endpoint_suffix(protocol)` |

协议常量：`OPENAI_CHAT = "openai_chat"`、`OPENAI_RESPONSES = "openai_responses"`、`ANTHROPIC_MESSAGES = "anthropic_messages"`；`IMPLEMENTED_PROTOCOLS` 列出三者。

## 映射规则（MVP）

| 概念 | OpenAI Chat | OpenAI Responses | Anthropic Messages |
|---|---|---|---|
| system | `messages[role=system]`（无缓存断点以 `\n\n` 合并；带 `prompt_cache_breakpoint` 时输出 content parts） | `instructions`（无缓存断点）；system 块带 `prompt_cache_breakpoint` 时输出到 input 头部 `developer` 消息（GPT-6.2 起 `instructions` 不参与缓存前缀） | 顶层 `system`（字符串或 text 块数组，保留块边界与 `cache_control`） |
| max tokens | `max_completion_tokens` / `max_tokens`（上游按档位输出：gpt-5/gpt-6/o1/o3/o4 用 `max_completion_tokens`，其余用 `max_tokens`） | `max_output_tokens` | `max_tokens`（上游缺省 1024） |
| metadata | 仅 `store=true` 时下发 `metadata`；未显式开启存储时丢弃，避免上游 400 且不隐式开启存储 | `metadata` 与 `store` 联动：未显式关闭时显式下发 `store=true` + `metadata`；`store=false` 时保留 `store=false` 并丢弃 `metadata` | 顶层 `metadata`（保留对象） |
| store | 顶层 `store`（保留布尔值） | 顶层 `store`（保留布尔值；带 `metadata` 且未显式设置时显式补 `true`） | 无对应字段（忽略） |
| stop | `stop`（gpt-5/gpt-6/o1/o3/o4 Chat 上游不支持该参数，canonical 转换时丢弃并记录 `dropped_fields`；其余模型透传） | 不支持（canonical 转换时丢弃并记录 `dropped_fields`） | `stop_sequences` |
| tools | `tools[{type:function,function:{name,description,parameters,strict}}]` | `tools[{type:function,name,description,parameters,strict}]` | `tools[{name,description,input_schema,strict}]` |
| tool_choice | `auto`/`none`/`required`/`{type:function,function:{name}}`，顶层 `parallel_tool_calls` | `auto`/`none`/`required`/`{type:function,name}`，顶层 `parallel_tool_calls` | `{type:auto/none/any/tool,name?,disable_parallel_tool_use?}` |
| thinking | `reasoning_effort` | `reasoning.effort` | `thinking:{type:enabled,budget_tokens}` / `adaptive` / `disabled`；`output_config.effort` 归一为 effort |
| structured output | `response_format`（text/json_object/json_schema） | `text.format`（text/json_object/json_schema） | `output_config.format`（json_schema；`json_object` 无等价物时 canonical 丢弃并记录 `dropped_fields`） |
| service tier | `service_tier`（auto/default/flex/priority） | `service_tier`（auto/default/flex/priority） | `service_tier`（auto/standard_only；flex/priority 无等价物时 canonical 丢弃并记录 `dropped_fields`） |
| top_k | 不支持（canonical 丢弃并记录 `dropped_fields`） | 不支持（canonical 丢弃并记录 `dropped_fields`） | `top_k` |
| prompt cache | `prompt_cache_options`（root）/ `prompt_cache_breakpoint`（text/image content part）/ `prompt_cache_key` | `prompt_cache_options`（root）/ `prompt_cache_breakpoint`（input_text/input_image part）/ `prompt_cache_key` | `cache_control:{type:ephemeral,ttl?}`（system/text/image/tool 块；`system` 用数组保留块边界） |
| 响应内容 | `choices[0].message.content` + `reasoning_content` + `tool_calls` | `output[]`（message/reasoning/function_call）+ `output_text` | `content[]`（text/thinking/tool_use） |
| 流式 SSE | `choices[].delta` + 末尾 `data: [DONE]` | `response.created` / `response.in_progress` / `output_text.delta` / `function_call_arguments.delta` / `output_item.done` / `response.completed`（或 `response.incomplete`） | `message_start` / `content_block_start` / `content_block_delta` / `content_block_stop` / `message_delta` / `message_stop` |
| 错误体 | `{error:{message,type,param,code}}` | `{error:{message,type,param,code}}` | `{type:"error",error:{type,message}}` |

- 思考档位映射（ADR-008 §2.2.2）区分「入口请求归一」与「模型最终档位下发」：入口适配器（Chat `reasoning_effort` / Responses `reasoning.effort`）解析时用 `normalize_effort` 固定映射 `minimal→low`、`low→low`、`medium→high`、`high→high`、`xhigh→high`、`max→max`、`ultra→max`（未知回退 `high`）；`ThinkingConfig::effective_effort` 对最终所选档位保留五档 `low/medium/high/xhigh/max`（仅 minimal→low、ultra→max、未知→high），Chat/Responses 上游原样下发 `reasoning_effort`/`reasoning.effort`，Anthropic 上游 `effort_to_budget` 换算 `low=1024`、`medium=2048`、`high=4096`、`xhigh=8192`、`max=16384`；`budget_to_effort` 仅用于入口 Anthropic budget 的请求归一语义（`≤1024→low`、`≤4096→high`、`>4096→max`）；`thinking.enabled=false` 不下发思考参数。
- Anthropic Messages 上游 `build_request` 保证 `thinking.budget_tokens >= 1024` 且严格小于 `max_tokens`：显式 `max_tokens <= 1024` 时省略 `thinking` 字段（保留 `max_tokens`，不报错）；显式 `max_tokens > 1024` 且预算 ≥ `max_tokens` 时钳制 `budget_tokens = max_tokens - 1`；未显式提供 `max_tokens` 时默认 `32000`（预算更大时取 `budget + 1024`），与 CLIProxyAPI 的 Claude 缺省上限对齐；`upstream::default_max_tokens_for_protocol` 供网关预留估算复用。思考实际启用时按 Anthropic 约束清理并记录 `dropped_fields`：省略 `temperature`、超出 `[0.95, 1.0]` 的 `top_p` 与 `top_k`；`tool_choice` 为强制工具（`required→any` 或指定工具）时丢弃 `tool_choice` 并记录（`check_request` 仍同步判定该冲突供路由能力选择；`max_tokens <= 1024` 致 thinking 被省略时不视为冲突）。
- 工具参数保持原始 JSON（字符串无法解析时保留原字符串），`tool_result`/`function_call_output` 映射为 IR `ToolResult` 并在上游按消息角色重排（Chat `role=tool`、Responses `function_call_output` item、Anthropic user `tool_result` 块并合并相邻同角色消息）。Anthropic Messages 入口解析会将 `role:"user"` 中的 `tool_result` 拆分为独立 `Role::Tool` 消息（其余内容保留 user、保持顺序且不产生空 user 消息）；OpenAI Chat 上游构造对任意消息中的 `ToolResult` 也防御性拆分输出 `role:"tool"`（保持顺序、不产生空 user 消息）。
- 工具结果媒体：IR `ToolResult.media` 支持 Image 与 File（data URL）。Anthropic 入口解析 `tool_result.content[]` 的 image/document(base64/text)；Responses 入口解析 `function_call_output.output[]` 的 input_image/input_file/refusal；Chat 入口解析 `role:"tool"` content[] 的 image_url。上游映射：Anthropic 原生输出 `tool_result.content[]`（text/image/document）；Responses 原生输出 `function_call_output.output[]`（input_text/input_image/input_file）；Chat 无内联媒体能力，tool message 文本为空时写占位符，媒体按 CLIProxyAPI 方式中继到 tool 消息组之后的 user 消息（notice + image_url/file parts）。
- Anthropic 上游历史修复（对应 CLIProxyAPI `repairClaudeToolPairing`）：tool_use 后紧跟 user 且缺失匹配 tool_result 时自动在 user 开头补 `is_error:true` 的合成结果；孤儿 tool_result 降级为 text；user 内 tool_result 前置于其他块；空消息或首条非 user（如 assistant prefill/system-only）时补 user 占位。
- Responses namespace / custom 工具（Codex CLI）：入口接受顶层 `tools[]` 与 `input[]` 的 `additional_tools` 声明中的 `namespace`（成员支持 `function`/`custom`，拒绝嵌套 namespace/服务端工具混入），按 CLIProxyAPI 规则将成员投影为 `<namespace>__<member>` 扁平函数工具（`mcp__` 前缀成员不重复加前缀），namespace description 前缀拼入成员 description；`custom` 成员投影为单 `input:string` 参数的 function 工具并保留原始类型/namespace/成员名供响应恢复。`function_call`/`custom_tool_call` 历史带 `namespace` 时归一为投影名，输出 `function_call_output`/`custom_tool_call_output` 同样支持媒体；`tool_choice` 支持 `type=function|custom` 的 `namespace`/nested namespace 并解析到投影名。Responses 非流式渲染与流式编码器持有请求工具表：投影函数调用恢复 `name=成员名` + `namespace` 字段；投影 custom 调用恢复 `custom_tool_call` item（`input` 解出 `{"input":...}`，流式输出 `custom_tool_call_input.delta/done`，不发 `function_call_arguments`）。`web_search`/`tool_search` 等服务端工具声明在 passthrough 路径原样保留，canonical 路径记录为 `unsupported_tools` 并在构建目标请求时丢弃、记入 `dropped_fields`。
- 思考签名与 redacted blocks：IR 支持 `ContentBlock::RedactedThinking` 与 `Thinking.signature`、`StreamEvent::ThinkingSignatureDelta` / `RedactedThinking`；Anthropic 入口/上游/流式均保留 `signature`、`signature_delta`、`redacted_thinking`；Responses 通过 reasoning item `encrypted_content` 携带 `claude-thinking-signature:<sig>` / `claude-redacted-thinking:<data>` 并在入口解析与上游响应/流解码时还原（避免污染 OpenAI 原生 encrypted_content）；Chat 仅在 reasoning_content 层承载文本，不泄露 redacted 数据。Anthropic 工具定义 `type` 仅接受缺省或 `custom`，`web_search_*` 等服务端工具显式 `unsupported_capability`。
- Claude CLI / 新版 Anthropic Messages 兼容：入口支持 `messages[].role="system"`（按原顺序保留为 `Role::System` 消息和 `cache_control`；Responses 上游输出 `developer` 输入消息，Chat/Anthropic 上游输出 `system` 消息）；支持 `messages[].output_config.effort` 覆盖推理档位、顶层 `output_config.format` 结构化输出、`service_tier`、`top_k`、`metadata`；`metadata` 到 OpenAI 上游受 `store` 约束（Responses 上游自动显式 `store=true` 并携带；Chat 上游未开启 `store` 时丢弃并记录 `metadata`，避免 `The 'metadata' parameter is only allowed when 'store' is enabled` 400 且不静默开启存储），到 Anthropic 上游原样保留；`context_management` 与 `safeguards` 为 Anthropic/Claude CLI 上下文与安全提示字段，透传保留，跨到 OpenAI 上游时忽略（无对应能力）。结构化输出 `json_schema` 在 Chat `response_format`（嵌套）↔ Responses `text.format`（扁平）↔ Anthropic `output_config.format` 间互转；`json_object` 跨 Anthropic 时丢弃并记录 `response_format`。
- 工具字段：`strict` 在三种协议工具定义间透传；Anthropic `tool_choice.disable_parallel_tool_use` ↔ OpenAI `parallel_tool_calls`；`service_tier` 在 Anthropic `auto/standard_only` 与 OpenAI `auto/default/flex/priority` 间映射（`flex/priority` 跨 Anthropic 时 canonical 丢弃并记录 `dropped_fields`）；`top_k` 仅 Anthropic 支持，跨 OpenAI 时 canonical 丢弃并记录 `dropped_fields`。
- OpenAI Chat 流式上游请求在 `stream=true` 时自动注入 `stream_options: {"include_usage": true}`；入口 `stream_options` 作为独立 IR 字段保留原字段并补齐 `include_usage=true`；翻译到 Responses/Anthropic 上游时忽略该 Chat 专属选项，不再作为未知字段拒绝。
- canonical 上游 `build_request_with_report` 按参考项目 CLIProxyAPI 的白名单转换策略丢弃目标协议不支持的字段并返回 `BuiltRequest { body, dropped_fields }`（`build_request` 为其兼容薄封装）：`request.extra` 每个 key、`stop`（Responses 或不支持 stop 的 Chat 模型）、`top_k`（Chat/Responses）、`metadata`（Chat 未开启 store / Responses 显式 store=false）、`store`（Anthropic）、`service_tier`（Anthropic 不支持档位）、`response_format`（Anthropic json_object）、`unsupported_tools`（如 Responses hosted 工具 `tools[].type=web_search`）均记录后丢弃，不再返回 `unsupported_capability`；请求解析层结构与媒体非法仍显式报错。passthrough 路径不调用构建器，保持原样不改写/不丢弃。Responses 入口 `store`（bool）解析并保留到 IR（OpenAI 上游按 store/metadata 规则下发；Anthropic 上游忽略并记录 `store`），`include`（string[]）、`text.verbosity`（low/medium/high）做语法校验后忽略（Codex CLI 常用）；Chat 入口同样接受 `store`（bool）并在 canonical 翻译时保留；其他顶层未知字段进入 `extra` 并在 canonical 丢弃记录。Chat 入口 `role:"function"` 与 assistant `function_call` 遗留字段、`stream_options` 非对象在入口解析阶段显式报错；Responses 入口连续 `message/function_call/reasoning` assistant items 合并为同一 assistant 轮次（Chat/Anthropic 上游并行工具调用保持单条 assistant 消息）；Responses 上游按 blocks 原始顺序输出 `message`/`reasoning`/`function_call`/`function_call_output`（assistant 文本先于同轮 `function_call`，避免历史重排）。
- 图片：Chat `image_url` ↔ Responses `input_image` ↔ Anthropic `image.source`（data URL 拆为 base64 source，http(s) 使用 url source）。
- 缓存断点：Anthropic `cache_control` ↔ OpenAI `prompt_cache_breakpoint:{mode:"explicit",ttl?}`（TTL `5m↔30m`、`1h↔12h`）；Anthropic 入口存在可映射断点时合成 `prompt_cache_options:{"mode":"explicit"}`；OpenAI `prompt_cache_options`/`prompt_cache_key` 在两种 OpenAI 协议间原样保留，`prompt_cache_options.ttl` 作为 Anthropic `cache_control.ttl` 缺省来源；Anthropic 入口的 `system[]` 带缓存断点时不走 Responses `instructions`，而是作为 `input` 首条 `developer` 消息的 `input_text` 块，保证断点进入缓存前缀；IR `Tool.cache_control` 在 Responses/Chat 上游输出为工具级 `prompt_cache_breakpoint`（Chat 入口同时接受工具级或 `function.prompt_cache_breakpoint`）。

## usage 原始捕获与流式合并

- 上游适配器解析响应/流式事件时**原样保留**上游 `usage` JSON（不裁剪自定义字段）：
  - `ChatResponse.usage_raw` 非流式直接保留上游 `usage`；
  - `StreamEvent::Usage(Value)` 在流式每个携带 usage 的事件上原样产出（如 Anthropic `message_start` 的输入 usage 与 `message_delta` 的输出 usage）；
  - `ir::merge_usage_docs` 提供 last-non-null 递归合并，供调用方（网关）汇总流式原始 usage 用于计费。
- `ir::map_usage_for(entry_protocol, raw)` 仅用于把上游原始 usage 映射为入口响应中的展示字段（chat `prompt_tokens/completion_tokens/total_tokens`、responses `input_tokens/output_tokens/total_tokens`、anthropic `input_tokens/output_tokens` 及缓存字段）；计费始终使用原始 usage + 上游协议模板。跨协议语义：OpenAI 的 `input_tokens/prompt_tokens` 含缓存读写，映射到 Anthropic 时 `input_tokens = prompt − cached_tokens − cache_write_tokens`，并输出 `cache_read_input_tokens`/`cache_creation_input_tokens`（始终存在，缺省 0）；Anthropic 上游映射到 OpenAI 时 `input_tokens/prompt_tokens = input_tokens + cache_read + cache_creation`，并回填 `input_tokens_details`/`prompt_tokens_details` 的 `cached_tokens`/`cache_write_tokens`；OpenAI Chat ↔ Responses 互相回退读取 `prompt_tokens_details`/`input_tokens_details` 与 `completion_tokens_details`/`output_tokens_details`；推理 token 在 `output_tokens_details.thinking_tokens` ↔ `reasoning_tokens` 间映射；`service_tier` 原样保留。Anthropic 流式编码器合并流式 `Usage` 事件后在 `message_delta` 输出完整映射（含缓存与推理明细）。

## 流式编码器约定

- `SseEncoder::encode(StreamEvent)` 对增量事件立即输出入口协议 SSE 帧（不整包缓冲）；`MessageStart` 首个事件产生协议起始帧（Chat role chunk / Responses `response.created` / Anthropic `message_start`）。
- `MessageStop` 仅记录结束原因，**终止帧在 `SseEncoder::finish()` 输出**（Chat 最终 chunk + usage chunk + `[DONE]`；Responses done 事件 + `response.completed`，`FinishReason::Length`/`ContentFilter` 输出 `response.incomplete` 与 `incomplete_details.reason=max_output_tokens|content_filter`；Anthropic `content_block_stop` + `message_delta`（含 usage）+ `message_stop`）。这样上游 usage 晚于 `finish_reason` 到达（OpenAI Chat 常见）或分片到达（Anthropic）时仍能完整带入 usage。Responses 入口流式同时输出 `response.in_progress`、reasoning summary part 事件，多 reasoning items 各自独立输出并携带 encrypted_content 签名/redacted 载体；Responses 上游解码支持 `output_item.done`/`function_call_arguments.done`/`output_text.done`/reasoning done 兜底、`refusal.delta`、多工具完成响应 index 递增、`response.incomplete` 的 `content_filter` 原因，以及 reasoning encrypted_content 签名/redacted 载体还原。
- `StreamEvent::Error` 输出入口协议流式错误帧并终止编码器；Responses 入口先以 `incomplete` 状态闭合已打开 item（`output_item.done`），再输出 `event: error` 与 `event: response.failed`（response.status=failed、error 对象、部分 output、usage）。
- `SseEncoder`/`StreamDecoder` 均要求 `Send`，可跨 `tokio::spawn` 流式任务使用。

## 能力与错误

- 入口/上游能力：`openai_chat`、`anthropic_messages` 全支持；`openai_responses` 不支持 `stop`、Chat/Responses 不支持 `top_k`。`check_request(&ChatRequest, entry, upstream)` 对请求实际使用的特性（stream/tools/image/thinking/system/max_tokens/stop/top_k）做交集校验，不满足返回 `ProtoError::UnsupportedCapability { field, protocol }`，供网关路由能力选择使用；canonical 上游构建阶段不再以该错误中断请求，而是按目标协议丢弃不支持字段并记录 `dropped_fields`。
- `ProtoError::InvalidResponse/InvalidEvent` 映射为 502 `upstream_error`；`MissingField` 映射 400 并带 `param`。
- 上游错误 `upstream::map_error(protocol, status, body)` 按协议提取 code/type/message/param，HTTP 状态原样保留。

## 测试

```bash
cargo test -p mf-proto
```

- `tests/matrix.rs` 覆盖：
- 新增回归：Chat `stream_options` 跨协议忽略、Responses assistant item 顺序与并行工具聚合、Responses 上游 done-only/无 delta 多工具/内容过滤流式兜底、Responses 入口 Length/ContentFilter `response.incomplete` 与 `response.failed` 闭合、Chat 工具图片/Responses 工具输出图片/非法 legacy 字段/Anthropic 服务端工具 fail-closed、Responses 工具缓存断点与 Chat 工具缓存断点透传、工具结果媒体三协议中继、Anthropic 历史 tool 配对修复、思考 signature/redacted/encrypted_content 往返与流式载体；
- 跨协议 usage 映射（缓存读写、推理 token、输入总数语义）与缓存断点/options/key 在 Anthropic ↔ OpenAI Chat/Responses 间的往返；
- 入口解析等价 IR（三协议 fixture：system/工具调用/工具结果/max_tokens/stop/thinking）；
- 上游请求构造映射（system/tools/tool_choice/max_tokens/stop/thinking/stream；Responses `stop` 丢弃并记录 `dropped_fields`；Chat 流式 `stream_options.include_usage`、入口 effort/budget 归一与模型最终五档档位（medium/xhigh）下发、`extra` 字段丢弃并记录 `dropped_fields`、Anthropic `thinking.budget_tokens < max_tokens` 约束）；
- 3×3 请求侧矩阵：三入口解析 → 三上游 `build_request`（含工具调用/工具结果、system、max_tokens、stop），锁定 Anthropic `tool_result` 拆分与 Chat `role:"tool"` 输出；
- 3×3 非流式响应矩阵：原始 usage 捕获（自定义字段保留）+ 按入口协议渲染（chat/responses/anthropic 形状、finish_reason、usage 字段）；
- 3×3 流式矩阵：上游 SSE 解码（文本/工具调用/usage/结束）→ 入口 SSE 编码（文本拼接、工具参数拼接、usage/终止事件）；
- 错误格式（OpenAI `{error}` / Anthropic `{type:"error",error}` 与状态→错误类型）、上游错误映射、请求错误显式化、thinking 往返、Anthropic `max_tokens` 默认值。
