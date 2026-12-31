//! Gemini generateContent 入口适配器（原生 `GenerateContentRequest` / `GenerateContentResponse`）。

use super::{
    parse_optional_bool, parse_optional_f64, parse_optional_i64, parse_stop_list, SseEncoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    map_usage_for, merge_usage_docs, normalize_effort, parse_tool_arguments, raw_usage_is_empty,
    ChatRequest, ChatResponse, ContentBlock, FinishReason, Message, Role, StreamEvent, SystemBlock,
    ThinkingConfig, Tool, ToolChoice, ToolKind, GEMINI_GENERATE_CONTENT,
};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, VecDeque};

fn get_any<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| object.get(*key))
}

fn get_any_str<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    get_any(object, keys).and_then(Value::as_str)
}

fn parse_system(value: Option<&Value>) -> Result<Vec<SystemBlock>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(Vec::new());
    };
    let mut blocks = Vec::new();
    let parts: &[Value] = match value {
        Value::String(text) => {
            if !text.is_empty() {
                blocks.push(SystemBlock::new(text.clone()));
            }
            return Ok(blocks);
        }
        Value::Array(items) => items.as_slice(),
        Value::Object(object) => {
            if let Some(parts) = get_any(object, &["parts"]).and_then(Value::as_array) {
                parts.as_slice()
            } else if let Some(text) = object.get("text").and_then(Value::as_str) {
                if !text.is_empty() {
                    blocks.push(SystemBlock::new(text.to_owned()));
                }
                return Ok(blocks);
            } else {
                return Err(ProtoError::invalid_request(
                    "systemInstruction must be an object with `parts`.",
                ));
            }
        }
        _ => {
            return Err(ProtoError::invalid_request(
                "systemInstruction must be a string, array, or object.",
            ))
        }
    };
    for part in parts {
        let part_object = part.as_object().ok_or_else(|| {
            ProtoError::invalid_request("systemInstruction.parts[] must be objects.")
        })?;
        let text = part_object
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ProtoError::unsupported_capability(
                    "systemInstruction.parts[]",
                    GEMINI_GENERATE_CONTENT,
                )
            })?;
        if !text.is_empty() {
            blocks.push(SystemBlock::new(text.to_owned()));
        }
    }
    Ok(blocks)
}

fn parse_parameters(value: Option<&Value>) -> Value {
    value
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or_else(|| json!({"type": "object", "properties": {}}))
}

fn parse_tools(object: &Map<String, Value>) -> Result<(Vec<Tool>, Vec<String>), ProtoError> {
    let Some(value) = get_any(object, &["tools"]).filter(|value| !value.is_null()) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let items = value
        .as_array()
        .ok_or_else(|| ProtoError::invalid_request("tools must be an array."))?;
    let mut tools = Vec::new();
    let mut unsupported_tools = Vec::new();
    for item in items {
        let tool_object = item
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("tools[] must be objects."))?;
        let mut handled = false;
        if let Some(declarations) = get_any(
            tool_object,
            &["functionDeclarations", "function_declarations"],
        )
        .filter(|value| !value.is_null())
        {
            handled = true;
            let declarations = declarations.as_array().ok_or_else(|| {
                ProtoError::invalid_request("tools[].functionDeclarations must be an array.")
            })?;
            for declaration in declarations {
                let declaration = declaration.as_object().ok_or_else(|| {
                    ProtoError::invalid_request("functionDeclarations[] must be objects.")
                })?;
                let name = declaration
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| {
                        ProtoError::missing_field("tools[].functionDeclarations[].name")
                    })?
                    .to_owned();
                let description = declaration
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let parameters = parse_parameters(declaration.get("parameters").or_else(|| {
                    get_any(
                        declaration,
                        &["parametersJsonSchema", "parameters_json_schema"],
                    )
                }));
                tools.push(Tool {
                    name,
                    original_name: None,
                    namespace: None,
                    kind: ToolKind::Function,
                    description,
                    parameters,
                    cache_control: None,
                    strict: None,
                });
            }
        }
        for key in tool_object.keys() {
            if !matches!(
                key.as_str(),
                "functionDeclarations" | "function_declarations"
            ) {
                unsupported_tools.push(format!("tools[].{key}"));
                handled = true;
            }
        }
        if !handled {
            unsupported_tools.push("tools[]".to_owned());
        }
    }
    Ok((tools, unsupported_tools))
}

