//! OpenAI Chat Completions 入口适配器。

use super::{
    parse_metadata, parse_openai_response_format, parse_optional_bool, parse_optional_f64,
    parse_optional_i64, parse_prompt_cache_breakpoint, parse_prompt_cache_key,
    parse_prompt_cache_options, parse_service_tier, parse_stop_list, render_openai_error,
    SseEncoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    arguments_to_string, map_usage_for, merge_usage_docs, normalize_effort, parse_tool_arguments,
    raw_usage_is_empty, ChatRequest, ChatResponse, ContentBlock, FinishReason, Message, Role,
    StreamEvent, SystemBlock, ThinkingConfig, Tool, ToolChoice, ToolMedia, OPENAI_CHAT,
};
use serde_json::{json, Map, Value};

fn parse_content(content: Option<&Value>) -> Result<Vec<ContentBlock>, ProtoError> {
    match content {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(text)) => {
            if text.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![ContentBlock::Text {
                    text: text.clone(),
                    cache_control: None,
                }])
            }
        }
        Some(Value::Array(parts)) => {
            let mut blocks = Vec::new();
            for part in parts {
                match part {
                    Value::String(text) => {
                        if !text.is_empty() {
                            blocks.push(ContentBlock::Text {
                                text: text.clone(),
                                cache_control: None,
                            });
                        }
                    }
                    Value::Object(object) => {
                        let kind = object.get("type").and_then(Value::as_str).unwrap_or("text");
                        match kind {
                            "text" | "input_text" | "output_text" => {
                                let text = object.get("text").and_then(Value::as_str).ok_or_else(
                                    || {
                                        ProtoError::invalid_request(
                                            "content text part is missing `text`.",
                                        )
                                    },
                                )?;
                                let cache_control = parse_prompt_cache_breakpoint(
                                    object.get("prompt_cache_breakpoint"),
                                    OPENAI_CHAT,
                                )?;
                                blocks.push(ContentBlock::Text {
                                    text: text.to_owned(),
                                    cache_control,
                                });
                            }
                            "image_url" => {
                                let image = object.get("image_url");
                                let url = image
                                    .and_then(|v| {
                                        v.as_str().or_else(|| v.get("url").and_then(Value::as_str))
                                    })
                                    .ok_or_else(|| {
                                        ProtoError::invalid_request(
                                            "image_url part is missing image URL.",
                                        )
                                    })?;
                                let detail = image
                                    .and_then(|v| v.get("detail"))
                                    .and_then(Value::as_str)
                                    .map(str::to_owned);
                                let cache_control = parse_prompt_cache_breakpoint(
                                    object.get("prompt_cache_breakpoint"),
                                    OPENAI_CHAT,
                                )?;
                                blocks.push(ContentBlock::Image {
                                    url: url.to_owned(),
                                    detail,
                                    cache_control,
                                });
                            }
                            other => {
                                return Err(ProtoError::unsupported_capability(
                                    format!("messages[].content[].type={other}"),
                                    OPENAI_CHAT,
                                ));
                            }
                        }
                    }
                    _ => {
                        return Err(ProtoError::invalid_request(
                            "messages[].content parts must be strings or objects.",
                        ));
                    }
                }
            }
            Ok(blocks)
        }
        Some(_) => Err(ProtoError::invalid_request(
            "messages[].content must be a string or an array.",
        )),
    }
}

fn parse_tools(object: &Map<String, Value>) -> Result<Vec<Tool>, ProtoError> {
    let Some(value) = object.get("tools") else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    let items = value
        .as_array()
        .ok_or_else(|| ProtoError::invalid_request("tools must be an array."))?;
    let mut tools = Vec::with_capacity(items.len());
    for item in items {
        let tool = item
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("tools[] must be objects."))?;
        let kind = tool
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("function");
        if kind != "function" {
            return Err(ProtoError::unsupported_capability(
                format!("tools[].type={kind}"),
                OPENAI_CHAT,
            ));
        }
        let function = tool
            .get("function")
            .and_then(Value::as_object)
            .ok_or_else(|| ProtoError::invalid_request("tools[].function must be an object."))?;
        let name = function
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ProtoError::missing_field("tools[].function.name"))?;
        let description = function
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let parameters = function
            .get("parameters")
            .cloned()
            .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
        let strict = parse_optional_bool(
            function.get("strict").or_else(|| tool.get("strict")),
            "tools[].function.strict",
        )?;
        let cache_control = parse_prompt_cache_breakpoint(
            tool.get("prompt_cache_breakpoint")
                .or_else(|| function.get("prompt_cache_breakpoint")),
            OPENAI_CHAT,
        )?;
        tools.push(Tool {
            name: name.to_owned(),
            original_name: None,
            namespace: None,
            kind: crate::ir::ToolKind::Function,
            description,
            parameters,
            cache_control,
            strict,
        });
    }
    Ok(tools)
}

