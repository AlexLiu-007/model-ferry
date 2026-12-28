//! Anthropic Messages 上游适配器。

use super::{
    default_error_code, default_error_type, fallback_error_message, normalize_index, StreamDecoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    non_empty_usage, prompt_cache_options_ttl, raw_usage_or_empty, ChatRequest, ChatResponse,
    ContentBlock, FinishReason, ResponseFormat, Role, StreamEvent, SystemBlock, ToolChoice,
    ANTHROPIC_MESSAGES,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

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
) -> Result<Value, ProtoError> {
    if let Some((key, _)) = request.extra.iter().next() {
        return Err(ProtoError::unsupported_capability(key, ANTHROPIC_MESSAGES));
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
                        ContentBlock::ToolUse { id, name, input } => {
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
                            is_error,
                        } => {
                            let mut result = json!({
                                "type": "tool_result",
                                "tool_use_id": tool_use_id,
                                "content": content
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
    // - 未显式 max_tokens：max_tokens = budget + 1024。
    let thinking_value = thinking.and_then(|thinking| {
        let budget = thinking
            .effective_budget()
            .unwrap_or_else(|| crate::ir::effort_to_budget("high"));
        let budget_tokens = match max_tokens {
            Some(limit) if limit <= 1024 => return None,
            Some(limit) => budget.min(limit - 1),
            None => {
                max_tokens = Some(budget + 1024);
                budget
            }
        };
        Some(json!({"type": "enabled", "budget_tokens": budget_tokens}))
    });
    object.insert("max_tokens".to_owned(), json!(max_tokens.unwrap_or(1024)));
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
    object.insert("messages".to_owned(), Value::Array(messages));
    if !request.stop.is_empty() {
        object.insert("stop_sequences".to_owned(), json!(request.stop));
    }
    if let Some(temperature) = request.temperature {
        object.insert("temperature".to_owned(), json!(temperature));
    }
    if let Some(top_p) = request.top_p {
        object.insert("top_p".to_owned(), json!(top_p));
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
    if let Some(tool_choice) = &request.tool_choice {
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
                return Err(ProtoError::unsupported_capability(
                    "response_format=json_object",
                    ANTHROPIC_MESSAGES,
                ))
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
        object.insert("top_k".to_owned(), json!(top_k));
    }
    if let Some(tier) = request.service_tier {
        let Some(value) = tier.anthropic_str() else {
            return Err(ProtoError::unsupported_capability(
                "service_tier",
                ANTHROPIC_MESSAGES,
            ));
        };
        object.insert("service_tier".to_owned(), json!(value));
    }
    if let Some(metadata) = &request.metadata {
        object.insert("metadata".to_owned(), Value::Object(metadata.clone()));
    }
    object.insert("stream".to_owned(), json!(stream));
    Ok(Value::Object(object))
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