fn parse_tool_choice(object: &Map<String, Value>) -> Result<Option<ToolChoice>, ProtoError> {
    let Some(config) =
        get_any(object, &["toolConfig", "tool_config"]).filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    let config = config
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("toolConfig must be an object."))?;
    let Some(calling) = get_any(
        config,
        &["functionCallingConfig", "function_calling_config"],
    )
    .filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let calling = calling.as_object().ok_or_else(|| {
        ProtoError::invalid_request("toolConfig.functionCallingConfig must be an object.")
    })?;
    let mode = calling
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("MODE_UNSPECIFIED")
        .trim()
        .to_ascii_uppercase();
    let allowed: Vec<String> =
        get_any(calling, &["allowedFunctionNames", "allowed_function_names"])
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
    match mode.as_str() {
        "NONE" => Ok(Some(ToolChoice::None)),
        "ANY" => {
            if allowed.len() == 1 {
                Ok(Some(ToolChoice::Tool {
                    name: allowed[0].clone(),
                }))
            } else {
                Ok(Some(ToolChoice::Required))
            }
        }
        // AUTO / VALIDATED / MODE_UNSPECIFIED 及未来新增模式：按自动选择处理，不拒绝请求。
        _ => Ok(Some(ToolChoice::Auto)),
    }
}

fn parse_thinking_config(
    generation: &Map<String, Value>,
) -> Result<Option<ThinkingConfig>, ProtoError> {
    let Some(value) = get_any(generation, &["thinkingConfig", "thinking_config"])
        .filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    let config = value.as_object().ok_or_else(|| {
        ProtoError::invalid_request("generationConfig.thinkingConfig must be an object.")
    })?;
    let budget = parse_optional_i64(get_any(config, &["thinkingBudget", "thinking_budget"]));
    let level = get_any_str(config, &["thinkingLevel", "thinking_level"])
        .map(str::trim)
        .filter(|level| !level.is_empty());
    let include = parse_optional_bool(
        get_any(config, &["includeThoughts", "include_thoughts"]),
        "generationConfig.thinkingConfig.includeThoughts",
    )?;
    if budget == Some(0) {
        return Ok(Some(ThinkingConfig::disabled()));
    }
    if let Some(budget) = budget.filter(|budget| *budget > 0) {
        return Ok(Some(ThinkingConfig::from_budget(budget)));
    }
    if let Some(level) = level {
        return Ok(Some(ThinkingConfig::from_effort(normalize_effort(level))));
    }
    if budget == Some(-1) || include == Some(true) {
        return Ok(Some(ThinkingConfig::from_effort("high")));
    }
    Ok(None)
}

#[derive(Default)]
struct ParsedGenerationConfig {
    temperature: Option<f64>,
    top_p: Option<f64>,
    top_k: Option<i64>,
    max_tokens: Option<i64>,
    stop: Vec<String>,
    thinking: Option<ThinkingConfig>,
    response_format: Option<crate::ir::ResponseFormat>,
    extra: Map<String, Value>,
}

