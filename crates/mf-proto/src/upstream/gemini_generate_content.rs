//! Gemini generateContent 上游适配器（`POST /v1beta/models/{model}:generateContent`）。

use super::{
    default_error_code, default_error_type, fallback_error_message, record_dropped_field,
    BuiltRequest, StreamDecoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    effort_to_budget, non_empty_usage, ChatRequest, ChatResponse, ContentBlock, FinishReason,
    ResponseFormat, Role, StreamEvent, ToolChoice, ToolMedia, GEMINI_GENERATE_CONTENT,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const PROTOCOL: &str = GEMINI_GENERATE_CONTENT;
/// 上游端点模板（`{model}` 由网关按路由目标替换；流式使用 `:streamGenerateContent?alt=sse`）。
pub const ENDPOINT_SUFFIX: &str = "v1beta/models/{model}:generateContent";

fn is_gemini_3_model(model: &str) -> bool {
    model.trim().to_ascii_lowercase().contains("gemini-3")
}

fn parse_data_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    if !meta
        .split(';')
        .any(|part| part.eq_ignore_ascii_case("base64"))
    {
        return None;
    }
    let mime = meta.split(';').next().filter(|mime| !mime.is_empty())?;
    Some((mime, data))
}

fn function_args(input: &Value) -> Value {
    if input.is_object() {
        input.clone()
    } else if input.is_null() {
        json!({})
    } else {
        json!({"value": input})
    }
}

fn image_part(url: &str) -> Value {
    if let Some((mime, data)) = parse_data_url(url) {
        return json!({"inlineData": {"mimeType": mime, "data": data}});
    }
    json!({"fileData": {"fileUri": url}})
}

fn function_response_value(content: &str, is_error: bool) -> Value {
    if is_error {
        return json!({"error": content});
    }
    match serde_json::from_str::<Value>(content) {
        Ok(Value::Object(object)) => Value::Object(object),
        Ok(Value::Null) | Err(_) => json!({"result": content}),
        Ok(other) => json!({"result": other}),
    }
}

fn function_response_part(
    tool_use_id: &str,
    content: &str,
    is_error: bool,
    tool_names: &HashMap<String, String>,
) -> Value {
    let mut name = tool_names
        .get(tool_use_id)
        .cloned()
        .unwrap_or_else(|| tool_use_id.to_owned());
    if name.is_empty() {
        name = "tool".to_owned();
    }
    json!({
        "functionResponse": {
            "name": name,
            "response": function_response_value(content, is_error)
        }
    })
}

fn push_content(contents: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = contents.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some(role) {
            if let Some(existing) = last.get_mut("parts").and_then(Value::as_array_mut) {
                existing.extend(parts);
                return;
            }
        }
    }
    contents.push(json!({"role": role, "parts": parts}));
}

fn push_system_block(parts: &mut Vec<Value>, text: &str) {
    if !text.is_empty() {
        parts.push(json!({"text": text}));
    }
}

fn flush_tool_media(contents: &mut Vec<Value>, pending: &mut Vec<Value>) {
    if pending.is_empty() {
        return;
    }
    let mut parts = vec![json!({
        "text": "Attachments returned by the preceding tool call(s):"
    })];
    parts.append(pending);
    push_content(contents, "user", parts);
}

fn content_parts(
    blocks: &[ContentBlock],
    role: &str,
    tool_names: &HashMap<String, String>,
    dropped_fields: &mut Vec<String>,
    media_relay: &mut Vec<Value>,
) -> Vec<Value> {
    let mut parts = Vec::new();
    for block in blocks {
        match block {
            ContentBlock::Text {
                text,
                cache_control,
            } => {
                if cache_control.is_some() {
                    record_dropped_field(dropped_fields, "cache_control");
                }
                if !text.is_empty() {
                    parts.push(json!({"text": text}));
                }
            }
            ContentBlock::Image {
                url, cache_control, ..
            } => {
                if cache_control.is_some() {
                    record_dropped_field(dropped_fields, "cache_control");
                }
                parts.push(image_part(url));
            }
            ContentBlock::ToolUse {
                name,
                input,
                signature,
                ..
            } => {
                if role == "model" {
                    let mut part = Map::new();
                    part.insert(
                        "functionCall".to_owned(),
                        json!({
                            "name": name,
                            "args": function_args(input)
                        }),
                    );
                    if let Some(signature) = signature {
                        part.insert("thoughtSignature".to_owned(), json!(signature));
                    }
                    parts.push(Value::Object(part));
                } else {
                    record_dropped_field(dropped_fields, "messages[].tool_use");
                }
            }
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                media,
                is_error,
            } => {
                parts.push(function_response_part(
                    tool_use_id,
                    content,
                    *is_error,
                    tool_names,
                ));
                for item in media {
                    match item {
                        ToolMedia::Image { url, .. } => media_relay.push(image_part(url)),
                        ToolMedia::File { file_data, .. } => {
                            media_relay.push(image_part(file_data))
                        }
                    }
                }
            }
            ContentBlock::Thinking {
                thinking,
                signature,
            } => {
                let mut part = Map::new();
                part.insert("text".to_owned(), json!(thinking));
                part.insert("thought".to_owned(), json!(true));
                if let Some(signature) = signature {
                    part.insert("thoughtSignature".to_owned(), json!(signature));
                }
                parts.push(Value::Object(part));
            }
            ContentBlock::RedactedThinking { .. } => {}
        }
    }
    parts
}