fn parse_tool_choice(object: &Map<String, Value>) -> Result<Option<ToolChoice>, ProtoError> {
    match object.get("tool_choice") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(choice)) => match choice.as_str() {
            "auto" => Ok(Some(ToolChoice::Auto)),
            "none" => Ok(Some(ToolChoice::None)),
            "required" => Ok(Some(ToolChoice::Required)),
            other => Err(ProtoError::unsupported_capability(
                format!("tool_choice={other}"),
                OPENAI_CHAT,
            )),
        },
        Some(Value::Object(choice)) => {
            let kind = choice.get("type").and_then(Value::as_str).unwrap_or("");
            if kind != "function" {
                return Err(ProtoError::unsupported_capability(
                    format!("tool_choice.type={kind}"),
                    OPENAI_CHAT,
                ));
            }
            let name = choice
                .get("function")
                .and_then(Value::as_object)
                .and_then(|function| function.get("name"))
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field("tool_choice.function.name"))?;
            Ok(Some(ToolChoice::Tool {
                name: name.to_owned(),
            }))
        }
        Some(_) => Err(ProtoError::invalid_request(
            "tool_choice must be a string or an object.",
        )),
    }
}

pub fn parse_request(body: &Value) -> Result<ChatRequest, ProtoError> {
    let object = body
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("Request body must be a JSON object."))?;
    let model = object
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .ok_or_else(|| ProtoError::missing_field("model"))?
        .to_owned();
    let raw_messages = object
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| ProtoError::missing_field("messages"))?;
    let mut messages = Vec::with_capacity(raw_messages.len());
    let mut system_blocks: Vec<SystemBlock> = Vec::new();
    let mut seen_non_system = false;
    for raw in raw_messages {
        let message = raw
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("messages[] must be objects."))?;
        let role_text = message
            .get("role")
            .and_then(Value::as_str)
            .ok_or_else(|| ProtoError::missing_field("messages[].role"))?;
        let role = Role::from_openai(role_text).ok_or_else(|| {
            ProtoError::unsupported_capability(format!("messages[].role={role_text}"), OPENAI_CHAT)
        })?;
        let mut blocks = parse_content(message.get("content"))?;
        if matches!(role, Role::System | Role::Developer) {
            if !seen_non_system {
                for block in blocks {
                    match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } => {
                            system_blocks.push(SystemBlock::with_cache_control(text, cache_control))
                        }
                        _ => {
                            return Err(ProtoError::unsupported_capability(
                                "messages[].content(system)",
                                OPENAI_CHAT,
                            ));
                        }
                    }
                }
            } else {
                if blocks
                    .iter()
                    .any(|block| !matches!(block, ContentBlock::Text { .. }))
                {
                    return Err(ProtoError::unsupported_capability(
                        "messages[].content(system)",
                        OPENAI_CHAT,
                    ));
                }
                if !blocks.is_empty() {
                    messages.push(Message::new(role, blocks));
                }
            }
            continue;
        }
        seen_non_system = true;
        match role {
            Role::Assistant => {
                if message
                    .get("function_call")
                    .is_some_and(|value| !value.is_null())
                {
                    return Err(ProtoError::unsupported_capability(
                        "messages[].function_call",
                        OPENAI_CHAT,
                    ));
                }
                if let Some(reasoning) = message
                    .get("reasoning_content")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                {
                    blocks.insert(
                        0,
                        ContentBlock::Thinking {
                            thinking: reasoning.to_owned(),
                            signature: None,
                        },
                    );
                }
                if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
                    for (position, call) in tool_calls.iter().enumerate() {
                        let call_object = call.as_object().ok_or_else(|| {
                            ProtoError::invalid_request("tool_calls[] must be objects.")
                        })?;
                        let id = call_object
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|id| !id.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("call_{position}"));
                        let function = call_object
                            .get("function")
                            .and_then(Value::as_object)
                            .ok_or_else(|| {
                                ProtoError::invalid_request(
                                    "tool_calls[].function must be an object.",
                                )
                            })?;
                        let name =
                            function
                                .get("name")
                                .and_then(Value::as_str)
                                .ok_or_else(|| {
                                    ProtoError::missing_field("tool_calls[].function.name")
                                })?;
                        let arguments = function
                            .get("arguments")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        blocks.push(ContentBlock::ToolUse {
                            id,
                            name: name.to_owned(),
                            input: parse_tool_arguments(arguments),
                            signature: None,
                        });
                    }
                }
                messages.push(Message::new(role, blocks));
            }
            Role::Tool => {
                let tool_use_id = message
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut content = String::new();
                let mut media = Vec::new();
                for block in blocks {
                    match block {
                        ContentBlock::Text { text, .. } => content.push_str(&text),
                        ContentBlock::Image { url, detail, .. } => {
                            media.push(ToolMedia::Image { url, detail });
                        }
                        _ => {
                            return Err(ProtoError::unsupported_capability(
                                "messages[].role=tool.content",
                                OPENAI_CHAT,
                            ));
                        }
                    }
                }
                messages.push(Message::new(
                    role,
                    vec![ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        media,
                        is_error: false,
                    }],
                ));
            }
            _ => messages.push(Message::new(role, blocks)),
        }
    }

    let tools = parse_tools(object)?;
    let tool_choice = parse_tool_choice(object)?;
    let max_tokens = parse_optional_i64(
        object
            .get("max_completion_tokens")
            .filter(|value| value.as_i64().is_some_and(|v| v > 0))
            .or_else(|| object.get("max_tokens")),
    )
    .filter(|tokens| *tokens > 0);
    let stop = parse_stop_list(object.get("stop"), "stop")?;
    let thinking = object
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .filter(|effort| !effort.trim().is_empty())
        .map(|effort| ThinkingConfig::from_effort(normalize_effort(effort)));
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let prompt_cache_options = parse_prompt_cache_options(object)?;
    let prompt_cache_key = parse_prompt_cache_key(object)?;
    let stream_options = match object.get("stream_options") {
        None | Some(Value::Null) => None,
        Some(value @ Value::Object(_)) => Some(value.clone()),
        Some(_) => {
            return Err(ProtoError::invalid_request(
                "stream_options must be an object.",
            ))
        }
    };
    let store = parse_optional_bool(object.get("store"), "store")?;
    let metadata = parse_metadata(object)?;
    let parallel_tool_calls =
        parse_optional_bool(object.get("parallel_tool_calls"), "parallel_tool_calls")?;
    let response_format = parse_openai_response_format(
        object.get("response_format"),
        "response_format",
        OPENAI_CHAT,
    )?;
    let service_tier = parse_service_tier(object.get("service_tier"), OPENAI_CHAT)?;
    let mut extra = Map::new();
    for (key, value) in object {
        if !matches!(
            key.as_str(),
            "model"
                | "messages"
                | "tools"
                | "tool_choice"
                | "temperature"
                | "top_p"
                | "max_tokens"
                | "max_completion_tokens"
                | "stop"
                | "stream"
                | "reasoning_effort"
                | "prompt_cache_options"
                | "prompt_cache_key"
                | "stream_options"
                | "store"
                | "metadata"
                | "parallel_tool_calls"
                | "response_format"
                | "service_tier"
        ) {
            extra.insert(key.clone(), value.clone());
        }
    }
    Ok(ChatRequest {
        model,
        system: system_blocks,
        messages,
        tools,
        tool_choice,
        temperature: parse_optional_f64(object.get("temperature")),
        top_p: parse_optional_f64(object.get("top_p")),
        top_k: None,
        max_tokens,
        stop,
        stream,
        thinking,
        parallel_tool_calls,
        response_format,
        service_tier,
        prompt_cache_options,
        prompt_cache_key,
        stream_options,
        store,
        metadata,
        extra,
        unsupported_tools: Vec::new(),
    })
}

