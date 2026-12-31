//! OpenAI Chat 上游适配器。

use super::{
    default_error_code, default_error_type, fallback_error_message, record_dropped_field,
    BuiltRequest, StreamDecoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    arguments_to_string, extract_text_fragments, non_empty_usage, parse_tool_arguments,
    prompt_cache_options_ttl, raw_usage_or_empty, ChatRequest, ChatResponse, ContentBlock,
    FinishReason, ResponseFormat, Role, StreamEvent, SystemBlock, ToolChoice, ToolMedia,
    OPENAI_CHAT,
};
use serde_json::{json, Map, Value};

const TOOL_IMAGE_PLACEHOLDER: &str =
    "[Tool returned image content; the images follow in the next user message.]";
const TOOL_IMAGE_RELAY_NOTICE: &str = "Images returned by the preceding tool call(s):";
const TOOL_DOCUMENT_PLACEHOLDER: &str =
    "[Tool returned document content; the documents follow in the next user message.]";
const TOOL_DOCUMENT_RELAY_NOTICE: &str = "Documents returned by the preceding tool call(s):";
const TOOL_MEDIA_PLACEHOLDER: &str =
    "[Tool returned media content; the attachments follow in the next user message.]";
const TOOL_MEDIA_RELAY_NOTICE: &str = "Media returned by the preceding tool call(s):";

fn tool_media_flags(media: &[ToolMedia]) -> (bool, bool) {
    let mut has_image = false;
    let mut has_file = false;
    for item in media {
        match item {
            ToolMedia::Image { .. } => has_image = true,
            ToolMedia::File { .. } => has_file = true,
        }
    }
    (has_image, has_file)
}

fn tool_result_content(content: &str, media: &[ToolMedia]) -> String {
    if !content.is_empty() || media.is_empty() {
        return content.to_owned();
    }
    match tool_media_flags(media) {
        (true, false) => TOOL_IMAGE_PLACEHOLDER.to_owned(),
        (false, true) => TOOL_DOCUMENT_PLACEHOLDER.to_owned(),
        _ => TOOL_MEDIA_PLACEHOLDER.to_owned(),
    }
}

fn tool_result_message(tool_use_id: &str, content: &str, media: &[ToolMedia]) -> Value {
    json!({
        "role": "tool",
        "tool_call_id": tool_use_id,
        "content": tool_result_content(content, media)
    })
}

fn flush_tool_media(messages: &mut Vec<Value>, pending: &mut Vec<ToolMedia>) {
    if pending.is_empty() {
        return;
    }
    let (has_image, has_file) = tool_media_flags(pending);
    let notice = match (has_image, has_file) {
        (true, false) => TOOL_IMAGE_RELAY_NOTICE,
        (false, true) => TOOL_DOCUMENT_RELAY_NOTICE,
        _ => TOOL_MEDIA_RELAY_NOTICE,
    };
    let mut parts = vec![json!({"type": "text", "text": notice})];
    for item in pending.drain(..) {
        match item {
            ToolMedia::Image { url, detail } => {
                let mut image_url = json!({"url": url});
                if let Some(detail) = detail {
                    image_url["detail"] = json!(detail);
                }
                parts.push(json!({"type": "image_url", "image_url": image_url}));
            }
            ToolMedia::File {
                filename,
                file_data,
            } => {
                let mut file = Map::new();
                if let Some(filename) = filename {
                    file.insert("filename".to_owned(), json!(filename));
                }
                file.insert("file_data".to_owned(), json!(file_data));
                parts.push(json!({"type": "file", "file": Value::Object(file)}));
            }
        }
    }
    messages.push(json!({"role": "user", "content": parts}));
}

/// 累积一条 Chat 消息的文本/图片/工具调用/推理内容，必要时输出为单条消息。
#[derive(Default)]
struct MessageAccumulator {
    text: String,
    parts: Vec<Value>,
    has_image: bool,
    has_marker: bool,
    tool_calls: Vec<Value>,
    reasoning: String,
}