fn thinking_config(request: &ChatRequest, upstream_model: &str) -> Option<Value> {
    let thinking = request.thinking.as_ref()?.clone();
    if !thinking.enabled {
        return None;
    }
    let mut config = Map::new();
    config.insert("includeThoughts".to_owned(), json!(true));
    let effort = thinking.effective_effort();
    if is_gemini_3_model(upstream_model) {
        let level = match effort.as_deref() {
            Some("low") => "low",
            Some("medium") => "medium",
            _ => "high",
        };
        config.insert("thinkingLevel".to_owned(), json!(level));
    } else if let Some(budget) = thinking.budget_tokens.filter(|budget| *budget > 0) {
        config.insert("thinkingBudget".to_owned(), json!(budget));
    } else {
        config.insert(
            "thinkingBudget".to_owned(),
            json!(effort_to_budget(effort.as_deref().unwrap_or("high"))),
        );
    }
    Some(Value::Object(config))
}

pub fn build_request(
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<BuiltRequest, ProtoError> {
    let _ = stream;
    let mut dropped_fields = Vec::new();
    for key in request.extra.keys() {
        record_dropped_field(&mut dropped_fields, key.clone());
    }
    for field in &request.unsupported_tools {
        record_dropped_field(&mut dropped_fields, field.clone());
    }
    if request.metadata.is_some() {
        record_dropped_field(&mut dropped_fields, "metadata");
    }
    if request.store.is_some() {
        record_dropped_field(&mut dropped_fields, "store");
    }
    if request.service_tier.is_some() {
        record_dropped_field(&mut dropped_fields, "service_tier");
    }
    if request.prompt_cache_options.is_some() {
        record_dropped_field(&mut dropped_fields, "prompt_cache_options");
    }
    if request.prompt_cache_key.is_some() {
        record_dropped_field(&mut dropped_fields, "prompt_cache_key");
    }
    if request.stream_options.is_some() {
        record_dropped_field(&mut dropped_fields, "stream_options");
    }
    if request.parallel_tool_calls == Some(false) {
        record_dropped_field(&mut dropped_fields, "parallel_tool_calls");
    }

    let mut tool_names: HashMap<String, String> = HashMap::new();
    for message in &request.messages {
        for block in &message.content {
            if let ContentBlock::ToolUse { id, name, .. } = block {
                if !id.is_empty() {
                    tool_names.insert(id.clone(), name.clone());
                }
            }
        }
    }

    let mut object = Map::new();

    let mut system_parts: Vec<Value> = Vec::new();
    for block in &request.system {
        if block.cache_control.is_some() {
            record_dropped_field(&mut dropped_fields, "cache_control");
        }
        push_system_block(&mut system_parts, &block.text);
    }

    let mut contents: Vec<Value> = Vec::new();
    let mut media_relay: Vec<Value> = Vec::new();
    for message in &request.messages {
        if message.role != Role::Tool && !media_relay.is_empty() {
            flush_tool_media(&mut contents, &mut media_relay);
        }
        match message.role {
            Role::System | Role::Developer => {
                for block in &message.content {
                    match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } => {
                            if cache_control.is_some() {
                                record_dropped_field(&mut dropped_fields, "cache_control");
                            }
                            push_system_block(&mut system_parts, text);
                        }
                        _ => record_dropped_field(&mut dropped_fields, "system.non_text"),
                    }
                }
            }
            Role::User => {
                let parts = content_parts(
                    &message.content,
                    "user",
                    &tool_names,
                    &mut dropped_fields,
                    &mut media_relay,
                );
                push_content(&mut contents, "user", parts);
            }
            Role::Tool => {
                let parts = content_parts(
                    &message.content,
                    "user",
                    &tool_names,
                    &mut dropped_fields,
                    &mut media_relay,
                );
                push_content(&mut contents, "user", parts);
            }
            Role::Assistant => {
                let parts = content_parts(
                    &message.content,
                    "model",
                    &tool_names,
                    &mut dropped_fields,
                    &mut media_relay,
                );
                push_content(&mut contents, "model", parts);
            }
        }
    }
    flush_tool_media(&mut contents, &mut media_relay);
    if !system_parts.is_empty() {
        object.insert(
            "systemInstruction".to_owned(),
            json!({"parts": system_parts}),
        );
    }
    object.insert("contents".to_owned(), Value::Array(contents));

    if !request.tools.is_empty() {
        let declarations: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                let mut declaration = Map::new();
                declaration.insert("name".to_owned(), json!(tool.name));
                if let Some(description) = &tool.description {
                    declaration.insert("description".to_owned(), json!(description));
                }
                declaration.insert("parameters".to_owned(), tool.parameters.clone());
                if tool.strict.is_some() {
                    record_dropped_field(&mut dropped_fields, "tools[].strict");
                }
                if tool.cache_control.is_some() {
                    record_dropped_field(&mut dropped_fields, "cache_control");
                }
                Value::Object(declaration)
            })
            .collect();
        object.insert(
            "tools".to_owned(),
            json!([{"functionDeclarations": declarations}]),
        );
    }

    if let Some(tool_choice) = &request.tool_choice {
        let calling = match tool_choice {
            ToolChoice::Auto => json!({"mode": "AUTO"}),
            ToolChoice::None => json!({"mode": "NONE"}),
            ToolChoice::Required => json!({"mode": "ANY"}),
            ToolChoice::Tool { name } => {
                json!({"mode": "ANY", "allowedFunctionNames": [name]})
            }
        };
        object.insert(
            "toolConfig".to_owned(),
            json!({"functionCallingConfig": calling}),
        );
    }

    let mut generation = Map::new();
    if let Some(temperature) = request.temperature {
        generation.insert("temperature".to_owned(), json!(temperature));
    }
    if let Some(top_p) = request.top_p {
        generation.insert("topP".to_owned(), json!(top_p));
    }
    if let Some(top_k) = request.top_k {
        generation.insert("topK".to_owned(), json!(top_k));
    }
    if let Some(max_tokens) = request.max_tokens {
        generation.insert("maxOutputTokens".to_owned(), json!(max_tokens));
    }
    if !request.stop.is_empty() {
        generation.insert("stopSequences".to_owned(), json!(request.stop));
    }
    if let Some(config) = thinking_config(request, upstream_model) {
        generation.insert("thinkingConfig".to_owned(), config);
    }
    if let Some(format) = &request.response_format {
        match format {
            ResponseFormat::Text => {}
            ResponseFormat::JsonObject => {
                generation.insert("responseMimeType".to_owned(), json!("application/json"));
            }
            ResponseFormat::JsonSchema { schema, .. } => {
                generation.insert("responseMimeType".to_owned(), json!("application/json"));
                generation.insert("responseJsonSchema".to_owned(), schema.clone());
            }
        }
    }
    if !generation.is_empty() {
        object.insert("generationConfig".to_owned(), Value::Object(generation));
    }

    Ok(BuiltRequest {
        body: Value::Object(object),
        dropped_fields,
    })
}

