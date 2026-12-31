//! Anthropic Messages 入口适配器。

use super::{
    anthropic_error_type, parse_cache_control, parse_metadata, parse_optional_bool,
    parse_optional_f64, parse_optional_i64, parse_service_tier, parse_stop_list, SseEncoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    map_usage_for, merge_usage_docs, raw_usage_is_empty, ChatRequest, ChatResponse, ContentBlock,
    FinishReason, Message, ResponseFormat, Role, StreamEvent, SystemBlock, ThinkingConfig, Tool,
    ToolChoice, ToolMedia, ANTHROPIC_MESSAGES,
};
use serde_json::{json, Map, Value};

fn image_source_url(source: &Map<String, Value>) -> Result<String, ProtoError> {
    let source_type = source
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("base64");
    match source_type {
        "base64" => {
            let media_type = source
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("image/png");
            let data = source.get("data").and_then(Value::as_str).ok_or_else(|| {
                ProtoError::invalid_request("base64 image source is missing `data`.")
            })?;
            Ok(format!("data:{media_type};base64,{data}"))
        }
        "url" => source
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| ProtoError::invalid_request("url image source is missing `url`.")),
        other => Err(ProtoError::unsupported_capability(
            format!("image.source.type={other}"),
            ANTHROPIC_MESSAGES,
        )),
    }
}

fn append_text_part(text: &mut String, part: &str) {
    if text.is_empty() {
        text.push_str(part);
    } else {
        text.push('\n');
        text.push_str(part);
    }
}

fn parse_system(
    value: Option<&Value>,
    system_blocks: &mut Vec<SystemBlock>,
) -> Result<(), ProtoError> {
    match value {
        None | Some(Value::Null) => Ok(()),
        Some(Value::String(text)) => {
            if !text.trim().is_empty() {
                system_blocks.push(SystemBlock::new(text.clone()));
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
                let text = object.get("text").and_then(Value::as_str).unwrap_or("");
                let cache_control =
                    parse_cache_control(object.get("cache_control"), ANTHROPIC_MESSAGES)?;
                if !text.is_empty() || cache_control.is_some() {
                    system_blocks.push(SystemBlock::with_cache_control(text, cache_control));
                }
            }
            Ok(())
        }
        Some(_) => Err(ProtoError::invalid_request(
            "system must be a string or an array.",
        )),
    }
}