impl MessageAccumulator {
    fn push_block(
        &mut self,
        block: &ContentBlock,
        allow_cache_marker: bool,
        fallback_ttl: Option<&str>,
    ) {
        match block {
            ContentBlock::Text {
                text: part,
                cache_control,
            } => {
                self.text.push_str(part);
                let mut content_part = json!({"type": "text", "text": part});
                if allow_cache_marker {
                    if let Some(marker) = cache_control {
                        content_part["prompt_cache_breakpoint"] = marker.openai_json(fallback_ttl);
                        self.has_marker = true;
                    }
                }
                self.parts.push(content_part);
            }
            ContentBlock::Image {
                url,
                detail,
                cache_control,
            } => {
                self.has_image = true;
                let mut image_url = json!({"url": url});
                if let Some(detail) = detail {
                    image_url["detail"] = json!(detail);
                }
                let mut image_part = json!({"type": "image_url", "image_url": image_url});
                if allow_cache_marker {
                    if let Some(marker) = cache_control {
                        image_part["prompt_cache_breakpoint"] = marker.openai_json(fallback_ttl);
                        self.has_marker = true;
                    }
                }
                self.parts.push(image_part);
            }
            ContentBlock::ToolUse {
                id, name, input, ..
            } => {
                self.tool_calls.push(json!({
                    "id": id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": arguments_to_string(input)
                    }
                }));
            }
            ContentBlock::Thinking { thinking, .. } => self.reasoning.push_str(thinking),
            ContentBlock::ToolResult { .. } | ContentBlock::RedactedThinking { .. } => {}
        }
    }

    fn is_empty(&self) -> bool {
        self.text.is_empty()
            && !self.has_image
            && !self.has_marker
            && self.tool_calls.is_empty()
            && self.reasoning.is_empty()
    }

    fn flush(&mut self, messages: &mut Vec<Value>, role: Role) {
        if self.is_empty() {
            return;
        }
        let mut message_object = Map::new();
        message_object.insert("role".to_owned(), json!(role.as_str()));
        if self.has_image || self.has_marker {
            message_object.insert(
                "content".to_owned(),
                Value::Array(std::mem::take(&mut self.parts)),
            );
        } else if self.tool_calls.is_empty() || !self.text.is_empty() {
            message_object.insert("content".to_owned(), json!(std::mem::take(&mut self.text)));
        } else {
            message_object.insert("content".to_owned(), Value::Null);
        }
        if !self.tool_calls.is_empty() {
            message_object.insert(
                "tool_calls".to_owned(),
                Value::Array(std::mem::take(&mut self.tool_calls)),
            );
        }
        if !self.reasoning.is_empty() {
            message_object.insert(
                "reasoning_content".to_owned(),
                json!(std::mem::take(&mut self.reasoning)),
            );
        }
        self.text.clear();
        self.parts.clear();
        self.has_image = false;
        self.has_marker = false;
        messages.push(Value::Object(message_object));
    }
}

fn uses_max_completion_tokens(upstream_model: &str) -> bool {
    let model = upstream_model.trim().to_ascii_lowercase();
    model.starts_with("gpt-6")
        || model.starts_with("gpt-5")
        || model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4")
}

