//! OpenAI Responses 上游适配器。

use super::{
    default_error_code, default_error_type, fallback_error_message, normalize_index,
    record_dropped_field, BuiltRequest, StreamDecoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    arguments_to_string, non_empty_usage, parse_encrypted_reasoning, parse_tool_arguments,
    prompt_cache_options_ttl, raw_usage_or_empty, redacted_thinking_carrier,
    thinking_signature_carrier, ChatRequest, ChatResponse, ContentBlock, EncryptedReasoning,
    FinishReason, ResponseFormat, Role, StreamEvent, SystemBlock, ToolChoice, ToolMedia,
};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

fn flush_message_parts(input: &mut Vec<Value>, parts: &mut Vec<Value>, role: &str) {
    if !parts.is_empty() {
        input.push(json!({
            "type": "message",
            "role": role,
            "content": std::mem::take(parts)
        }));
    }
}

fn responses_tool_output(content: &str, media: &[ToolMedia]) -> Value {
    if media.is_empty() {
        return json!(content);
    }
    let mut parts = Vec::new();
    if !content.is_empty() {
        parts.push(json!({"type": "input_text", "text": content}));
    }
    for item in media {
        match item {
            ToolMedia::Image { url, detail } => {
                let mut image = json!({"type": "input_image", "image_url": url});
                if let Some(detail) = detail {
                    image["detail"] = json!(detail);
                }
                parts.push(image);
            }
            ToolMedia::File {
                filename,
                file_data,
            } => {
                let mut file = json!({"type": "input_file", "file_data": file_data});
                if let Some(filename) = filename {
                    file["filename"] = json!(filename);
                }
                parts.push(file);
            }
        }
    }
    Value::Array(parts)
}

