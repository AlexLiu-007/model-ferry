//! Anthropic Messages 入口适配器。

use super::{
    anthropic_error_type, parse_optional_f64, parse_optional_i64, parse_stop_list, SseEncoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    map_usage_for, raw_usage_is_empty, usage_completion_tokens, usage_prompt_tokens, ChatRequest,
    ChatResponse, ContentBlock, FinishReason, Message, Role, StreamEvent, ThinkingConfig, Tool,
    ToolChoice, ANTHROPIC_MESSAGES,
};
use serde_json::{json, Map, Value};

fn parse_system(value: Option<&Value>, system_parts: &mut Vec<String>) -> Result<(), ProtoError> {
    match value {
        None | Some(Value::Null) => Ok(()),
        Some(Value::String(text)) => {
            if !text.trim().is_empty() {
                system_parts.push(text.clone());
            }
            Ok(())
        }
        Some(Value::Array(parts)) => {
            for part in parts {
                let object = part
                    .as_object()
                    .ok_or_else(|| ProtoError::invalid_request("system[] must be objects."))?;
                let kind = object.get("type").and_then(Value::as_str).unwrap_or("text");
                if kind != "text" {
                    return Err(ProtoError::unsupported_capability(
                        format!("system[].type={kind}"),
                        ANTHROPIC_MESSAGES,
                    ));
                }
                if let Some(text) = object.get("text").and_then(Value::as_str) {
                    system_parts.push(text.to_owned());
                }
            }
            Ok(())
        }
        Some(_) => Err(ProtoError::invalid_request(
            "system must be a string or an array.",
        )),
    }
}