fn parse_tool_result_content(
    value: Option<&Value>,
) -> Result<(String, Vec<ToolMedia>), ProtoError> {
    let parse_image = |object: &Map<String, Value>| -> Result<ToolMedia, ProtoError> {
        let source = object
            .get("source")
            .and_then(Value::as_object)
            .ok_or_else(|| ProtoError::invalid_request("image block is missing `source`."))?;
        Ok(ToolMedia::Image {
            url: image_source_url(source)?,
            detail: None,
        })
    };
    let parse_document = |object: &Map<String, Value>,
                          text: &mut String|
     -> Result<Option<ToolMedia>, ProtoError> {
        let source = object
            .get("source")
            .and_then(Value::as_object)
            .ok_or_else(|| ProtoError::invalid_request("document block is missing `source`."))?;
        let source_type = source
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("base64");
        match source_type {
            "text" => {
                if let Some(data) = source.get("data").and_then(Value::as_str) {
                    append_text_part(text, data);
                }
                Ok(None)
            }
            "base64" => {
                let media_type = source
                    .get("media_type")
                    .and_then(Value::as_str)
                    .unwrap_or("application/pdf");
                let data = source.get("data").and_then(Value::as_str).ok_or_else(|| {
                    ProtoError::invalid_request("base64 document source is missing `data`.")
                })?;
                Ok(Some(ToolMedia::File {
                    filename: object
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    file_data: format!("data:{media_type};base64,{data}"),
                }))
            }
            other => Err(ProtoError::unsupported_capability(
                format!("tool_result.document.source.type={other}"),
                ANTHROPIC_MESSAGES,
            )),
        }
    };
    match value {
        None | Some(Value::Null) => Ok((String::new(), Vec::new())),
        Some(Value::String(text)) => Ok((text.clone(), Vec::new())),
        Some(Value::Array(parts)) => {
            let mut text = String::new();
            let mut media = Vec::new();
            for part in parts {
                let object = part.as_object().ok_or_else(|| {
                    ProtoError::invalid_request("tool_result content parts must be objects.")
                })?;
                let kind = object.get("type").and_then(Value::as_str).unwrap_or("text");
                match kind {
                    "text" => {
                        if let Some(part_text) = object.get("text").and_then(Value::as_str) {
                            append_text_part(&mut text, part_text);
                        }
                    }
                    "image" => media.push(parse_image(object)?),
                    "document" => {
                        if let Some(item) = parse_document(object, &mut text)? {
                            media.push(item);
                        }
                    }
                    other => {
                        return Err(ProtoError::unsupported_capability(
                            format!("tool_result.content[].type={other}"),
                            ANTHROPIC_MESSAGES,
                        ));
                    }
                }
            }
            Ok((text, media))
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
                Ok(vec![ContentBlock::Text {
                    text: text.clone(),
                    cache_control: None,
                }])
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
                        let cache_control =
                            parse_cache_control(object.get("cache_control"), ANTHROPIC_MESSAGES)?;
                        blocks.push(ContentBlock::Text {
                            text: text.to_owned(),
                            cache_control,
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
                        let url = image_source_url(source)?;
                        let cache_control =
                            parse_cache_control(object.get("cache_control"), ANTHROPIC_MESSAGES)?;
                        blocks.push(ContentBlock::Image {
                            url,
                            detail: None,
                            cache_control,
                        });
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
                            signature: None,
                        });
                    }
                    "tool_result" => {
                        let tool_use_id = object
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .ok_or_else(|| ProtoError::missing_field("tool_result.tool_use_id"))?;
                        let (content, media) = parse_tool_result_content(object.get("content"))?;
                        let is_error = object
                            .get("is_error")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        blocks.push(ContentBlock::ToolResult {
                            tool_use_id: tool_use_id.to_owned(),
                            content,
                            media,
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
                    "redacted_thinking" => {
                        let data = object
                            .get("data")
                            .and_then(Value::as_str)
                            .ok_or_else(|| ProtoError::missing_field("redacted_thinking.data"))?;
                        blocks.push(ContentBlock::RedactedThinking {
                            data: data.to_owned(),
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
        if let Some(kind_value) = tool.get("type").filter(|value| !value.is_null()) {
            let kind = kind_value
                .as_str()
                .ok_or_else(|| ProtoError::invalid_request("tools[].type must be a string."))?;
            if kind != "custom" {
                return Err(ProtoError::unsupported_capability(
                    format!("tools[].type={kind}"),
                    ANTHROPIC_MESSAGES,
                ));
            }
        }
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
        let cache_control = parse_cache_control(tool.get("cache_control"), ANTHROPIC_MESSAGES)?;
        let strict = parse_optional_bool(tool.get("strict"), "tools[].strict")?;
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

fn parse_tool_choice(
    object: &Map<String, Value>,
) -> Result<(Option<ToolChoice>, Option<bool>), ProtoError> {
    let Some(choice) = object.get("tool_choice") else {
        return Ok((None, None));
    };
    if choice.is_null() {
        return Ok((None, None));
    }
    let choice_object = choice
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("tool_choice must be an object."))?;
    let kind = choice_object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("");
    let parsed = match kind {
        "auto" => ToolChoice::Auto,
        "any" => ToolChoice::Required,
        "none" => ToolChoice::None,
        "tool" => {
            let name = choice_object
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field("tool_choice.name"))?;
            ToolChoice::Tool {
                name: name.to_owned(),
            }
        }
        other => {
            return Err(ProtoError::unsupported_capability(
                format!("tool_choice.type={other}"),
                ANTHROPIC_MESSAGES,
            ))
        }
    };
    let disable_parallel = parse_optional_bool(
        choice_object.get("disable_parallel_tool_use"),
        "tool_choice.disable_parallel_tool_use",
    )?;
    Ok((Some(parsed), disable_parallel.map(|disabled| !disabled)))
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
                "adaptive" => Ok(Some(ThinkingConfig {
                    enabled: true,
                    effort: None,
                    budget_tokens: None,
                })),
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

fn apply_output_config_effort(
    config: &Map<String, Value>,
    thinking: &mut Option<ThinkingConfig>,
) -> Result<(), ProtoError> {
    let Some(effort_value) = config.get("effort").filter(|value| !value.is_null()) else {
        return Ok(());
    };
    let raw = effort_value
        .as_str()
        .map(str::trim)
        .filter(|effort| !effort.is_empty())
        .ok_or_else(|| ProtoError::invalid_request("output_config.effort must be a string."))?;
    let effort = raw.to_ascii_lowercase();
    if !matches!(effort.as_str(), "low" | "medium" | "high" | "xhigh" | "max") {
        return Err(ProtoError::unsupported_capability(
            format!("output_config.effort={raw}"),
            ANTHROPIC_MESSAGES,
        ));
    }
    match thinking {
        Some(config) if !config.enabled => {}
        Some(config) => config.effort = Some(effort),
        None => {
            *thinking = Some(ThinkingConfig {
                enabled: true,
                effort: Some(effort),
                budget_tokens: None,
            });
        }
    }
    Ok(())
}

fn parse_output_config(
    value: Option<&Value>,
    thinking: &mut Option<ThinkingConfig>,
) -> Result<Option<ResponseFormat>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let config = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("output_config must be an object."))?;
    for key in config.keys() {
        if !matches!(key.as_str(), "effort" | "format") {
            return Err(ProtoError::unsupported_capability(
                format!("output_config.{key}"),
                ANTHROPIC_MESSAGES,
            ));
        }
    }
    apply_output_config_effort(config, thinking)?;
    let Some(format_value) = config.get("format").filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let format = format_value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("output_config.format must be an object."))?;
    for key in format.keys() {
        if !matches!(
            key.as_str(),
            "type" | "schema" | "name" | "description" | "strict"
        ) {
            return Err(ProtoError::unsupported_capability(
                format!("output_config.format.{key}"),
                ANTHROPIC_MESSAGES,
            ));
        }
    }
    let kind = format.get("type").and_then(Value::as_str).unwrap_or("");
    if kind != "json_schema" {
        return Err(ProtoError::unsupported_capability(
            format!("output_config.format.type={kind}"),
            ANTHROPIC_MESSAGES,
        ));
    }
    let schema = format
        .get("schema")
        .cloned()
        .ok_or_else(|| ProtoError::missing_field("output_config.format.schema"))?;
    let name = format
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or("response")
        .to_owned();
    let description = match format.get("description") {
        None | Some(Value::Null) => None,
        Some(Value::String(description)) => Some(description.clone()),
        Some(_) => {
            return Err(ProtoError::invalid_request(
                "output_config.format.description must be a string.",
            ))
        }
    };
    let strict =
        parse_optional_bool(format.get("strict"), "output_config.format.strict")?.or(Some(true));
    Ok(Some(ResponseFormat::JsonSchema {
        name,
        description,
        schema,
        strict,
    }))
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
    let mut system_blocks = Vec::new();
    parse_system(object.get("system"), &mut system_blocks)?;
    let mut thinking = parse_thinking(object)?;
    let response_format = parse_output_config(object.get("output_config"), &mut thinking)?;
    match object.get("context_management") {
        None | Some(Value::Null) => {}
        Some(Value::Object(_)) => {
            // Anthropic 服务端上下文管理（如 clear_thinking）无 OpenAI 等价字段；
            // 兼容 Claude CLI：非 Anthropic 上游忽略，Anthropic 上游走透传保留原请求体。
        }
        Some(_) => {
            return Err(ProtoError::invalid_request(
                "context_management must be an object.",
            ))
        }
    }
    // Claude CLI 交互模式会附带 safeguards（客户端安全分类器上下文），非模型输入。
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
            // Claude CLI 会在对话中插入 role=system 的环境提示；保留消息顺序与缓存断点。
            "system" => {
                let blocks = parse_content(message.get("content"))?;
                if blocks
                    .iter()
                    .any(|block| !matches!(block, ContentBlock::Text { .. }))
                {
                    return Err(ProtoError::unsupported_capability(
                        "messages[].content(system)",
                        ANTHROPIC_MESSAGES,
                    ));
                }
                if parse_output_config(message.get("output_config"), &mut thinking)?.is_some() {
                    return Err(ProtoError::unsupported_capability(
                        "messages[].output_config.format",
                        ANTHROPIC_MESSAGES,
                    ));
                }
                if !blocks.is_empty() {
                    messages.push(Message::new(Role::System, blocks));
                }
                continue;
            }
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
    let (tool_choice, parallel_tool_calls) = parse_tool_choice(object)?;
    let max_tokens = parse_optional_i64(object.get("max_tokens")).filter(|tokens| *tokens > 0);
    let top_k = parse_optional_i64(object.get("top_k")).filter(|value| *value > 0);
    let stop = parse_stop_list(object.get("stop_sequences"), "stop_sequences")?;
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let service_tier = parse_service_tier(object.get("service_tier"), ANTHROPIC_MESSAGES)?;
    let metadata = parse_metadata(object)?;
    let has_cache_markers = system_blocks
        .iter()
        .any(|block| block.cache_control.is_some())
        || messages.iter().any(|message| {
            message.content.iter().any(|block| match block {
                ContentBlock::Text { cache_control, .. }
                | ContentBlock::Image { cache_control, .. } => cache_control.is_some(),
                _ => false,
            })
        });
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
                | "top_k"
                | "max_tokens"
                | "stop_sequences"
                | "stream"
                | "thinking"
                | "output_config"
                | "context_management"
                | "safeguards"
                | "service_tier"
                | "metadata"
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
        top_k,
        max_tokens,
        stop,
        stream,
        thinking,
        parallel_tool_calls,
        response_format,
        service_tier,
        prompt_cache_options: has_cache_markers.then(|| json!({"mode": "explicit"})),
        prompt_cache_key: None,
        stream_options: None,
        store: None,
        metadata,
        extra,
        unsupported_tools: Vec::new(),
    })
}

pub fn render_response(response: &ChatResponse) -> Value {
    let content: Vec<Value> = response
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text, .. } => Some(json!({"type": "text", "text": text})),
            ContentBlock::Thinking {
                thinking,
                signature,
            } => Some(json!({
                "type": "thinking",
                "thinking": thinking,
                "signature": signature.clone().unwrap_or_default()
            })),
            ContentBlock::RedactedThinking { data } => {
                Some(json!({"type": "redacted_thinking", "data": data}))
            }
            ContentBlock::ToolUse {
                id, name, input, ..
            } => Some(json!({"type": "tool_use", "id": id, "name": name, "input": input})),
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
    Redacted,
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
    usage: Value,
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
            usage: Value::Null,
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
                "usage": {
                    "input_tokens": 0,
                    "output_tokens": 0,
                    "cache_creation_input_tokens": 0,
                    "cache_read_input_tokens": 0
                }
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
            StreamEvent::ThinkingSignatureDelta { signature } => {
                self.ensure_started(&mut out);
                let index = self.ensure_block(
                    &mut out,
                    BlockKind::Thinking,
                    json!({"type": "thinking", "thinking": "", "signature": ""}),
                );
                let data = json!({
                    "type": "content_block_delta",
                    "index": index,
                    "delta": {"type": "signature_delta", "signature": signature}
                });
                out.push_str(&Self::frame("content_block_delta", data));
            }
            StreamEvent::RedactedThinking { data } => {
                self.ensure_started(&mut out);
                self.close_open_block(&mut out);
                let index = self.next_block_index;
                self.next_block_index += 1;
                let frame = json!({
                    "type": "content_block_start",
                    "index": index,
                    "content_block": {"type": "redacted_thinking", "data": data}
                });
                out.push_str(&Self::frame("content_block_start", frame));
                self.open_block = Some(OpenBlock {
                    kind: BlockKind::Redacted,
                    index,
                });
            }
            StreamEvent::ToolCallDelta {
                index: tool_index,
                id,
                name,
                arguments_delta,
                ..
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
                    self.usage = merge_usage_docs(&self.usage, raw);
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
        let usage = match map_usage_for(ANTHROPIC_MESSAGES, &self.usage) {
            Value::Null => json!({
                "input_tokens": 0,
                "output_tokens": 0,
                "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": 0
            }),
            mapped => mapped,
        };
        let delta = json!({
            "type": "message_delta",
            "delta": {"stop_reason": stop_reason, "stop_sequence": Value::Null},
            "usage": usage
        });
        out.push_str(&Self::frame("message_delta", delta));
        let stop = json!({"type": "message_stop"});
        out.push_str(&Self::frame("message_stop", stop));
        out
    }
}