pub fn build_request(
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<BuiltRequest, ProtoError> {
    let mut dropped_fields = Vec::new();
    if !request.stop.is_empty() {
        record_dropped_field(&mut dropped_fields, "stop");
    }
    if request.top_k.is_some() {
        record_dropped_field(&mut dropped_fields, "top_k");
    }
    for key in request.extra.keys() {
        record_dropped_field(&mut dropped_fields, key.clone());
    }
    for field in &request.unsupported_tools {
        record_dropped_field(&mut dropped_fields, field.clone());
    }
    let default_ttl = prompt_cache_options_ttl(request.prompt_cache_options.as_ref());
    let system_blocks: Vec<SystemBlock> = request
        .system
        .iter()
        .filter(|block| !block.text.trim().is_empty() || block.cache_control.is_some())
        .cloned()
        .collect();
    let mut instructions_parts: Vec<String> = Vec::new();
    let mut input: Vec<Value> = Vec::new();
    if system_blocks
        .iter()
        .any(|block| block.cache_control.is_some())
    {
        let parts: Vec<Value> = system_blocks
            .iter()
            .map(|block| {
                let mut part = json!({"type": "input_text", "text": block.text});
                if let Some(marker) = &block.cache_control {
                    part["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                }
                part
            })
            .collect();
        if !parts.is_empty() {
            input.push(json!({
                "type": "message",
                "role": "developer",
                "content": parts
            }));
        }
    } else {
        instructions_parts = system_blocks
            .iter()
            .map(|block| block.text.clone())
            .collect::<Vec<_>>();
    }
    for message in &request.messages {
        match message.role {
            Role::System | Role::Developer => {
                let parts: Vec<Value> = message
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } if !text.trim().is_empty() || cache_control.is_some() => {
                            let mut part = json!({"type": "input_text", "text": text});
                            if let Some(marker) = cache_control {
                                part["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                            }
                            Some(part)
                        }
                        _ => None,
                    })
                    .collect();
                if !parts.is_empty() {
                    input.push(json!({
                        "type": "message",
                        "role": "developer",
                        "content": parts
                    }));
                }
            }
            Role::User => {
                let mut parts: Vec<Value> = Vec::new();
                for block in &message.content {
                    match block {
                        ContentBlock::Text {
                            text,
                            cache_control,
                        } => {
                            let mut part = json!({"type": "input_text", "text": text});
                            if let Some(marker) = cache_control {
                                part["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                            }
                            parts.push(part);
                        }
                        ContentBlock::Image {
                            url,
                            detail,
                            cache_control,
                        } => {
                            let mut image = json!({"type": "input_image", "image_url": url});
                            if let Some(detail) = detail {
                                image["detail"] = json!(detail);
                            }
                            if let Some(marker) = cache_control {
                                image["prompt_cache_breakpoint"] = marker.openai_json(default_ttl);
                            }
                            parts.push(image);
                        }
                        ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            media,
                            ..
                        } => {
                            flush_message_parts(&mut input, &mut parts, "user");
                            input.push(json!({
                                "type": "function_call_output",
                                "call_id": tool_use_id,
                                "output": responses_tool_output(content, media)
                            }));
                        }
                        _ => {}
                    }
                }
                flush_message_parts(&mut input, &mut parts, "user");
            }
            Role::Assistant => {
                let mut parts: Vec<Value> = Vec::new();
                for block in &message.content {
                    match block {
                        ContentBlock::Text { text, .. } => {
                            parts.push(json!({"type": "output_text", "text": text}));
                        }
                        ContentBlock::Thinking {
                            thinking,
                            signature,
                        } => {
                            flush_message_parts(&mut input, &mut parts, "assistant");
                            let mut item = json!({
                                "type": "reasoning",
                                "summary": [{"type": "summary_text", "text": thinking}]
                            });
                            if let Some(signature) = signature
                                .as_deref()
                                .filter(|signature| !signature.is_empty())
                            {
                                item["encrypted_content"] =
                                    json!(thinking_signature_carrier(signature));
                            }
                            input.push(item);
                        }
                        ContentBlock::RedactedThinking { data } => {
                            flush_message_parts(&mut input, &mut parts, "assistant");
                            input.push(json!({
                                "type": "reasoning",
                                "summary": [],
                                "encrypted_content": redacted_thinking_carrier(data)
                            }));
                        }
                        ContentBlock::ToolUse {
                            id,
                            name,
                            input: args,
                            ..
                        } => {
                            flush_message_parts(&mut input, &mut parts, "assistant");
                            input.push(json!({
                                "type": "function_call",
                                "call_id": id,
                                "name": name,
                                "arguments": arguments_to_string(args)
                            }));
                        }
                        _ => {}
                    }
                }
                flush_message_parts(&mut input, &mut parts, "assistant");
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
                        input.push(json!({
                            "type": "function_call_output",
                            "call_id": tool_use_id,
                            "output": responses_tool_output(content, media)
                        }));
                    }
                }
            }
        }
    }

    let mut object = Map::new();
    object.insert("model".to_owned(), json!(upstream_model));
    if !instructions_parts.is_empty() {
        object.insert(
            "instructions".to_owned(),
            json!(instructions_parts.join("\n\n")),
        );
    }
    object.insert("input".to_owned(), Value::Array(input));
    if let Some(options) = &request.prompt_cache_options {
        object.insert("prompt_cache_options".to_owned(), options.clone());
    }
    if let Some(key) = &request.prompt_cache_key {
        object.insert("prompt_cache_key".to_owned(), json!(key));
    }
    if let Some(max_tokens) = request.max_tokens {
        object.insert("max_output_tokens".to_owned(), json!(max_tokens));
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
                item.insert("type".to_owned(), json!("function"));
                item.insert("name".to_owned(), json!(tool.name));
                if let Some(description) = &tool.description {
                    item.insert("description".to_owned(), json!(description));
                }
                item.insert("parameters".to_owned(), tool.parameters.clone());
                if let Some(strict) = tool.strict {
                    item.insert("strict".to_owned(), json!(strict));
                }
                if let Some(marker) = &tool.cache_control {
                    item.insert(
                        "prompt_cache_breakpoint".to_owned(),
                        marker.openai_json(default_ttl),
                    );
                }
                Value::Object(item)
            })
            .collect();
        object.insert("tools".to_owned(), Value::Array(tools));
    }
    if let Some(tool_choice) = &request.tool_choice {
        let value = match tool_choice {
            ToolChoice::Auto => json!("auto"),
            ToolChoice::None => json!("none"),
            ToolChoice::Required => json!("required"),
            ToolChoice::Tool { name } => json!({"type": "function", "name": name}),
        };
        object.insert("tool_choice".to_owned(), value);
    }
    if let Some(parallel) = request.parallel_tool_calls {
        object.insert("parallel_tool_calls".to_owned(), json!(parallel));
    }
    if let Some(format) = &request.response_format {
        let format_value = match format {
            ResponseFormat::Text => json!({"type": "text"}),
            ResponseFormat::JsonObject => json!({"type": "json_object"}),
            ResponseFormat::JsonSchema {
                name,
                description,
                schema,
                strict,
            } => {
                let mut format_object = Map::new();
                format_object.insert("type".to_owned(), json!("json_schema"));
                format_object.insert("name".to_owned(), json!(name));
                if let Some(description) = description {
                    format_object.insert("description".to_owned(), json!(description));
                }
                format_object.insert("schema".to_owned(), schema.clone());
                if let Some(strict) = strict {
                    format_object.insert("strict".to_owned(), json!(strict));
                }
                Value::Object(format_object)
            }
        };
        object.insert("text".to_owned(), json!({"format": format_value}));
    }
    if let Some(thinking) = &request.thinking {
        if let Some(effort) = thinking.effective_effort() {
            object.insert("reasoning".to_owned(), json!({"effort": effort}));
        }
    }
    if let Some(store) = request.store {
        object.insert("store".to_owned(), json!(store));
    }
    // OpenAI Responses：store 默认为 true；带 metadata 时显式下发 store=true 以满足严格上游，
    // 显式 store=false 时保持不落库并丢弃 metadata（OpenAI 禁止二者同时出现）。
    if let Some(metadata) = &request.metadata {
        if request.store != Some(false) {
            if request.store.is_none() {
                object.insert("store".to_owned(), json!(true));
            }
            object.insert("metadata".to_owned(), Value::Object(metadata.clone()));
        } else {
            record_dropped_field(&mut dropped_fields, "metadata");
        }
    }
    if let Some(tier) = request.service_tier {
        object.insert("service_tier".to_owned(), json!(tier.openai_str()));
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
    if object.get("status").and_then(Value::as_str) == Some("failed") {
        let message = object
            .get("error")
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("Upstream response failed.");
        return Err(ProtoError::InvalidResponse(message.to_owned()));
    }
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
    let mut has_tool = false;
    if let Some(output) = object.get("output").and_then(Value::as_array) {
        for item in output {
            let Some(item_object) = item.as_object() else {
                continue;
            };
            match item_object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
            {
                "message" => match item_object.get("content") {
                    Some(Value::Array(parts)) => {
                        for part in parts {
                            let Some(part_object) = part.as_object() else {
                                continue;
                            };
                            match part_object
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                            {
                                "output_text" | "text" => {
                                    if let Some(text) =
                                        part_object.get("text").and_then(Value::as_str)
                                    {
                                        if !text.is_empty() {
                                            content.push(ContentBlock::Text {
                                                text: text.to_owned(),
                                                cache_control: None,
                                            });
                                        }
                                    }
                                }
                                "refusal" => {
                                    if let Some(text) =
                                        part_object.get("refusal").and_then(Value::as_str)
                                    {
                                        if !text.is_empty() {
                                            content.push(ContentBlock::Text {
                                                text: text.to_owned(),
                                                cache_control: None,
                                            });
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Value::String(text)) if !text.is_empty() => {
                        content.push(ContentBlock::Text {
                            text: text.clone(),
                            cache_control: None,
                        });
                    }
                    _ => {}
                },
                "reasoning" => {
                    let mut thinking = String::new();
                    for key in ["summary", "content"] {
                        if let Some(parts) = item_object.get(key).and_then(Value::as_array) {
                            for part in parts {
                                if let Some(text) = part.get("text").and_then(Value::as_str) {
                                    thinking.push_str(text);
                                }
                            }
                        }
                    }
                    let encrypted = item_object
                        .get("encrypted_content")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty());
                    match encrypted.and_then(parse_encrypted_reasoning) {
                        Some(EncryptedReasoning::Redacted(data)) => {
                            content.push(ContentBlock::RedactedThinking { data });
                        }
                        Some(EncryptedReasoning::Signature(signature)) => {
                            if !thinking.is_empty() || !signature.is_empty() {
                                content.push(ContentBlock::Thinking {
                                    thinking,
                                    signature: Some(signature),
                                });
                            }
                        }
                        None => {
                            if !thinking.is_empty() {
                                content.push(ContentBlock::Thinking {
                                    thinking,
                                    signature: None,
                                });
                            }
                        }
                    }
                }
                "function_call" => {
                    let call_id = item_object
                        .get("call_id")
                        .or_else(|| item_object.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let name = item_object
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let input = match item_object.get("arguments") {
                        Some(Value::String(raw)) => parse_tool_arguments(raw),
                        Some(other) => other.clone(),
                        None => json!({}),
                    };
                    content.push(ContentBlock::ToolUse {
                        id: call_id,
                        name,
                        input,
                        signature: None,
                    });
                    has_tool = true;
                }
                _ => {}
            }
        }
    }
    let status = object
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("completed");
    let finish_reason = if status == "incomplete" {
        let reason = object
            .get("incomplete_details")
            .and_then(|details| details.get("reason"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if reason.contains("content_filter") || reason.contains("refusal") {
            FinishReason::ContentFilter
        } else {
            FinishReason::Length
        }
    } else if has_tool {
        FinishReason::ToolCalls
    } else {
        FinishReason::Stop
    };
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
    // Responses 错误体可能直接以 `{code,message,type}` 形式出现（流式 error 事件），或 `{error:{...}}`。
    let direct = parsed
        .as_ref()
        .filter(|value| value.get("error").is_none() && value.get("message").is_some());
    let source = error.or(direct);
    let code = source
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_error_code(http_status).to_owned());
    let error_type = source
        .and_then(|error| error.get("type"))
        .and_then(Value::as_str)
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_error_type(http_status).to_owned());
    let message = source
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_error_message(http_status, body_text));
    let param = source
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

fn item_output_text(item: &Map<String, Value>) -> String {
    let mut text = String::new();
    match item.get("content") {
        Some(Value::String(part)) => text.push_str(part),
        Some(Value::Array(parts)) => {
            for part in parts {
                if let Some(part_text) = part.get("text").and_then(Value::as_str) {
                    text.push_str(part_text);
                } else if let Some(refusal) = part.get("refusal").and_then(Value::as_str) {
                    text.push_str(refusal);
                }
            }
        }
        _ => {}
    }
    text
}

fn item_reasoning_text(item: &Map<String, Value>) -> String {
    let mut text = String::new();
    for key in ["summary", "content"] {
        if let Some(parts) = item.get(key).and_then(Value::as_array) {
            for part in parts {
                if let Some(part_text) = part.get("text").and_then(Value::as_str) {
                    text.push_str(part_text);
                }
            }
        }
    }
    text
}

#[derive(Default)]
pub struct Decoder {
    started: bool,
    finished: bool,
    response_id: String,
    response_model: String,
    pending_finish: Option<FinishReason>,
    saw_delta: bool,
    saw_text_delta: bool,
    saw_reasoning_delta: bool,
    tool_indices: HashMap<usize, usize>,
    next_tool_index: usize,
    seen_tool_items: HashSet<usize>,
    tool_args_streamed: HashSet<usize>,
}

impl Decoder {
    fn ensure_started(&mut self, events: &mut Vec<StreamEvent>) {
        if self.started {
            return;
        }
        self.started = true;
        events.push(StreamEvent::MessageStart {
            id: self.response_id.clone(),
            model: self.response_model.clone(),
        });
    }

    fn tool_index_for(&mut self, raw_index: usize) -> usize {
        normalize_index(&mut self.tool_indices, &mut self.next_tool_index, raw_index)
    }

    fn emit_tool_item(
        &mut self,
        item: &Map<String, Value>,
        raw_index: usize,
        events: &mut Vec<StreamEvent>,
    ) {
        let index = self.tool_index_for(raw_index);
        let id = item
            .get("call_id")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let arguments = item
            .get("arguments")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if !self.seen_tool_items.contains(&index) {
            if id.is_none() && name.is_none() && arguments.is_empty() {
                return;
            }
            self.seen_tool_items.insert(index);
            self.saw_delta = true;
            let arguments_delta = if self.tool_args_streamed.contains(&index) {
                String::new()
            } else {
                if !arguments.is_empty() {
                    self.tool_args_streamed.insert(index);
                }
                arguments
            };
            events.push(StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
                signature: None,
            });
        } else if !self.tool_args_streamed.contains(&index) && !arguments.is_empty() {
            self.tool_args_streamed.insert(index);
            self.saw_delta = true;
            events.push(StreamEvent::ToolCallDelta {
                index,
                id: None,
                name: None,
                arguments_delta: arguments,
                signature: None,
            });
        }
    }

    fn emit_tool_arguments_fallback(
        &mut self,
        raw_index: usize,
        arguments: &str,
        events: &mut Vec<StreamEvent>,
    ) {
        if arguments.is_empty() {
            return;
        }
        let index = self.tool_index_for(raw_index);
        if self.tool_args_streamed.insert(index) {
            self.saw_delta = true;
            events.push(StreamEvent::ToolCallDelta {
                index,
                id: None,
                name: None,
                arguments_delta: arguments.to_owned(),
                signature: None,
            });
        }
    }

    fn track_response(&mut self, value: &Value) {
        if let Some(response) = value.get("response").and_then(Value::as_object) {
            if let Some(id) = response.get("id").and_then(Value::as_str) {
                self.response_id = id.to_owned();
            }
            if let Some(model) = response.get("model").and_then(Value::as_str) {
                self.response_model = model.to_owned();
            }
        }
    }
}

impl StreamDecoder for Decoder {
    fn decode(&mut self, data: &str) -> Vec<StreamEvent> {
        let mut events = Vec::new();
        let trimmed = data.trim();
        if trimmed.is_empty() || trimmed == "[DONE]" {
            return events;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return events;
        };
        self.track_response(&value);
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "response.created" | "response.in_progress" => {
                self.ensure_started(&mut events);
            }
            "response.output_text.delta" => {
                self.ensure_started(&mut events);
                if let Some(delta) = value
                    .get("delta")
                    .and_then(Value::as_str)
                    .filter(|delta| !delta.is_empty())
                {
                    self.saw_delta = true;
                    self.saw_text_delta = true;
                    events.push(StreamEvent::ContentDelta {
                        text: delta.to_owned(),
                    });
                }
            }
            "response.refusal.delta" => {
                self.ensure_started(&mut events);
                if let Some(delta) = value
                    .get("delta")
                    .and_then(Value::as_str)
                    .filter(|delta| !delta.is_empty())
                {
                    self.saw_delta = true;
                    self.saw_text_delta = true;
                    events.push(StreamEvent::ContentDelta {
                        text: delta.to_owned(),
                    });
                }
            }
            "response.output_text.done" | "response.refusal.done" => {
                self.ensure_started(&mut events);
                if !self.saw_text_delta {
                    let text = value
                        .get("text")
                        .or_else(|| value.get("refusal"))
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty());
                    if let Some(text) = text {
                        self.saw_delta = true;
                        self.saw_text_delta = true;
                        events.push(StreamEvent::ContentDelta {
                            text: text.to_owned(),
                        });
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                self.ensure_started(&mut events);
                if let Some(delta) = value
                    .get("delta")
                    .and_then(Value::as_str)
                    .filter(|delta| !delta.is_empty())
                {
                    self.saw_delta = true;
                    self.saw_reasoning_delta = true;
                    events.push(StreamEvent::ThinkingDelta {
                        thinking: delta.to_owned(),
                    });
                }
            }
            "response.reasoning_summary_text.done" | "response.reasoning_text.done" => {
                self.ensure_started(&mut events);
                if !self.saw_reasoning_delta {
                    if let Some(text) = value
                        .get("text")
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty())
                    {
                        self.saw_delta = true;
                        self.saw_reasoning_delta = true;
                        events.push(StreamEvent::ThinkingDelta {
                            thinking: text.to_owned(),
                        });
                    }
                }
            }
            "response.output_item.added" => {
                self.ensure_started(&mut events);
                if let Some(item) = value.get("item").and_then(Value::as_object) {
                    if item.get("type").and_then(Value::as_str) == Some("function_call") {
                        let raw_index = value
                            .get("output_index")
                            .and_then(Value::as_u64)
                            .unwrap_or(0) as usize;
                        self.emit_tool_item(item, raw_index, &mut events);
                    }
                }
            }
            "response.output_item.done" => {
                self.ensure_started(&mut events);
                if let Some(item) = value.get("item").and_then(Value::as_object) {
                    match item.get("type").and_then(Value::as_str).unwrap_or("") {
                        "function_call" => {
                            let raw_index = value
                                .get("output_index")
                                .and_then(Value::as_u64)
                                .unwrap_or(0) as usize;
                            self.emit_tool_item(item, raw_index, &mut events);
                        }
                        "message" if !self.saw_text_delta => {
                            let text = item_output_text(item);
                            if !text.is_empty() {
                                self.saw_delta = true;
                                self.saw_text_delta = true;
                                events.push(StreamEvent::ContentDelta { text });
                            }
                        }
                        "reasoning" => {
                            if !self.saw_reasoning_delta {
                                let thinking = item_reasoning_text(item);
                                if !thinking.is_empty() {
                                    self.saw_delta = true;
                                    self.saw_reasoning_delta = true;
                                    events.push(StreamEvent::ThinkingDelta { thinking });
                                }
                            }
                            if let Some(encrypted) = item
                                .get("encrypted_content")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|value| !value.is_empty())
                            {
                                match parse_encrypted_reasoning(encrypted) {
                                    Some(EncryptedReasoning::Signature(signature)) => {
                                        self.saw_delta = true;
                                        events.push(StreamEvent::ThinkingSignatureDelta {
                                            signature,
                                        });
                                    }
                                    Some(EncryptedReasoning::Redacted(data)) => {
                                        self.saw_delta = true;
                                        events.push(StreamEvent::RedactedThinking { data });
                                    }
                                    None => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "response.function_call_arguments.delta" => {
                self.ensure_started(&mut events);
                let raw_index = value
                    .get("output_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                let index = self.tool_index_for(raw_index);
                if let Some(delta) = value
                    .get("delta")
                    .and_then(Value::as_str)
                    .filter(|delta| !delta.is_empty())
                {
                    self.saw_delta = true;
                    self.tool_args_streamed.insert(index);
                    events.push(StreamEvent::ToolCallDelta {
                        index,
                        id: None,
                        name: None,
                        arguments_delta: delta.to_owned(),
                        signature: None,
                    });
                }
            }
            "response.function_call_arguments.done" => {
                self.ensure_started(&mut events);
                let raw_index = value
                    .get("output_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                if let Some(arguments) = value
                    .get("arguments")
                    .and_then(Value::as_str)
                    .filter(|arguments| !arguments.is_empty())
                {
                    self.emit_tool_arguments_fallback(raw_index, arguments, &mut events);
                }
            }
            "response.completed" | "response.incomplete" | "response.failed" => {
                self.ensure_started(&mut events);
                if let Some(response) = value.get("response") {
                    if kind == "response.failed" {
                        let error = response.get("error").cloned().unwrap_or(Value::Null);
                        let body = json!({"error": error, "message": error.get("message")});
                        events.push(StreamEvent::Error(map_error(
                            500,
                            &serde_json::to_string(&body).unwrap_or_default(),
                        )));
                        self.finished = true;
                        return events;
                    }
                    if !self.saw_delta {
                        if let Ok(parsed) = parse_response(response) {
                            let mut tool_index = 0usize;
                            for block in parsed.content {
                                match block {
                                    ContentBlock::Text { text, .. } => {
                                        events.push(StreamEvent::ContentDelta { text });
                                    }
                                    ContentBlock::Thinking {
                                        thinking,
                                        signature,
                                    } => {
                                        if !thinking.is_empty() {
                                            events.push(StreamEvent::ThinkingDelta { thinking });
                                        }
                                        if let Some(signature) =
                                            signature.filter(|value| !value.is_empty())
                                        {
                                            events.push(StreamEvent::ThinkingSignatureDelta {
                                                signature,
                                            });
                                        }
                                    }
                                    ContentBlock::RedactedThinking { data } => {
                                        events.push(StreamEvent::RedactedThinking { data });
                                    }
                                    ContentBlock::ToolUse {
                                        id, name, input, ..
                                    } => {
                                        events.push(StreamEvent::ToolCallDelta {
                                            index: tool_index,
                                            id: Some(id),
                                            name: Some(name),
                                            arguments_delta: arguments_to_string(&input),
                                            signature: None,
                                        });
                                        tool_index += 1;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    if let Some(usage) = response.get("usage").and_then(non_empty_usage) {
                        events.push(StreamEvent::Usage(usage));
                    }
                    let status = response.get("status").and_then(Value::as_str).unwrap_or(
                        if kind == "response.incomplete" {
                            "incomplete"
                        } else {
                            "completed"
                        },
                    );
                    let reason = if status == "incomplete" {
                        let detail = response
                            .pointer("/incomplete_details/reason")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if detail.contains("content_filter") || detail.contains("refusal") {
                            FinishReason::ContentFilter
                        } else {
                            FinishReason::Length
                        }
                    } else if response
                        .get("output")
                        .and_then(Value::as_array)
                        .is_some_and(|output| {
                            output.iter().any(|item| {
                                item.get("type").and_then(Value::as_str) == Some("function_call")
                            })
                        })
                    {
                        FinishReason::ToolCalls
                    } else {
                        FinishReason::Stop
                    };
                    self.pending_finish = Some(reason.clone());
                    if !self.finished {
                        self.finished = true;
                        events.push(StreamEvent::MessageStop {
                            finish_reason: Some(reason),
                        });
                    }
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
