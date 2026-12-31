//! Anthropic Messages 上游适配器。

use super::{
    default_error_code, default_error_type, fallback_error_message, normalize_index,
    record_dropped_field, BuiltRequest, StreamDecoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    non_empty_usage, prompt_cache_options_ttl, raw_usage_or_empty, ChatRequest, ChatResponse,
    ContentBlock, FinishReason, ResponseFormat, Role, StreamEvent, SystemBlock, ToolChoice,
    ToolMedia, ANTHROPIC_MESSAGES,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const DEFAULT_ANTHROPIC_MAX_TOKENS: i64 = 32_000;

fn parse_data_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let media_type = meta.split(';').next().filter(|value| !value.is_empty())?;
    Some((media_type, data))
}

fn tool_result_content(content: &str, media: &[ToolMedia]) -> Result<Value, ProtoError> {
    if media.is_empty() {
        return Ok(json!(content));
    }
    let mut parts = Vec::new();
    if !content.is_empty() {
        parts.push(json!({"type": "text", "text": content}));
    }
    for item in media {
        match item {
            ToolMedia::Image { url, .. } => {
                parts.push(json!({"type": "image", "source": image_source(url)}));
            }
            ToolMedia::File {
                filename,
                file_data,
            } => {
                let Some((media_type, data)) = parse_data_url(file_data) else {
                    return Err(ProtoError::unsupported_capability(
                        "tool_media.file_data",
                        ANTHROPIC_MESSAGES,
                    ));
                };
                let mut document = json!({
                    "type": "document",
                    "source": {
                        "type": "base64",
                        "media_type": media_type,
                        "data": data
                    }
                });
                if let Some(filename) = filename {
                    document["title"] = json!(filename);
                }
                parts.push(document);
            }
        }
    }
    Ok(Value::Array(parts))
}

fn tool_result_value_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn orphan_tool_result_text(block: &Map<String, Value>) -> Value {
    let id = block
        .get("tool_use_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let text = tool_result_value_text(block.get("content"));
    let text = if text.is_empty() {
        format!("[Unresolved tool result: {id}]")
    } else {
        text
    };
    json!({"type": "text", "text": text})
}

fn repair_anthropic_messages(mut messages: Vec<Value>) -> Vec<Value> {
    if messages
        .first()
        .and_then(|message| message.get("role"))
        .and_then(Value::as_str)
        != Some("user")
    {
        messages.insert(
            0,
            json!({"role": "user", "content": [{"type": "text", "text": ""}]}),
        );
    }
    let mut prev_tool_use_ids: Vec<String> = Vec::new();
    let mut out: Vec<Value> = Vec::with_capacity(messages.len());
    let mut index = 0usize;
    while index < messages.len() {
        let mut message = messages[index].clone();
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if role == "user" {
            if let Some(blocks) = message.get("content").and_then(Value::as_array).cloned() {
                let mut results = Vec::new();
                let mut others = Vec::new();
                for block in blocks {
                    if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                        let id = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if prev_tool_use_ids.iter().any(|prev| prev == id) {
                            results.push(block);
                        } else if let Some(object) = block.as_object() {
                            others.push(orphan_tool_result_text(object));
                        }
                    } else {
                        others.push(block);
                    }
                }
                let mut rebuilt = results;
                rebuilt.extend(others);
                if rebuilt.is_empty() {
                    rebuilt.push(json!({"type": "text", "text": ""}));
                }
                message["content"] = Value::Array(rebuilt);
            }
        }
        let tool_use_ids: Vec<String> = if role == "assistant" {
            message
                .get("content")
                .and_then(Value::as_array)
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|block| {
                            if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                                block.get("id").and_then(Value::as_str).map(str::to_owned)
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if role == "assistant" && !tool_use_ids.is_empty() {
            let next_is_user = index + 1 < messages.len()
                && messages[index + 1].get("role").and_then(Value::as_str) == Some("user");
            let mut answered = Vec::new();
            if next_is_user {
                if let Some(blocks) = messages[index + 1].get("content").and_then(Value::as_array) {
                    for block in blocks {
                        if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                            if let Some(id) = block.get("tool_use_id").and_then(Value::as_str) {
                                answered.push(id.to_owned());
                            }
                        }
                    }
                }
            }
            let synthesized: Vec<Value> = tool_use_ids
                .iter()
                .filter(|id| !answered.contains(id))
                .map(|id| {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": id,
                        "is_error": true,
                        "content": "Tool call was interrupted before any output was recorded."
                    })
                })
                .collect();
            if !synthesized.is_empty() {
                if next_is_user {
                    let next = &mut messages[index + 1];
                    let mut content = synthesized;
                    if let Some(existing) = next.get("content").and_then(Value::as_array) {
                        content.extend(existing.iter().cloned());
                    }
                    next["content"] = Value::Array(content);
                } else {
                    messages.insert(index + 1, json!({"role": "user", "content": synthesized}));
                }
            }
            prev_tool_use_ids = tool_use_ids;
        } else {
            prev_tool_use_ids.clear();
        }
        out.push(message);
        index += 1;
    }
    out
}