pub fn render_response(response: &ChatResponse) -> Value {
    let mut text = String::new();
    let mut reasoning = String::new();
    let mut tool_calls = Vec::new();
    for block in &response.content {
        match block {
            ContentBlock::Text { text: part, .. } => text.push_str(part),
            ContentBlock::Thinking { thinking, .. } => reasoning.push_str(thinking),
            ContentBlock::ToolUse {
                id, name, input, ..
            } => tool_calls.push(json!({
                "id": id,
                "type": "function",
                "function": {
                    "name": name,
                    "arguments": arguments_to_string(input)
                }
            })),
            _ => {}
        }
    }
    let mut message = Map::new();
    message.insert("role".to_owned(), json!("assistant"));
    if tool_calls.is_empty() || !text.is_empty() {
        message.insert("content".to_owned(), json!(text));
    } else {
        message.insert("content".to_owned(), Value::Null);
    }
    if !reasoning.is_empty() {
        message.insert("reasoning_content".to_owned(), json!(reasoning));
    }
    if !tool_calls.is_empty() {
        message.insert("tool_calls".to_owned(), Value::Array(tool_calls));
    }
    let mut body = json!({
        "id": if response.id.is_empty() { "chatcmpl-mf" } else { response.id.as_str() },
        "object": "chat.completion",
        "created": 0,
        "model": response.model,
        "choices": [{
            "index": 0,
            "message": Value::Object(message),
            "finish_reason": response.finish_reason.to_openai()
        }]
    });
    let usage = map_usage_for(OPENAI_CHAT, &response.usage_raw);
    if !usage.is_null() {
        body["usage"] = usage;
    }
    body
}