fn parse_tool_result_content(value: Option<&Value>) -> Result<String, ProtoError> {
    match value {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(Value::Array(parts)) => {
            let mut text = String::new();
            for part in parts {
                let object = part.as_object().ok_or_else(|| {
                    ProtoError::invalid_request("tool_result content parts must be objects.")
                })?;
                let kind = object.get("type").and_then(Value::as_str).unwrap_or("text");
                if kind != "text" {
                    return Err(ProtoError::unsupported_capability(
                        format!("tool_result.content[].type={kind}"),
                        ANTHROPIC_MESSAGES,
                    ));
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                if let Some(part_text) = object.get("text").and_then(Value::as_str) {
                    text.push_str(part_text);
                }
            }
            Ok(text)
        }
        Some(_) => Err(ProtoError::invalid_request(
            "tool_result content must be a string or an array.",
        )),
    }
}

fn parse_content(content: Option<&Value>) -> Result<Vec<ContentBlock>, ProtoError> {
    match content {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(text)) => {
            if text.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![ContentBlock::Text { text: text.clone() }])
            }
        }
        Some(Value::Array(parts)) => {
            let mut blocks = Vec::new();
            for part in parts {
                let object = part.as_object().ok_or_else(|| {
                    ProtoError::invalid_request("messages[].content[] must be objects.")
                })?;
                let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "text" => {
                        let text = object.get("text").and_then(Value::as_str).ok_or_else(|| {
                            ProtoError::invalid_request("text block is missing `text`.")
                        })?;
                        blocks.push(ContentBlock::Text {
                            text: text.to_owned(),
                        });
                    }
                    "image" => {
                        let source =
                            object
                                .get("source")
                                .and_then(Value::as_object)
                                .ok_or_else(|| {
                                    ProtoError::invalid_request("image block is missing `source`.")
                                })?;
                        let source_type = source
                            .get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("base64");
                        let url = match source_type {
                            "base64" => {
                                let media_type = source
                                    .get("media_type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("image/png");
                                let data = source.get("data").and_then(Value::as_str).ok_or_else(
                                    || {
                                        ProtoError::invalid_request(
                                            "base64 image source is missing `data`.",
                                        )
                                    },
                                )?;
                                format!("data:{media_type};base64,{data}")
                            }
                            "url" => source
                                .get("url")
                                .and_then(Value::as_str)
                                .ok_or_else(|| {
                                    ProtoError::invalid_request(
                                        "url image source is missing `url`.",
                                    )
                                })?
                                .to_owned(),
                            other => {
                                return Err(ProtoError::unsupported_capability(
                                    format!("image.source.type={other}"),
                                    ANTHROPIC_MESSAGES,
                                ));
                            }
                        };
                        blocks.push(ContentBlock::Image { url, detail: None });
                    }
                    "tool_use" => {
                        let id = object
                            .get("id")
                            .and_then(Value::as_str)
                            .ok_or_else(|| ProtoError::missing_field("tool_use.id"))?;
                        let name = object
                            .get("name")
                            .and_then(Value::as_str)
                            .ok_or_else(|| ProtoError::missing_field("tool_use.name"))?;
                        let input = object.get("input").cloned().unwrap_or_else(|| json!({}));
                        blocks.push(ContentBlock::ToolUse {
                            id: id.to_owned(),
                            name: name.to_owned(),
                            input,
                        });
                    }
                    "tool_result" => {
                        let tool_use_id = object
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .ok_or_else(|| ProtoError::missing_field("tool_result.tool_use_id"))?;
                        let content = parse_tool_result_content(object.get("content"))?;
                        let is_error = object
                            .get("is_error")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        blocks.push(ContentBlock::ToolResult {
                            tool_use_id: tool_use_id.to_owned(),
                            content,
                            is_error,
                        });
                    }
                    "thinking" => {
                        let thinking = object
                            .get("thinking")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let signature = object
                            .get("signature")
                            .and_then(Value::as_str)
                            .filter(|signature| !signature.is_empty())
                            .map(str::to_owned);
                        blocks.push(ContentBlock::Thinking {
                            thinking,
                            signature,
                        });
                    }
                    other => {
                        return Err(ProtoError::unsupported_capability(
                            format!("messages[].content[].type={other}"),
                            ANTHROPIC_MESSAGES,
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
        let name = tool
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ProtoError::missing_field("tools[].name"))?;
        let description = tool
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let parameters = tool
            .get("input_schema")
            .cloned()
            .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
        tools.push(Tool {
            name: name.to_owned(),
            description,
            parameters,
        });
    }
    Ok(tools)
}

fn parse_tool_choice(object: &Map<String, Value>) -> Result<Option<ToolChoice>, ProtoError> {
    match object.get("tool_choice") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(choice)) => {
            let kind = choice.get("type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "auto" => Ok(Some(ToolChoice::Auto)),
                "any" => Ok(Some(ToolChoice::Required)),
                "none" => Ok(Some(ToolChoice::None)),
                "tool" => {
                    let name = choice
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .ok_or_else(|| ProtoError::missing_field("tool_choice.name"))?;
                    Ok(Some(ToolChoice::Tool {
                        name: name.to_owned(),
                    }))
                }
                other => Err(ProtoError::unsupported_capability(
                    format!("tool_choice.type={other}"),
                    ANTHROPIC_MESSAGES,
                )),
            }
        }
        Some(_) => Err(ProtoError::invalid_request(
            "tool_choice must be an object.",
        )),
    }
}

fn parse_thinking(object: &Map<String, Value>) -> Result<Option<ThinkingConfig>, ProtoError> {
    match object.get("thinking") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(thinking)) => {
            let kind = thinking
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("enabled");
            match kind {
                "enabled" => {
                    let budget = parse_optional_i64(thinking.get("budget_tokens"))
                        .filter(|budget| *budget > 0);
                    Ok(Some(match budget {
                        Some(budget) => ThinkingConfig::from_budget(budget),
                        None => ThinkingConfig {
                            enabled: true,
                            effort: None,
                            budget_tokens: None,
                        },
                    }))
                }
                "disabled" => Ok(Some(ThinkingConfig::disabled())),
                other => Err(ProtoError::unsupported_capability(
                    format!("thinking.type={other}"),
                    ANTHROPIC_MESSAGES,
                )),
            }
        }
        Some(_) => Err(ProtoError::invalid_request("thinking must be an object.")),
    }
}

