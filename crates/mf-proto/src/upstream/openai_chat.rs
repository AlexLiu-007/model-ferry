//! OpenAI Chat 上游适配器。

use super::{default_error_code, default_error_type, fallback_error_message, StreamDecoder};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    arguments_to_string, extract_text_fragments, non_empty_usage, parse_tool_arguments,
    raw_usage_or_empty, ChatRequest, ChatResponse, ContentBlock, FinishReason, Role, StreamEvent,
    ToolChoice, OPENAI_CHAT,
};
use serde_json::{json, Map, Value};

pub fn build_request(
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<Value, ProtoError> {
    let mut object = Map::new();
    object.insert("model".to_owned(), json!(upstream_model));

    let mut system_parts: Vec<String> = Vec::new();
    if let Some(system) = request
        .system
        .as_ref()
        .filter(|system| !system.trim().is_empty())
    {
        system_parts.push(system.clone());
    }
    let mut messages: Vec<Value> = Vec::new();
    for message in &request.messages {
        match message.role {
            Role::System | Role::Developer => {
                for block in &message.content {
                    if let ContentBlock::Text { text } = block {
                        system_parts.push(text.clone());
                    }
                }
            }
            Role::Tool => {
                for block in &message.content {
                    if let ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        ..
                    } = block
                    {
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": tool_use_id,
                            "content": content
                        }));
                    }
                }
            }
            Role::User | Role::Assistant => {
                let mut message_object = Map::new();
                message_object.insert("role".to_owned(), json!(message.role.as_str()));
                let mut text = String::new();
                let mut parts: Vec<Value> = Vec::new();
                let mut has_image = false;
                let mut tool_calls: Vec<Value> = Vec::new();
                let mut reasoning = String::new();
                for block in &message.content {
                    match block {
                        ContentBlock::Text { text: part } => {
                            text.push_str(part);
                            parts.push(json!({"type": "text", "text": part}));
                        }
                        ContentBlock::Image { url, detail } => {
                            has_image = true;
                            let mut image_url = json!({"url": url});
                            if let Some(detail) = detail {
                                image_url["detail"] = json!(detail);
                            }
                            parts.push(json!({"type": "image_url", "image_url": image_url}));
                        }
                        ContentBlock::ToolUse { id, name, input } => {
                            tool_calls.push(json!({
                                "id": id,
                                "type": "function",
                                "function": {
                                    "name": name,
                                    "arguments": arguments_to_string(input)
                                }
                            }));
                        }
                        ContentBlock::Thinking { thinking, .. } => reasoning.push_str(thinking),
                        ContentBlock::ToolResult { .. } => {}
                    }
                }
                if has_image {
                    message_object.insert("content".to_owned(), Value::Array(parts));
                } else if tool_calls.is_empty() || !text.is_empty() {
                    message_object.insert("content".to_owned(), json!(text));
                } else {
                    message_object.insert("content".to_owned(), Value::Null);
                }
                if !tool_calls.is_empty() {
                    message_object.insert("tool_calls".to_owned(), Value::Array(tool_calls));
                }
                if !reasoning.is_empty() {
                    message_object.insert("reasoning_content".to_owned(), json!(reasoning));
                }
                messages.push(Value::Object(message_object));
            }
        }
    }
    if !system_parts.is_empty() {
        messages.insert(
            0,
            json!({"role": "system", "content": system_parts.join("\n\n")}),
        );
    }
    object.insert("messages".to_owned(), Value::Array(messages));
    if let Some(max_tokens) = request.max_tokens {
        object.insert("max_tokens".to_owned(), json!(max_tokens));
    }
    if let Some(temperature) = request.temperature {
        object.insert("temperature".to_owned(), json!(temperature));
    }
    if let Some(top_p) = request.top_p {
        object.insert("top_p".to_owned(), json!(top_p));
    }
    if !request.stop.is_empty() {
        if request.stop.len() == 1 {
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
                json!({"type": "function", "function": Value::Object(function)})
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
    if let Some(thinking) = &request.thinking {
        if let Some(effort) = thinking.effective_effort() {
            object.insert("reasoning_effort".to_owned(), json!(effort));
        }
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
                    content.push(ContentBlock::Text { text });
                }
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
                    content.push(ContentBlock::ToolUse { id, name, input });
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
                    if let Some(content) = delta.get("content") {
                        if let Some(text) = extract_response_text(Some(content)) {
                            if !text.is_empty() {
                                events.push(StreamEvent::ContentDelta { text });
                            }
                        }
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