fn parse_generation_config(
    object: &Map<String, Value>,
) -> Result<ParsedGenerationConfig, ProtoError> {
    let Some(value) = get_any(object, &["generationConfig", "generation_config"])
        .filter(|value| !value.is_null())
    else {
        return Ok(ParsedGenerationConfig::default());
    };
    let generation = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("generationConfig must be an object."))?;
    let temperature = parse_optional_f64(generation.get("temperature"));
    let top_p = parse_optional_f64(get_any(generation, &["topP", "top_p"]));
    let top_k =
        parse_optional_i64(get_any(generation, &["topK", "top_k"])).filter(|value| *value > 0);
    let max_tokens = parse_optional_i64(get_any(
        generation,
        &["maxOutputTokens", "max_output_tokens"],
    ))
    .filter(|value| *value > 0);
    let stop = parse_stop_list(
        get_any(generation, &["stopSequences", "stop_sequences"]),
        "generationConfig.stopSequences",
    )?;
    let thinking = parse_thinking_config(generation)?;
    let schema = get_any(generation, &["responseJsonSchema", "response_json_schema"])
        .or_else(|| get_any(generation, &["responseSchema", "response_schema"]))
        .filter(|value| !value.is_null());
    let mime = get_any_str(generation, &["responseMimeType", "response_mime_type"]);
    let response_format = if let Some(schema) = schema {
        Some(crate::ir::ResponseFormat::JsonSchema {
            name: "response".to_owned(),
            description: None,
            schema: schema.clone(),
            strict: None,
        })
    } else {
        match mime {
            Some("text/plain") => Some(crate::ir::ResponseFormat::Text),
            Some("application/json") => Some(crate::ir::ResponseFormat::JsonObject),
            _ => None,
        }
    };
    let mut extra = Map::new();
    for (key, value) in generation {
        if !matches!(
            key.as_str(),
            "temperature"
                | "topP"
                | "top_p"
                | "topK"
                | "top_k"
                | "maxOutputTokens"
                | "max_output_tokens"
                | "stopSequences"
                | "stop_sequences"
                | "candidateCount"
                | "candidate_count"
                | "thinkingConfig"
                | "thinking_config"
                | "responseMimeType"
                | "response_mime_type"
                | "responseSchema"
                | "response_schema"
                | "responseJsonSchema"
                | "response_json_schema"
        ) {
            extra.insert(format!("generationConfig.{key}"), value.clone());
        }
    }
    if let Some(count) =
        get_any(generation, &["candidateCount", "candidate_count"]).and_then(Value::as_i64)
    {
        if count != 1 {
            extra.insert("generationConfig.candidateCount".to_owned(), json!(count));
        }
    }
    if let Some(mime) = mime.filter(|mime| !matches!(*mime, "text/plain" | "application/json")) {
        extra.insert("generationConfig.responseMimeType".to_owned(), json!(mime));
    }
    Ok(ParsedGenerationConfig {
        temperature,
        top_p,
        top_k,
        max_tokens,
        stop,
        thinking,
        response_format,
        extra,
    })
}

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