pub fn render_error(error: &ProtocolError) -> (u16, Value) {
    render_openai_error(error)
}

/// OpenAI Chat 流式编码器。
pub struct StreamEncoder {
    model: String,
    id: Option<String>,
    started: bool,
    finish_reason: Option<FinishReason>,
    usage: Option<Value>,
    done: bool,
}

impl StreamEncoder {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            id: None,
            started: false,
            finish_reason: None,
            usage: None,
            done: false,
        }
    }

    fn chunk_id(&self) -> String {
        self.id.clone().unwrap_or_else(|| "chatcmpl-mf".to_owned())
    }

    fn start_if_needed(&mut self, out: &mut String) {
        if self.started {
            return;
        }
        self.started = true;
        let frame = json!({
            "id": self.chunk_id(),
            "object": "chat.completion.chunk",
            "created": 0,
            "model": self.model,
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant"},
                "finish_reason": Value::Null
            }]
        });
        out.push_str(&format!("data: {frame}\n\n"));
    }

    fn delta_frame(&self, delta: Value) -> String {
        let frame = json!({
            "id": self.chunk_id(),
            "object": "chat.completion.chunk",
            "created": 0,
            "model": self.model,
            "choices": [{"index": 0, "delta": delta, "finish_reason": Value::Null}]
        });
        format!("data: {frame}\n\n")
    }
}

impl SseEncoder for StreamEncoder {
    fn protocol(&self) -> &'static str {
        OPENAI_CHAT
    }

    fn encode(&mut self, event: &StreamEvent) -> String {
        let mut out = String::new();
        if self.done {
            return out;
        }
        match event {
            StreamEvent::MessageStart { id, model } => {
                if !id.is_empty() {
                    self.id = Some(id.clone());
                }
                if !model.is_empty() {
                    self.model = model.clone();
                }
                self.start_if_needed(&mut out);
            }
            StreamEvent::ContentDelta { text } => {
                self.start_if_needed(&mut out);
                out.push_str(&self.delta_frame(json!({"content": text})));
            }
            StreamEvent::ThinkingDelta { thinking } => {
                self.start_if_needed(&mut out);
                out.push_str(&self.delta_frame(json!({"reasoning_content": thinking})));
            }
            StreamEvent::ThinkingSignatureDelta { .. } | StreamEvent::RedactedThinking { .. } => {}
            StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
                ..
            } => {
                self.start_if_needed(&mut out);
                let mut call = Map::new();
                call.insert("index".to_owned(), json!(index));
                if let Some(id) = id {
                    call.insert("id".to_owned(), json!(id));
                    call.insert("type".to_owned(), json!("function"));
                }
                let mut function = Map::new();
                if let Some(name) = name {
                    function.insert("name".to_owned(), json!(name));
                }
                function.insert("arguments".to_owned(), json!(arguments_delta));
                call.insert("function".to_owned(), Value::Object(function));
                out.push_str(&self.delta_frame(json!({"tool_calls": [Value::Object(call)]})));
            }
            StreamEvent::Usage(raw) => {
                if !raw_usage_is_empty(raw) {
                    let merged = self
                        .usage
                        .as_ref()
                        .map(|existing| merge_usage_docs(existing, raw))
                        .unwrap_or_else(|| raw.clone());
                    self.usage = Some(merged);
                }
            }
            StreamEvent::MessageStop { finish_reason } => {
                if self.finish_reason.is_none() {
                    self.finish_reason = Some(finish_reason.clone().unwrap_or(FinishReason::Stop));
                }
            }
            StreamEvent::Error(error) => {
                out.push_str(&format!("data: {}\n\n", render_error(error).1));
                self.done = true;
            }
        }
        out
    }

    fn finish(&mut self) -> String {
        if self.done {
            return String::new();
        }
        self.done = true;
        let mut out = String::new();
        self.start_if_needed(&mut out);
        let reason = self
            .finish_reason
            .clone()
            .unwrap_or(FinishReason::Stop)
            .to_openai();
        let frame = json!({
            "id": self.chunk_id(),
            "object": "chat.completion.chunk",
            "created": 0,
            "model": self.model,
            "choices": [{"index": 0, "delta": {}, "finish_reason": reason}]
        });
        out.push_str(&format!("data: {frame}\n\n"));
        if let Some(raw_usage) = self.usage.clone() {
            let usage = map_usage_for(OPENAI_CHAT, &raw_usage);
            let usage_frame = json!({
                "id": self.chunk_id(),
                "object": "chat.completion.chunk",
                "created": 0,
                "model": self.model,
                "choices": [],
                "usage": usage
            });
            out.push_str(&format!("data: {usage_frame}\n\n"));
        }
        out.push_str("data: [DONE]\n\n");
        out
    }
}