fn parse_part(part: &Value, content: &mut Vec<ContentBlock>, call_index: &mut usize) {
    let Some(object) = part.as_object() else {
        return;
    };
    let thought = object
        .get("thought")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let signature = object
        .get("thoughtSignature")
        .or_else(|| object.get("thought_signature"))
        .and_then(Value::as_str)
        .filter(|signature| !signature.is_empty())
        .map(str::to_owned);
    if let Some(call) = object
        .get("functionCall")
        .or_else(|| object.get("function_call"))
        .and_then(Value::as_object)
    {
        let name = call
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let id = call
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                let id = format!("call_{}", *call_index);
                *call_index += 1;
                id
            });
        let input = call.get("args").cloned().unwrap_or_else(|| json!({}));
        content.push(ContentBlock::ToolUse {
            id,
            name,
            input,
            signature,
        });
        return;
    }
    if let Some(inline) = object
        .get("inlineData")
        .or_else(|| object.get("inline_data"))
        .and_then(Value::as_object)
    {
        let mime = inline
            .get("mimeType")
            .or_else(|| inline.get("mime_type"))
            .and_then(Value::as_str)
            .filter(|mime| !mime.is_empty())
            .unwrap_or("application/octet-stream");
        if let Some(data) = inline.get("data").and_then(Value::as_str) {
            content.push(ContentBlock::Image {
                url: format!("data:{mime};base64,{data}"),
                detail: None,
                cache_control: None,
            });
        }
        return;
    }
    if let Some(file) = object
        .get("fileData")
        .or_else(|| object.get("file_data"))
        .and_then(Value::as_object)
    {
        if let Some(uri) = file
            .get("fileUri")
            .or_else(|| file.get("file_uri"))
            .and_then(Value::as_str)
        {
            content.push(ContentBlock::Image {
                url: uri.to_owned(),
                detail: None,
                cache_control: None,
            });
        }
        return;
    }
    if let Some(text) = object.get("text").and_then(Value::as_str) {
        if thought {
            content.push(ContentBlock::Thinking {
                thinking: text.to_owned(),
                signature,
            });
        } else if text.is_empty() {
            if let Some(signature) = signature {
                content.push(ContentBlock::Thinking {
                    thinking: String::new(),
                    signature: Some(signature),
                });
            }
        } else {
            content.push(ContentBlock::Text {
                text: text.to_owned(),
                cache_control: None,
            });
        }
        return;
    }
    if let Some(signature) = signature {
        content.push(ContentBlock::Thinking {
            thinking: String::new(),
            signature: Some(signature),
        });
    }
}