fn parse_part(
    part: &Value,
    call_index: &mut usize,
    pending_calls: &mut HashMap<String, VecDeque<String>>,
    blocks: &mut Vec<ContentBlock>,
) -> Result<(), ProtoError> {
    let object = part
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("contents[].parts[] must be objects."))?;
    let thought = object
        .get("thought")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let signature = get_any(object, &["thoughtSignature", "thought_signature"])
        .and_then(Value::as_str)
        .filter(|signature| !signature.is_empty())
        .map(str::to_owned);
    if let Some(call) =
        get_any(object, &["functionCall", "function_call"]).filter(|value| !value.is_null())
    {
        let call = call
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("functionCall must be an object."))?;
        let name = call
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ProtoError::missing_field("contents[].parts[].functionCall.name"))?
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
        pending_calls
            .entry(name.clone())
            .or_default()
            .push_back(id.clone());
        let input = call.get("args").cloned().unwrap_or_else(|| json!({}));
        blocks.push(ContentBlock::ToolUse {
            id,
            name,
            input,
            signature,
        });
        return Ok(());
    }
    if let Some(response) =
        get_any(object, &["functionResponse", "function_response"]).filter(|value| !value.is_null())
    {
        let response = response
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("functionResponse must be an object."))?;
        let name = response
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ProtoError::missing_field("contents[].parts[].functionResponse.name"))?
            .to_owned();
        let tool_use_id = response
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                pending_calls
                    .get_mut(&name)
                    .and_then(|queue| queue.pop_front())
            })
            .unwrap_or_else(|| name.clone());
        let payload = response
            .get("response")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let is_error = payload
            .as_object()
            .is_some_and(|object| object.get("error").is_some());
        let content = match payload {
            Value::String(text) => text,
            other => other.to_string(),
        };
        blocks.push(ContentBlock::ToolResult {
            tool_use_id,
            content,
            media: Vec::new(),
            is_error,
        });
        return Ok(());
    }
    if let Some(inline) =
        get_any(object, &["inlineData", "inline_data"]).filter(|value| !value.is_null())
    {
        let inline = inline
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("inlineData must be an object."))?;
        let mime = get_any_str(inline, &["mimeType", "mime_type"])
            .filter(|mime| !mime.is_empty())
            .unwrap_or("application/octet-stream");
        let data = inline
            .get("data")
            .and_then(Value::as_str)
            .filter(|data| !data.is_empty())
            .ok_or_else(|| ProtoError::missing_field("contents[].parts[].inlineData.data"))?;
        blocks.push(ContentBlock::Image {
            url: format!("data:{mime};base64,{data}"),
            detail: None,
            cache_control: None,
        });
        return Ok(());
    }
    if let Some(file) = get_any(object, &["fileData", "file_data"]).filter(|value| !value.is_null())
    {
        let file = file
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("fileData must be an object."))?;
        let uri = get_any_str(file, &["fileUri", "file_uri"])
            .filter(|uri| !uri.is_empty())
            .ok_or_else(|| ProtoError::missing_field("contents[].parts[].fileData.fileUri"))?;
        blocks.push(ContentBlock::Image {
            url: uri.to_owned(),
            detail: None,
            cache_control: None,
        });
        return Ok(());
    }
    if let Some(text) = object.get("text").and_then(Value::as_str) {
        if thought {
            blocks.push(ContentBlock::Thinking {
                thinking: text.to_owned(),
                signature,
            });
        } else if text.is_empty() && signature.is_some() {
            blocks.push(ContentBlock::Thinking {
                thinking: String::new(),
                signature,
            });
        } else if !text.is_empty() {
            blocks.push(ContentBlock::Text {
                text: text.to_owned(),
                cache_control: None,
            });
        }
        return Ok(());
    }
    if let Some(signature) = signature {
        blocks.push(ContentBlock::Thinking {
            thinking: String::new(),
            signature: Some(signature),
        });
        return Ok(());
    }
    Ok(())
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
    let mut system_blocks = parse_system(get_any(
        object,
        &["systemInstruction", "system_instruction"],
    ))?;
    let raw_contents = get_any(object, &["contents"])
        .and_then(Value::as_array)
        .ok_or_else(|| ProtoError::missing_field("contents"))?;
    let mut messages = Vec::with_capacity(raw_contents.len());
    let mut call_index = 0usize;
    let mut pending_calls: HashMap<String, VecDeque<String>> = HashMap::new();
    for raw in raw_contents {
        let content = raw
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("contents[] must be objects."))?;
        let role_text = content
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user");
        let role = match role_text {
            "user" | "function" => Role::User,
            "model" => Role::Assistant,
            "system" | "developer" => Role::System,
            other => {
                return Err(ProtoError::unsupported_capability(
                    format!("contents[].role={other}"),
                    GEMINI_GENERATE_CONTENT,
                ))
            }
        };
        let parts = content
            .get("parts")
            .and_then(Value::as_array)
            .ok_or_else(|| ProtoError::missing_field("contents[].parts"))?;
        let mut blocks = Vec::new();
        for part in parts {
            parse_part(part, &mut call_index, &mut pending_calls, &mut blocks)?;
        }
        if role == Role::System {
            for block in blocks {
                match block {
                    ContentBlock::Text { text, .. } => {
                        if !text.is_empty() {
                            system_blocks.push(SystemBlock::new(text));
                        }
                    }
                    _ => {
                        return Err(ProtoError::unsupported_capability(
                            "contents[].parts[] (system)",
                            GEMINI_GENERATE_CONTENT,
                        ))
                    }
                }
            }
            continue;
        }
        push_parsed_message(&mut messages, role, blocks);
    }
    let (tools, unsupported_tools) = parse_tools(object)?;
    let tool_choice = parse_tool_choice(object)?;
    let ParsedGenerationConfig {
        temperature,
        top_p,
        top_k,
        max_tokens,
        stop,
        thinking,
        response_format,
        mut extra,
    } = parse_generation_config(object)?;
    for (key, value) in object {
        if !matches!(
            key.as_str(),
            "model"
                | "stream"
                | "contents"
                | "systemInstruction"
                | "system_instruction"
                | "tools"
                | "toolConfig"
                | "tool_config"
                | "generationConfig"
                | "generation_config"
        ) {
            extra.insert(key.clone(), value.clone());
        }
    }
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(ChatRequest {
        model,
        system: system_blocks,
        messages,
        tools,
        tool_choice,
        temperature,
        top_p,
        top_k,
        max_tokens,
        stop,
        stream,
        thinking,
        parallel_tool_calls: None,
        response_format,
        service_tier: None,
        prompt_cache_options: None,
        prompt_cache_key: None,
        stream_options: None,
        store: None,
        metadata: None,
        extra,
        unsupported_tools,
    })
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