fn image_source(url: &str) -> Value {
    if let Some(rest) = url.strip_prefix("data:") {
        let mut parts = rest.splitn(2, ';');
        let media_type = parts.next().unwrap_or("image/png");
        let data_part = parts.next().unwrap_or("");
        let data = data_part.strip_prefix("base64,").unwrap_or(data_part);
        json!({"type": "base64", "media_type": media_type, "data": data})
    } else {
        json!({"type": "url", "url": url})
    }
}

fn push_message(messages: &mut Vec<Value>, role: &str, blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some(role) {
            if let Some(content) = last.get_mut("content").and_then(Value::as_array_mut) {
                content.extend(blocks);
                return;
            }
        }
    }
    messages.push(json!({"role": role, "content": blocks}));
}

pub fn build_request(
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<BuiltRequest, ProtoError> {
    let mut dropped_fields = Vec::new();
    for key in request.extra.keys() {
        record_dropped_field(&mut dropped_fields, key.clone());
    }
    for field in &request.unsupported_tools {
        record_dropped_field(&mut dropped_fields, field.clone());
    }
    if request.store.is_some() {
        record_dropped_field(&mut dropped_fields, "store");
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
    for message in &request.messages {
        match message.role {
            Role::System | Role::Developer | Role::User | Role::Assistant | Role::Tool => {
                let role = match message.role {
                    Role::Assistant => "assistant",
                    Role::System | Role::Developer => "system",
                    Role::User | Role::Tool => "user",
                };
                let mut blocks: Vec<Value> = Vec::new();
                for block in &message.content {
                    match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } => {
                            let mut part = json!({"type": "text", "text": text});
                            if let Some(marker) = cache_control {
                                part["cache_control"] = marker.anthropic_json(default_ttl);
                            }
                            blocks.push(part);
                        }
                        ContentBlock::Image {
                            url, cache_control, ..
                        } => {
                            let mut part = json!({"type": "image", "source": image_source(url)});
                            if let Some(marker) = cache_control {
                                part["cache_control"] = marker.anthropic_json(default_ttl);
                            }
                            blocks.push(part);
                        }
                        ContentBlock::ToolUse {
                            id, name, input, ..
                        } => {
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": id,
                                "name": name,
                                "input": input
                            }));
                        }
                        ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            media,
                            is_error,
                        } => {
                            let mut result = json!({
                                "type": "tool_result",
                                "tool_use_id": tool_use_id,
                                "content": tool_result_content(content, media)?
                            });
                            if *is_error {
                                result["is_error"] = json!(true);
                            }
                            blocks.push(result);
                        }
                        ContentBlock::Thinking {
                            thinking,
                            signature,
                        } => {
                            blocks.push(json!({
                                "type": "thinking",
                                "thinking": thinking,
                                "signature": signature.clone().unwrap_or_default()
                            }));
                        }
                        ContentBlock::RedactedThinking { data } => {
                            blocks.push(json!({
                                "type": "redacted_thinking",
                                "data": data
                            }));
                        }
                    }
                }
                push_message(&mut messages, role, blocks);
            }
        }
    }

    let thinking = request
        .thinking
        .as_ref()
        .filter(|thinking| thinking.enabled);
    let mut max_tokens = request.max_tokens;
    // Anthropic Messages 要求 `thinking.budget_tokens >= 1024` 且严格小于 `max_tokens`：
    // - 显式 max_tokens <= 1024 无法容纳最小预算：省略 thinking（不报错）；
    // - 显式 max_tokens > 1024 且 budget >= max_tokens：钳制 budget_tokens = max_tokens - 1；
    // - 未显式 max_tokens：默认 32000（预算更大时取 budget + 1024）。
    let thinking_budget = thinking.map(|thinking| {
        thinking
            .effective_budget()
            .unwrap_or_else(|| crate::ir::effort_to_budget("high"))
    });
    if max_tokens.is_none() {
        let needed = thinking_budget
            .map(|budget| budget.saturating_add(1024))
            .unwrap_or(DEFAULT_ANTHROPIC_MAX_TOKENS);
        max_tokens = Some(DEFAULT_ANTHROPIC_MAX_TOKENS.max(needed));
    }
    let thinking_value = thinking.and_then(|_| {
        let budget = thinking_budget.unwrap_or_else(|| crate::ir::effort_to_budget("high"));
        match max_tokens {
            Some(limit) if limit <= 1024 => None,
            Some(limit) => Some(json!({
                "type": "enabled",
                "budget_tokens": budget.min(limit - 1)
            })),
            None => None,
        }
    });
    let thinking_active = thinking_value.is_some();
    object.insert(
        "max_tokens".to_owned(),
        json!(max_tokens.unwrap_or(DEFAULT_ANTHROPIC_MAX_TOKENS)),
    );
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
                        part["cache_control"] = marker.anthropic_json(default_ttl);
                    }
                    part
                })
                .collect();
            object.insert("system".to_owned(), Value::Array(parts));
        } else {
            let system_text = system_blocks
                .iter()
                .map(|block| block.text.clone())
                .collect::<Vec<_>>()
                .join("\n\n");
            object.insert("system".to_owned(), json!(system_text));
        }
    }
    object.insert(
        "messages".to_owned(),
        Value::Array(repair_anthropic_messages(messages)),
    );
    if !request.stop.is_empty() {
        object.insert("stop_sequences".to_owned(), json!(request.stop));
    }
    if let Some(temperature) = request.temperature {
        if !thinking_active {
            object.insert("temperature".to_owned(), json!(temperature));
        } else {
            record_dropped_field(&mut dropped_fields, "temperature");
        }
    }
    if let Some(top_p) = request.top_p {
        if !thinking_active || (0.95..=1.0).contains(&top_p) {
            object.insert("top_p".to_owned(), json!(top_p));
        } else {
            record_dropped_field(&mut dropped_fields, "top_p");
        }
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut item = Map::new();
                item.insert("name".to_owned(), json!(tool.name));
                if let Some(description) = &tool.description {
                    item.insert("description".to_owned(), json!(description));
                }
                item.insert("input_schema".to_owned(), tool.parameters.clone());
                if let Some(strict) = tool.strict {
                    item.insert("strict".to_owned(), json!(strict));
                }
                if let Some(marker) = &tool.cache_control {
                    item.insert(
                        "cache_control".to_owned(),
                        marker.anthropic_json(default_ttl),
                    );
                }
                Value::Object(item)
            })
            .collect();
        object.insert("tools".to_owned(), Value::Array(tools));
    }
    let tool_choice = if thinking_active
        && matches!(
            request.tool_choice.as_ref(),
            Some(ToolChoice::Required | ToolChoice::Tool { .. })
        ) {
        record_dropped_field(&mut dropped_fields, "tool_choice");
        None
    } else {
        request.tool_choice.as_ref()
    };
    if let Some(tool_choice) = tool_choice {
        let mut value = match tool_choice {
            ToolChoice::Auto => json!({"type": "auto"}),
            ToolChoice::None => json!({"type": "none"}),
            ToolChoice::Required => json!({"type": "any"}),
            ToolChoice::Tool { name } => json!({"type": "tool", "name": name}),
        };
        if request.parallel_tool_calls == Some(false) {
            if let Value::Object(choice) = &mut value {
                choice.insert("disable_parallel_tool_use".to_owned(), json!(true));
            }
        }
        object.insert("tool_choice".to_owned(), value);
    } else if request.parallel_tool_calls == Some(false) && !request.tools.is_empty() {
        object.insert(
            "tool_choice".to_owned(),
            json!({"type": "auto", "disable_parallel_tool_use": true}),
        );
    }
    if let Some(thinking_value) = thinking_value {
        object.insert("thinking".to_owned(), thinking_value);
    }
    if let Some(format) = &request.response_format {
        match format {
            ResponseFormat::Text => {}
            ResponseFormat::JsonObject => {
                record_dropped_field(&mut dropped_fields, "response_format");
            }
            ResponseFormat::JsonSchema { schema, .. } => {
                object.insert(
                    "output_config".to_owned(),
                    json!({"format": {"type": "json_schema", "schema": schema.clone()}}),
                );
            }
        }
    }
    if let Some(top_k) = request.top_k {
        if !thinking_active {
            object.insert("top_k".to_owned(), json!(top_k));
        } else {
            record_dropped_field(&mut dropped_fields, "top_k");
        }
    }
    if let Some(tier) = request.service_tier {
        if let Some(value) = tier.anthropic_str() {
            object.insert("service_tier".to_owned(), json!(value));
        } else {
            record_dropped_field(&mut dropped_fields, "service_tier");
        }
    }
    if let Some(metadata) = &request.metadata {
        object.insert("metadata".to_owned(), Value::Object(metadata.clone()));
    }
    object.insert("stream".to_owned(), json!(stream));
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
    if let Some(blocks) = object.get("content").and_then(Value::as_array) {
        for block in blocks {
            let Some(block_object) = block.as_object() else {
                continue;
            };
            match block_object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
            {
                "text" => {
                    if let Some(text) = block_object.get("text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            content.push(ContentBlock::Text {
                                text: text.to_owned(),
                                cache_control: None,
                            });
                        }
                    }
                }
                "thinking" => {
                    let thinking = block_object
                        .get("thinking")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let signature = block_object
                        .get("signature")
                        .and_then(Value::as_str)
                        .filter(|signature| !signature.is_empty())
                        .map(str::to_owned);
                    content.push(ContentBlock::Thinking {
                        thinking,
                        signature,
                    });
                }
                "redacted_thinking" => {
                    if let Some(data) = block_object.get("data").and_then(Value::as_str) {
                        content.push(ContentBlock::RedactedThinking {
                            data: data.to_owned(),
                        });
                    }
                }
                "tool_use" => {
                    let tool_id = block_object
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let name = block_object
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let input = block_object
                        .get("input")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    content.push(ContentBlock::ToolUse {
                        id: tool_id,
                        name,
                        input,
                        signature: None,
                    });
                }
                _ => {}
            }
        }
    }
    let finish_reason = object
        .get("stop_reason")
        .and_then(Value::as_str)
        .map(FinishReason::from_anthropic)
        .unwrap_or(FinishReason::Stop);
    let usage_raw = raw_usage_or_empty(object.get("usage"));
    Ok(ChatResponse {
        id,
        model,
        content,
        finish_reason,
        usage_raw,
    })
}