/// 将解析后的 Anthropic user 消息规范化：`tool_result` 块拆分为独立 `Role::Tool` 消息，
/// 其余内容保留为 user 消息；顺序保持，不产生空 user 消息。
fn push_parsed_message(messages: &mut Vec<Message>, role: Role, blocks: Vec<ContentBlock>) {
    if role != Role::User || blocks.is_empty() {
        messages.push(Message::new(role, blocks));
        return;
    }
    let mut pending: Vec<ContentBlock> = Vec::new();
    for block in blocks {
        match block {
            ContentBlock::ToolResult { .. } => {
                if !pending.is_empty() {
                    messages.push(Message::new(Role::User, std::mem::take(&mut pending)));
                }
                messages.push(Message::new(Role::Tool, vec![block]));
            }
            other => pending.push(other),
        }
    }
    if !pending.is_empty() {
        messages.push(Message::new(Role::User, pending));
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
    let mut system_parts = Vec::new();
    parse_system(object.get("system"), &mut system_parts)?;
    let raw_messages = object
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| ProtoError::missing_field("messages"))?;
    let mut messages = Vec::with_capacity(raw_messages.len());
    for raw in raw_messages {
        let message = raw
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("messages[] must be objects."))?;
        let role_text = message
            .get("role")
            .and_then(Value::as_str)
            .ok_or_else(|| ProtoError::missing_field("messages[].role"))?;
        let role = match role_text {
            "user" => Role::User,
            "assistant" => Role::Assistant,
            other => {
                return Err(ProtoError::unsupported_capability(
                    format!("messages[].role={other}"),
                    ANTHROPIC_MESSAGES,
                ));
            }
        };
        let blocks = parse_content(message.get("content"))?;
        push_parsed_message(&mut messages, role, blocks);
    }
    let tools = parse_tools(object)?;
    let tool_choice = parse_tool_choice(object)?;
    let max_tokens = parse_optional_i64(object.get("max_tokens")).filter(|tokens| *tokens > 0);
    let stop = parse_stop_list(object.get("stop_sequences"), "stop_sequences")?;
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let thinking = parse_thinking(object)?;
    let mut extra = Map::new();
    for (key, value) in object {
        if !matches!(
            key.as_str(),
            "model"
                | "system"
                | "messages"
                | "tools"
                | "tool_choice"
                | "temperature"
                | "top_p"
                | "max_tokens"
                | "stop_sequences"
                | "stream"
                | "thinking"
        ) {
            extra.insert(key.clone(), value.clone());
        }
    }
    Ok(ChatRequest {
        model,
        system: (!system_parts.is_empty()).then(|| system_parts.join("\n\n")),
        messages,
        tools,
        tool_choice,
        temperature: parse_optional_f64(object.get("temperature")),
        top_p: parse_optional_f64(object.get("top_p")),
        max_tokens,
        stop,
        stream,
        thinking,
        extra,
    })
}

pub fn render_response(response: &ChatResponse) -> Value {
    let content: Vec<Value> = response
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(json!({"type": "text", "text": text})),
            ContentBlock::Thinking {
                thinking,
                signature,
            } => Some(json!({
                "type": "thinking",
                "thinking": thinking,
                "signature": signature.clone().unwrap_or_default()
            })),
            ContentBlock::ToolUse { id, name, input } => {
                Some(json!({"type": "tool_use", "id": id, "name": name, "input": input}))
            }
            _ => None,
        })
        .collect();
    let mut body = json!({
        "id": if response.id.is_empty() { "msg-mf" } else { response.id.as_str() },
        "type": "message",
        "role": "assistant",
        "model": response.model,
        "content": content,
        "stop_reason": response.finish_reason.to_anthropic(),
        "stop_sequence": Value::Null
    });
    let usage = map_usage_for(ANTHROPIC_MESSAGES, &response.usage_raw);
    if !usage.is_null() {
        body["usage"] = usage;
    }
    body
}

pub fn render_error(error: &ProtocolError) -> (u16, Value) {
    let error_type = anthropic_error_type(error.http_status);
    (
        error.http_status,
        json!({
            "type": "error",
            "error": {
                "type": error_type,
                "message": error.message
            }
        }),
    )
}

#[derive(Clone, PartialEq, Eq)]
enum BlockKind {
    Text,
    Thinking,
    Tool(usize),
}

struct OpenBlock {
    kind: BlockKind,
    index: u64,
}

/// Anthropic Messages 流式编码器。
pub struct StreamEncoder {
    model: String,
    id: String,
    started: bool,
    stopped: bool,
    next_block_index: u64,
    open_block: Option<OpenBlock>,
    input_tokens: i64,
    output_tokens: i64,
    finish_reason: Option<FinishReason>,
}