pub fn build_request(
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<BuiltRequest, ProtoError> {
    let mut dropped_fields = Vec::new();
    if request.top_k.is_some() {
        record_dropped_field(&mut dropped_fields, "top_k");
    }
    for key in request.extra.keys() {
        record_dropped_field(&mut dropped_fields, key.clone());
    }
    for field in &request.unsupported_tools {
        record_dropped_field(&mut dropped_fields, field.clone());
    }
    let mut object = Map::new();
    object.insert("model".to_owned(), json!(upstream_model));

    let default_ttl = prompt_cache_options_ttl(request.prompt_cache_options.as_ref());
    let system_blocks: Vec<SystemBlock> = request
        .system
        .iter()
        .filter(|block| !block.text.trim().is_empty() || block.cache_control.is_some())
        .cloned()
        .collect();
    let mut messages: Vec<Value> = Vec::new();
    let mut pending_tool_media: Vec<ToolMedia> = Vec::new();
    for message in &request.messages {
        if message.role != Role::Tool && !pending_tool_media.is_empty() {
            flush_tool_media(&mut messages, &mut pending_tool_media);
        }
        match message.role {
            Role::System | Role::Developer => {
                let role = if message.role == Role::Developer {
                    "developer"
                } else {
                    "system"
                };
                let text_blocks: Vec<(&str, Option<&crate::ir::CacheControl>)> = message
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } if !text.trim().is_empty() || cache_control.is_some() => {
                            Some((text.as_str(), cache_control.as_ref()))
                        }
                        _ => None,
                    })
                    .collect();
                if text_blocks.is_empty() {
                    continue;
                }
                if text_blocks.iter().any(|(_, marker)| marker.is_some()) {
                    let parts: Vec<Value> = text_blocks
                        .iter()
                        .map(|(text, marker)| {
                            let mut part = json!({"type": "text", "text": text});
                            if let Some(marker) = marker {
                                part["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                            }
                            part
                        })
                        .collect();
                    messages.push(json!({"role": role, "content": parts}));
                } else {
                    let text = text_blocks
                        .iter()
                        .map(|(text, _)| *text)
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    messages.push(json!({"role": role, "content": text}));
                }
            }
            Role::Tool => {
                for block in &message.content {
                    if let ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        media,
                        ..
                    } = block
                    {
                        messages.push(tool_result_message(tool_use_id, content, media));
                        pending_tool_media.extend(media.iter().cloned());
                    }
                }
            }
            Role::User | Role::Assistant => {
                let role = message.role;
                let allow_cache_marker = role != Role::Assistant;
                let mut accumulator = MessageAccumulator::default();
                for block in &message.content {
                    if let ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        media,
                        ..
                    } = block
                    {
                        accumulator.flush(&mut messages, role);
                        messages.push(tool_result_message(tool_use_id, content, media));
                        pending_tool_media.extend(media.iter().cloned());
                    } else {
                        if !pending_tool_media.is_empty() {
                            accumulator.flush(&mut messages, role);
                            flush_tool_media(&mut messages, &mut pending_tool_media);
                        }
                        accumulator.push_block(block, allow_cache_marker, default_ttl);
                    }
                }
                accumulator.flush(&mut messages, role);
            }
        }
    }
    flush_tool_media(&mut messages, &mut pending_tool_media);
    if !system_blocks.is_empty() {
        if system_blocks
            .iter()
            .any(|block| block.cache_control.is_some())
        {
            let parts: Vec<Value> = system_blocks
                .iter()
                .map(|block| {
                    let mut part = json!({"type": "text", "text": block.text});
                    if let Some(marker) = &block.cache_control {
                        part["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                    }
                    part
                })
                .collect();
            messages.insert(0, json!({"role": "system", "content": parts}));
        } else {
            let system_text = system_blocks
                .iter()
                .map(|block| block.text.clone())
                .collect::<Vec<_>>()
                .join("\n\n");
            messages.insert(0, json!({"role": "system", "content": system_text}));
        }
    }
    object.insert("messages".to_owned(), Value::Array(messages));
    if let Some(max_tokens) = request.max_tokens {
        let field = if uses_max_completion_tokens(upstream_model) {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        object.insert(field.to_owned(), json!(max_tokens));
    }
    if let Some(temperature) = request.temperature {
        object.insert("temperature".to_owned(), json!(temperature));
    }
    if let Some(top_p) = request.top_p {
        object.insert("top_p".to_owned(), json!(top_p));
    }
    // GPT-5/GPT-6 与 o1/o3/o4 Chat Completions 上游不支持 stop 参数；
    // 协议转换仍接受 Anthropic stop_sequences，但此类模型无法无损透传 stop。
    if !request.stop.is_empty() {
        if uses_max_completion_tokens(upstream_model) {
            record_dropped_field(&mut dropped_fields, "stop");
        } else if request.stop.len() == 1 {
            object.insert("stop".to_owned(), json!(request.stop[0]));
        } else {
            object.insert("stop".to_owned(), json!(request.stop));
        }
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut function = Map::new();
                function.insert("name".to_owned(), json!(tool.name));
                if let Some(description) = &tool.description {
                    function.insert("description".to_owned(), json!(description));
                }
                function.insert("parameters".to_owned(), tool.parameters.clone());
                if let Some(strict) = tool.strict {
                    function.insert("strict".to_owned(), json!(strict));
                }
                let mut tool_value =
                    json!({"type": "function", "function": Value::Object(function)});
                if let Some(marker) = &tool.cache_control {
                    tool_value["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                }
                tool_value
            })
            .collect();
        object.insert("tools".to_owned(), Value::Array(tools));
    }
    if let Some(tool_choice) = &request.tool_choice {
        let value = match tool_choice {
            ToolChoice::Auto => json!("auto"),
            ToolChoice::None => json!("none"),
            ToolChoice::Required => json!("required"),
            ToolChoice::Tool { name } => json!({"type": "function", "function": {"name": name}}),
        };
        object.insert("tool_choice".to_owned(), value);
    }
    if let Some(parallel) = request.parallel_tool_calls {
        object.insert("parallel_tool_calls".to_owned(), json!(parallel));
    }
    if let Some(format) = &request.response_format {
        let value = match format {
            ResponseFormat::Text => json!({"type": "text"}),
            ResponseFormat::JsonObject => json!({"type": "json_object"}),
            ResponseFormat::JsonSchema {
                name,
                description,
                schema,
                strict,
            } => {
                let mut json_schema = Map::new();
                json_schema.insert("name".to_owned(), json!(name));
                if let Some(description) = description {
                    json_schema.insert("description".to_owned(), json!(description));
                }
                json_schema.insert("schema".to_owned(), schema.clone());
                if let Some(strict) = strict {
                    json_schema.insert("strict".to_owned(), json!(strict));
                }
                json!({"type": "json_schema", "json_schema": Value::Object(json_schema)})
            }
        };
        object.insert("response_format".to_owned(), value);
    }
    if let Some(thinking) = &request.thinking {
        if let Some(effort) = thinking.effective_effort() {
            object.insert("reasoning_effort".to_owned(), json!(effort));
        }
    }
    if let Some(options) = &request.prompt_cache_options {
        object.insert("prompt_cache_options".to_owned(), options.clone());
    }
    if let Some(key) = &request.prompt_cache_key {
        object.insert("prompt_cache_key".to_owned(), json!(key));
    }
    if let Some(store) = request.store {
        object.insert("store".to_owned(), json!(store));
    }
    // OpenAI Chat：metadata 仅允许 store=true 时携带；未显式开启存储时丢弃 metadata，
    // 避免上游 400（The 'metadata' parameter is only allowed when 'store' is enabled）
    // 且不静默改变上游存储策略。
    if request.store == Some(true) {
        if let Some(metadata) = &request.metadata {
            object.insert("metadata".to_owned(), Value::Object(metadata.clone()));
        }
    } else if request.metadata.is_some() {
        record_dropped_field(&mut dropped_fields, "metadata");
    }
    if let Some(tier) = request.service_tier {
        object.insert("service_tier".to_owned(), json!(tier.openai_str()));
    }
    object.insert("stream".to_owned(), json!(stream));
    if stream {
        let mut options = match request.stream_options.as_ref() {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        options.insert("include_usage".to_owned(), json!(true));
        object.insert("stream_options".to_owned(), Value::Object(options));
    }
    Ok(BuiltRequest {
        body: Value::Object(object),
        dropped_fields,
    })
}

pub fn parse_response(body: &Value) -> Result<ChatResponse, ProtoError> {
    let object = body
        .as_object()
        .ok_or_else(|| ProtoError::InvalidResponse("response must be a JSON object".to_owned()))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let model = object
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let mut content = Vec::new();
    let mut finish_reason = FinishReason::Stop;
    if let Some(choice) = object
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
    {
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            finish_reason = FinishReason::from_openai(reason);
        }
        if let Some(message) = choice.get("message").and_then(Value::as_object) {
            if let Some(reasoning) = message
                .get("reasoning_content")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
            {
                content.push(ContentBlock::Thinking {
                    thinking: reasoning.to_owned(),
                    signature: None,
                });
            }
            if let Some(text) = extract_response_text(message.get("content")) {
                if !text.is_empty() {
                    content.push(ContentBlock::Text {
                        text,
                        cache_control: None,
                    });
                }
            } else if let Some(refusal) = message
                .get("refusal")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
            {
                content.push(ContentBlock::Text {
                    text: refusal.to_owned(),
                    cache_control: None,
                });
            }
            if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
                for (position, call) in tool_calls.iter().enumerate() {
                    let Some(call_object) = call.as_object() else {
                        continue;
                    };
                    let id = call_object
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("call_{position}"));
                    let Some(function) = call_object.get("function").and_then(Value::as_object)
                    else {
                        continue;
                    };
                    let name = function
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let input = match function.get("arguments") {
                        Some(Value::String(raw)) => parse_tool_arguments(raw),
                        Some(other) => other.clone(),
                        None => json!({}),
                    };
                    content.push(ContentBlock::ToolUse {
                        id,
                        name,
                        input,
                        signature: None,
                    });
                }
            }
        }
    }
    let usage_raw = raw_usage_or_empty(object.get("usage"));
    Ok(ChatResponse {
        id,
        model,
        content,
        finish_reason,
        usage_raw,
    })
}