pub fn parse_response(body: &Value) -> Result<ChatResponse, ProtoError> {
    let object = body
        .as_object()
        .ok_or_else(|| ProtoError::InvalidResponse("response must be a JSON object".to_owned()))?;
    let mut content = Vec::new();
    let mut finish_reason = FinishReason::Stop;
    let mut call_index = 0usize;
    let mut candidate_found = false;
    if let Some(candidate) = object
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .and_then(Value::as_object)
    {
        candidate_found = true;
        if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
            finish_reason = FinishReason::from_gemini(reason);
        }
        if let Some(parts) = candidate
            .get("content")
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
        {
            for part in parts {
                parse_part(part, &mut content, &mut call_index);
            }
        }
    }
    if !candidate_found
        && body
            .pointer("/promptFeedback/blockReason")
            .and_then(Value::as_str)
            .is_some()
    {
        finish_reason = FinishReason::ContentFilter;
    }
    let id = object
        .get("responseId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let model = object
        .get("modelVersion")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let usage_raw = object
        .get("usageMetadata")
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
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
    let code = error
        .and_then(|error| error.get("status"))
        .and_then(Value::as_str)
        .filter(|status| !status.is_empty())
        .map(|status| status.to_ascii_lowercase())
        .unwrap_or_else(|| default_error_code(http_status).to_owned());
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_error_message(http_status, body_text));
    ProtocolError {
        http_status,
        code,
        error_type: default_error_type(http_status).to_owned(),
        message,
        param: None,
    }
}

#[derive(Default)]
pub struct Decoder {
    started: bool,
    finished: bool,
    next_tool_index: usize,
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
        let id = value
            .get("responseId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let model = value
            .get("modelVersion")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !self.started {
            self.started = true;
            events.push(StreamEvent::MessageStart {
                id: id.to_owned(),
                model: model.to_owned(),
            });
        }
        if let Some(usage) = value.get("usageMetadata").and_then(non_empty_usage) {
            events.push(StreamEvent::Usage(usage));
        }
        if let Some(candidate) = value
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|candidates| candidates.first())
            .and_then(Value::as_object)
        {
            if let Some(parts) = candidate
                .get("content")
                .and_then(|content| content.get("parts"))
                .and_then(Value::as_array)
            {
                for part in parts {
                    let Some(part_object) = part.as_object() else {
                        continue;
                    };
                    let thought = part_object
                        .get("thought")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let signature = part_object
                        .get("thoughtSignature")
                        .or_else(|| part_object.get("thought_signature"))
                        .and_then(Value::as_str)
                        .filter(|signature| !signature.is_empty());
                    if let Some(call) = part_object
                        .get("functionCall")
                        .or_else(|| part_object.get("function_call"))
                        .and_then(Value::as_object)
                    {
                        let name = call
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let call_id = call
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|id| !id.is_empty())
                            .map(str::to_owned);
                        let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
                        let index = self.next_tool_index;
                        self.next_tool_index += 1;
                        events.push(StreamEvent::ToolCallDelta {
                            index,
                            id: call_id,
                            name: Some(name),
                            arguments_delta: args.to_string(),
                            signature: signature.map(str::to_owned),
                        });
                        continue;
                    }
                    if let Some(text) = part_object.get("text").and_then(Value::as_str) {
                        if thought {
                            if !text.is_empty() {
                                events.push(StreamEvent::ThinkingDelta {
                                    thinking: text.to_owned(),
                                });
                            }
                        } else if !text.is_empty() {
                            events.push(StreamEvent::ContentDelta {
                                text: text.to_owned(),
                            });
                        }
                        if thought || text.is_empty() {
                            if let Some(signature) = signature {
                                events.push(StreamEvent::ThinkingSignatureDelta {
                                    signature: signature.to_owned(),
                                });
                            }
                        }
                    } else if let Some(signature) = signature {
                        events.push(StreamEvent::ThinkingSignatureDelta {
                            signature: signature.to_owned(),
                        });
                    }
                }
            }
            if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                if !self.finished {
                    self.finished = true;
                    events.push(StreamEvent::MessageStop {
                        finish_reason: Some(FinishReason::from_gemini(reason)),
                    });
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