pub fn render_response(response: &ChatResponse) -> Value {
    let mut parts = Vec::new();
    for block in &response.content {
        match block {
            ContentBlock::Text { text, .. } => parts.push(json!({"text": text})),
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
            ContentBlock::ToolUse {
                id,
                name,
                input,
                signature,
            } => {
                let mut call = Map::new();
                if !id.is_empty() {
                    call.insert("id".to_owned(), json!(id));
                }
                call.insert("name".to_owned(), json!(name));
                call.insert("args".to_owned(), function_args(input));
                let mut part = Map::new();
                part.insert("functionCall".to_owned(), Value::Object(call));
                if let Some(signature) = signature {
                    part.insert("thoughtSignature".to_owned(), json!(signature));
                }
                parts.push(Value::Object(part));
            }
            _ => {}
        }
    }
    let mut body = Map::new();
    body.insert(
        "candidates".to_owned(),
        json!([{
            "index": 0,
            "content": {"role": "model", "parts": parts},
            "finishReason": response.finish_reason.to_gemini()
        }]),
    );
    if !response.model.is_empty() {
        body.insert("modelVersion".to_owned(), json!(response.model));
    }
    if !response.id.is_empty() {
        body.insert("responseId".to_owned(), json!(response.id));
    }
    let usage = map_usage_for(GEMINI_GENERATE_CONTENT, &response.usage_raw);
    if !usage.is_null() {
        body.insert("usageMetadata".to_owned(), usage);
    }
    Value::Object(body)
}

fn google_status(status: u16) -> &'static str {
    match status {
        400 | 413 | 422 => "INVALID_ARGUMENT",
        401 => "UNAUTHENTICATED",
        402 | 429 => "RESOURCE_EXHAUSTED",
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        409 => "ABORTED",
        499 => "CANCELLED",
        501 => "UNIMPLEMENTED",
        503 => "UNAVAILABLE",
        504 => "DEADLINE_EXCEEDED",
        500..=599 => "INTERNAL",
        _ => "INVALID_ARGUMENT",
    }
}

pub fn render_error(error: &ProtocolError) -> (u16, Value) {
    (
        error.http_status,
        json!({
            "error": {
                "code": error.http_status,
                "message": error.message,
                "status": google_status(error.http_status)
            }
        }),
    )
}

/// Gemini generateContent 流式编码器（SSE `data: <GenerateContentResponse>` 分块）。
pub struct StreamEncoder {
    model: String,
    id: String,
    usage: Value,
    finish_reason: Option<FinishReason>,
    tool_calls: Vec<(
        usize,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    )>,
    stopped: bool,
}