impl StreamEncoder {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            id: "msg-mf".to_owned(),
            started: false,
            stopped: false,
            next_block_index: 0,
            open_block: None,
            input_tokens: 0,
            output_tokens: 0,
            finish_reason: None,
        }
    }

    fn frame(event: &str, data: Value) -> String {
        format!("event: {event}\ndata: {data}\n\n")
    }

    fn ensure_started(&mut self, out: &mut String) {
        if self.started {
            return;
        }
        self.started = true;
        let data = json!({
            "type": "message_start",
            "message": {
                "id": self.id,
                "type": "message",
                "role": "assistant",
                "model": self.model,
                "content": [],
                "stop_reason": Value::Null,
                "stop_sequence": Value::Null,
                "usage": {"input_tokens": 0, "output_tokens": 0}
            }
        });
        out.push_str(&Self::frame("message_start", data));
    }

    fn close_open_block(&mut self, out: &mut String) {
        if let Some(block) = self.open_block.take() {
            let data = json!({
                "type": "content_block_stop",
                "index": block.index
            });
            out.push_str(&Self::frame("content_block_stop", data));
        }
    }

    fn ensure_block(&mut self, out: &mut String, kind: BlockKind, content_block: Value) -> u64 {
        if let Some(open) = &self.open_block {
            if open.kind == kind {
                return open.index;
            }
        }
        self.close_open_block(out);
        let index = self.next_block_index;
        self.next_block_index += 1;
        let data = json!({
            "type": "content_block_start",
            "index": index,
            "content_block": content_block
        });
        out.push_str(&Self::frame("content_block_start", data));
        self.open_block = Some(OpenBlock { kind, index });
        index
    }

    fn update_usage(&mut self, raw: &Value) {
        if raw.get("input_tokens").is_some() || raw.get("prompt_tokens").is_some() {
            self.input_tokens = usage_prompt_tokens(raw);
        }
        if raw.get("output_tokens").is_some() || raw.get("completion_tokens").is_some() {
            self.output_tokens = usage_completion_tokens(raw);
        }
    }
}

impl SseEncoder for StreamEncoder {
    fn protocol(&self) -> &'static str {
        ANTHROPIC_MESSAGES
    }

    fn encode(&mut self, event: &StreamEvent) -> String {
        let mut out = String::new();
        if self.stopped {
            return out;
        }
        match event {
            StreamEvent::MessageStart { id, model } => {
                if !id.is_empty() {
                    self.id = id.clone();
                }
                if !model.is_empty() {
                    self.model = model.clone();
                }
                self.ensure_started(&mut out);
            }
            StreamEvent::ContentDelta { text } => {
                self.ensure_started(&mut out);
                let index = self.ensure_block(
                    &mut out,
                    BlockKind::Text,
                    json!({"type": "text", "text": ""}),
                );
                let data = json!({
                    "type": "content_block_delta",
                    "index": index,
                    "delta": {"type": "text_delta", "text": text}
                });
                out.push_str(&Self::frame("content_block_delta", data));
            }
            StreamEvent::ThinkingDelta { thinking } => {
                self.ensure_started(&mut out);
                let index = self.ensure_block(
                    &mut out,
                    BlockKind::Thinking,
                    json!({"type": "thinking", "thinking": "", "signature": ""}),
                );
                let data = json!({
                    "type": "content_block_delta",
                    "index": index,
                    "delta": {"type": "thinking_delta", "thinking": thinking}
                });
                out.push_str(&Self::frame("content_block_delta", data));
            }
            StreamEvent::ToolCallDelta {
                index: tool_index,
                id,
                name,
                arguments_delta,
            } => {
                self.ensure_started(&mut out);
                let index = self.ensure_block(
                    &mut out,
                    BlockKind::Tool(*tool_index),
                    json!({
                        "type": "tool_use",
                        "id": id.clone().unwrap_or_default(),
                        "name": name.clone().unwrap_or_default(),
                        "input": {}
                    }),
                );
                if !arguments_delta.is_empty() {
                    let data = json!({
                        "type": "content_block_delta",
                        "index": index,
                        "delta": {
                            "type": "input_json_delta",
                            "partial_json": arguments_delta
                        }
                    });
                    out.push_str(&Self::frame("content_block_delta", data));
                }
            }
            StreamEvent::Usage(raw) => {
                if !raw_usage_is_empty(raw) {
                    self.update_usage(raw);
                }
            }
            StreamEvent::MessageStop { finish_reason } => {
                if self.finish_reason.is_none() {
                    self.finish_reason = Some(finish_reason.clone().unwrap_or(FinishReason::Stop));
                }
            }
            StreamEvent::Error(error) => {
                let (_, body) = render_error(error);
                out.push_str(&Self::frame("error", body));
                self.stopped = true;
            }
        }
        out
    }

    fn finish(&mut self) -> String {
        if self.stopped {
            return String::new();
        }
        self.stopped = true;
        let mut out = String::new();
        self.ensure_started(&mut out);
        self.close_open_block(&mut out);
        let stop_reason = self
            .finish_reason
            .clone()
            .unwrap_or(FinishReason::Stop)
            .to_anthropic();
        let delta = json!({
            "type": "message_delta",
            "delta": {"stop_reason": stop_reason, "stop_sequence": Value::Null},
            "usage": {
                "input_tokens": self.input_tokens,
                "output_tokens": self.output_tokens
            }
        });
        out.push_str(&Self::frame("message_delta", delta));
        let stop = json!({"type": "message_stop"});
        out.push_str(&Self::frame("message_stop", stop));
        out
    }
}