fn extract_response_text(content: Option<&Value>) -> Option<String> {
    let content = content?;
    if content.is_null() {
        return None;
    }
    let mut text = String::new();
    extract_text_fragments(content, &mut text);
    Some(text)
}

pub fn map_error(http_status: u16, body_text: &str) -> ProtocolError {
    let parsed = serde_json::from_str::<Value>(body_text).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let code = error
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_error_code(http_status).to_owned());
    let error_type = error
        .and_then(|error| error.get("type"))
        .and_then(Value::as_str)
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_error_type(http_status).to_owned());
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_error_message(http_status, body_text));
    let param = error
        .and_then(|error| error.get("param"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    ProtocolError {
        http_status,
        code,
        error_type,
        message,
        param,
    }
}

#[derive(Default)]
pub struct Decoder {
    started: bool,
    finished: bool,
}

impl Decoder {
    fn start(&mut self, id: &str, model: &str, events: &mut Vec<StreamEvent>) {
        if !self.started {
            self.started = true;
            events.push(StreamEvent::MessageStart {
                id: id.to_owned(),
                model: model.to_owned(),
            });
        }
    }
}

impl StreamDecoder for Decoder {
    fn decode(&mut self, data: &str) -> Vec<StreamEvent> {
        let mut events = Vec::new();
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return events;
        }
        if trimmed == "[DONE]" {
            if self.started && !self.finished {
                self.finished = true;
                events.push(StreamEvent::MessageStop {
                    finish_reason: None,
                });
            }
            return events;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return events;
        };
        if value.get("error").is_some() {
            events.push(StreamEvent::Error(map_error(500, trimmed)));
            self.finished = true;
            return events;
        }
        let id = value.get("id").and_then(Value::as_str).unwrap_or("");
        let model = value.get("model").and_then(Value::as_str).unwrap_or("");
        self.start(id, model, &mut events);
        if let Some(usage) = value.get("usage").and_then(non_empty_usage) {
            events.push(StreamEvent::Usage(usage));
        }
        if let Some(choices) = value.get("choices").and_then(Value::as_array) {
            for choice in choices {
                if let Some(delta) = choice.get("delta").and_then(Value::as_object) {
                    if let Some(reasoning) = delta
                        .get("reasoning_content")
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty())
                    {
                        events.push(StreamEvent::ThinkingDelta {
                            thinking: reasoning.to_owned(),
                        });
                    }
                    let text = delta
                        .get("content")
                        .and_then(|content| extract_response_text(Some(content)))
                        .filter(|text| !text.is_empty())
                        .or_else(|| {
                            delta
                                .get("refusal")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                                .map(str::to_owned)
                        });
                    if let Some(text) = text {
                        events.push(StreamEvent::ContentDelta { text });
                    }
                    if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                        for (position, call) in tool_calls.iter().enumerate() {
                            let Some(call_object) = call.as_object() else {
                                continue;
                            };
                            let index = call_object
                                .get("index")
                                .and_then(Value::as_u64)
                                .map(|value| value as usize)
                                .unwrap_or(position);
                            let id = call_object
                                .get("id")
                                .and_then(Value::as_str)
                                .filter(|id| !id.is_empty())
                                .map(str::to_owned);
                            let function = call_object.get("function");
                            let name = function
                                .and_then(|function| function.get("name"))
                                .and_then(Value::as_str)
                                .filter(|name| !name.is_empty())
                                .map(str::to_owned);
                            let arguments_delta = function
                                .and_then(|function| function.get("arguments"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            events.push(StreamEvent::ToolCallDelta {
                                index,
                                id,
                                name,
                                arguments_delta,
                                signature: None,
                            });
                        }
                    }
                }
                if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                    if !self.finished {
                        self.finished = true;
                        events.push(StreamEvent::MessageStop {
                            finish_reason: Some(FinishReason::from_openai(reason)),
                        });
                    }
                }
            }
        }
        events
    }

    fn finish(&mut self) -> Vec<StreamEvent> {
        if self.started && !self.finished {
            self.finished = true;
            vec![StreamEvent::MessageStop {
                finish_reason: None,
            }]
        } else {
            Vec::new()
        }
    }
}

/// 便于外部测试/兼容：OpenAI Chat 协议码常量导出。
pub const PROTOCOL: &str = OPENAI_CHAT;