impl StreamEncoder {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            id: String::new(),
            usage: Value::Null,
            finish_reason: None,
            tool_calls: Vec::new(),
            stopped: false,
        }
    }

    fn frame(&self, parts: Vec<Value>) -> String {
        let mut body = Map::new();
        body.insert(
            "candidates".to_owned(),
            json!([{
                "index": 0,
                "content": {"role": "model", "parts": parts}
            }]),
        );
        if !self.model.is_empty() {
            body.insert("modelVersion".to_owned(), json!(self.model));
        }
        if !self.id.is_empty() {
            body.insert("responseId".to_owned(), json!(self.id));
        }
        format!("data: {}\n\n", Value::Object(body))
    }

    fn accumulate_tool(
        &mut self,
        index: usize,
        id: Option<String>,
        name: Option<String>,
        signature: Option<String>,
        arguments_delta: &str,
    ) {
        if let Some((_, existing_id, existing_name, existing_signature, arguments)) = self
            .tool_calls
            .iter_mut()
            .find(|(existing_index, ..)| *existing_index == index)
        {
            if id.is_some() {
                *existing_id = id;
            }
            if name.is_some() {
                *existing_name = name;
            }
            if signature.is_some() {
                *existing_signature = signature;
            }
            arguments.push_str(arguments_delta);
            return;
        }
        self.tool_calls
            .push((index, id, name, signature, arguments_delta.to_owned()));
    }

    fn tool_parts(&self) -> Vec<Value> {
        let mut ordered = self.tool_calls.clone();
        ordered.sort_by_key(|(index, ..)| *index);
        ordered
            .into_iter()
            .filter_map(|(_, id, name, signature, arguments)| {
                let name = name.filter(|name| !name.is_empty())?;
                let input = parse_tool_arguments(&arguments);
                let mut call = Map::new();
                if let Some(id) = id.filter(|id| !id.is_empty()) {
                    call.insert("id".to_owned(), json!(id));
                }
                call.insert("name".to_owned(), json!(name));
                call.insert("args".to_owned(), function_args(&input));
                let mut part = Map::new();
                part.insert("functionCall".to_owned(), Value::Object(call));
                if let Some(signature) = signature.filter(|signature| !signature.is_empty()) {
                    part.insert("thoughtSignature".to_owned(), json!(signature));
                }
                Some(Value::Object(part))
            })
            .collect()
    }
}

impl SseEncoder for StreamEncoder {
    fn protocol(&self) -> &'static str {
        GEMINI_GENERATE_CONTENT
    }

    fn encode(&mut self, event: &StreamEvent) -> String {
        if self.stopped {
            return String::new();
        }
        match event {
            StreamEvent::MessageStart { id, model } => {
                if !id.is_empty() {
                    self.id = id.clone();
                }
                if !model.is_empty() {
                    self.model = model.clone();
                }
                String::new()
            }
            StreamEvent::ContentDelta { text } => self.frame(vec![json!({"text": text})]),
            StreamEvent::ThinkingDelta { thinking } => {
                self.frame(vec![json!({"text": thinking, "thought": true})])
            }
            StreamEvent::ThinkingSignatureDelta { signature } => self.frame(vec![
                json!({"thought": true, "thoughtSignature": signature}),
            ]),
            StreamEvent::RedactedThinking { .. } => String::new(),
            StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
                signature,
            } => {
                self.accumulate_tool(
                    *index,
                    id.clone(),
                    name.clone(),
                    signature.clone(),
                    arguments_delta,
                );
                String::new()
            }
            StreamEvent::Usage(raw) => {
                if !raw_usage_is_empty(raw) {
                    self.usage = merge_usage_docs(&self.usage, raw);
                }
                String::new()
            }
            StreamEvent::MessageStop { finish_reason } => {
                if self.finish_reason.is_none() {
                    self.finish_reason = Some(finish_reason.clone().unwrap_or(FinishReason::Stop));
                }
                String::new()
            }
            StreamEvent::Error(error) => {
                let (_, body) = render_error(error);
                self.stopped = true;
                format!("data: {body}\n\n")
            }
        }
    }

    fn finish(&mut self) -> String {
        if self.stopped {
            return String::new();
        }
        self.stopped = true;
        let parts = self.tool_parts();
        let mut candidate = Map::new();
        candidate.insert("index".to_owned(), json!(0));
        candidate.insert(
            "content".to_owned(),
            json!({"role": "model", "parts": parts}),
        );
        candidate.insert(
            "finishReason".to_owned(),
            json!(self
                .finish_reason
                .clone()
                .unwrap_or(FinishReason::Stop)
                .to_gemini()),
        );
        let mut body = Map::new();
        body.insert(
            "candidates".to_owned(),
            Value::Array(vec![Value::Object(candidate)]),
        );
        if !self.model.is_empty() {
            body.insert("modelVersion".to_owned(), json!(self.model));
        }
        if !self.id.is_empty() {
            body.insert("responseId".to_owned(), json!(self.id));
        }
        let usage = map_usage_for(GEMINI_GENERATE_CONTENT, &self.usage);
        if !usage.is_null() {
            body.insert("usageMetadata".to_owned(), usage);
        }
        format!("data: {}\n\n", Value::Object(body))
    }
}