pub fn map_error(http_status: u16, body_text: &str) -> ProtocolError {
    let parsed = serde_json::from_str::<Value>(body_text).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let error_type = error
        .and_then(|error| error.get("type"))
        .and_then(Value::as_str)
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_error_type(http_status).to_owned());
    let code = error
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if error_type.ends_with("_error") && error_type != default_error_type(http_status) {
                error_type.clone()
            } else {
                default_error_code(http_status).to_owned()
            }
        });
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_error_message(http_status, body_text));
    ProtocolError {
        http_status,
        code,
        error_type,
        message,
        param: None,
    }
}

#[derive(Default)]
pub struct Decoder {
    started: bool,
    finished: bool,
    pending_finish: Option<FinishReason>,
    tool_indices: HashMap<usize, usize>,
    next_tool_index: usize,
}

impl StreamDecoder for Decoder {
    fn decode(&mut self, data: &str) -> Vec<StreamEvent> {
        let mut events = Vec::new();
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return events;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return events;
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "message_start" => {
                if let Some(message) = value.get("message") {
                    let id = message
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let model = message
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if !self.started {
                        self.started = true;
                        events.push(StreamEvent::MessageStart { id, model });
                    }
                    if let Some(usage) = message.get("usage").and_then(non_empty_usage) {
                        events.push(StreamEvent::Usage(usage));
                    }
                }
            }
            "content_block_start" => {
                let raw_index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(block) = value.get("content_block").and_then(Value::as_object) {
                    let block_type = block.get("type").and_then(Value::as_str).unwrap_or("text");
                    match block_type {
                        "text" => {
                            if let Some(text) = block
                                .get("text")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                events.push(StreamEvent::ContentDelta {
                                    text: text.to_owned(),
                                });
                            }
                        }
                        "thinking" => {
                            if let Some(thinking) = block
                                .get("thinking")
                                .and_then(Value::as_str)
                                .filter(|thinking| !thinking.is_empty())
                            {
                                events.push(StreamEvent::ThinkingDelta {
                                    thinking: thinking.to_owned(),
                                });
                            }
                            if let Some(signature) = block
                                .get("signature")
                                .and_then(Value::as_str)
                                .filter(|signature| !signature.is_empty())
                            {
                                events.push(StreamEvent::ThinkingSignatureDelta {
                                    signature: signature.to_owned(),
                                });
                            }
                        }
                        "redacted_thinking" => {
                            if let Some(data) = block.get("data").and_then(Value::as_str) {
                                events.push(StreamEvent::RedactedThinking {
                                    data: data.to_owned(),
                                });
                            }
                        }
                        "tool_use" => {
                            let index = normalize_index(
                                &mut self.tool_indices,
                                &mut self.next_tool_index,
                                raw_index,
                            );
                            let id = block
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            let name = block
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            let arguments_delta = match block.get("input") {
                                Some(Value::Object(object)) if object.is_empty() => String::new(),
                                Some(value) if !value.is_null() => value.to_string(),
                                _ => String::new(),
                            };
                            events.push(StreamEvent::ToolCallDelta {
                                index,
                                id: Some(id),
                                name: Some(name),
                                arguments_delta,
                                signature: None,
                            });
                        }
                        _ => {}
                    }
                }
            }
            "content_block_delta" => {
                let raw_index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(delta) = value.get("delta").and_then(Value::as_object) {
                    match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                        "text_delta" => {
                            if let Some(text) = delta
                                .get("text")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                events.push(StreamEvent::ContentDelta {
                                    text: text.to_owned(),
                                });
                            }
                        }
                        "thinking_delta" => {
                            if let Some(thinking) = delta
                                .get("thinking")
                                .and_then(Value::as_str)
                                .filter(|thinking| !thinking.is_empty())
                            {
                                events.push(StreamEvent::ThinkingDelta {
                                    thinking: thinking.to_owned(),
                                });
                            }
                        }
                        "signature_delta" => {
                            if let Some(signature) = delta
                                .get("signature")
                                .and_then(Value::as_str)
                                .filter(|signature| !signature.is_empty())
                            {
                                events.push(StreamEvent::ThinkingSignatureDelta {
                                    signature: signature.to_owned(),
                                });
                            }
                        }
                        "input_json_delta" => {
                            if let Some(partial) = delta
                                .get("partial_json")
                                .and_then(Value::as_str)
                                .filter(|partial| !partial.is_empty())
                            {
                                let index = normalize_index(
                                    &mut self.tool_indices,
                                    &mut self.next_tool_index,
                                    raw_index,
                                );
                                events.push(StreamEvent::ToolCallDelta {
                                    index,
                                    id: None,
                                    name: None,
                                    arguments_delta: partial.to_owned(),
                                    signature: None,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            "message_delta" => {
                if let Some(reason) = value
                    .get("delta")
                    .and_then(|delta| delta.get("stop_reason"))
                    .and_then(Value::as_str)
                {
                    self.pending_finish = Some(FinishReason::from_anthropic(reason));
                }
                if let Some(usage) = value.get("usage").and_then(non_empty_usage) {
                    events.push(StreamEvent::Usage(usage));
                }
            }
            "message_stop" => {
                if !self.finished {
                    self.finished = true;
                    events.push(StreamEvent::MessageStop {
                        finish_reason: self.pending_finish.take(),
                    });
                }
            }
            "error" => {
                events.push(StreamEvent::Error(map_error(500, trimmed)));
                self.finished = true;
            }
            _ => {}
        }
        events
    }

    fn finish(&mut self) -> Vec<StreamEvent> {
        if self.started && !self.finished {
            self.finished = true;
            vec![StreamEvent::MessageStop {
                finish_reason: self.pending_finish.take(),
            }]
        } else {
            Vec::new()
        }
    }
}
