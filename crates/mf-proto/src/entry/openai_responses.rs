//! OpenAI Responses 入口适配器。

use super::{
    parse_metadata, parse_openai_response_format, parse_optional_bool, parse_optional_f64,
    parse_optional_i64, parse_prompt_cache_breakpoint, parse_prompt_cache_key,
    parse_prompt_cache_options, parse_service_tier, parse_stop_list, render_openai_error,
    SseEncoder,
};
use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    arguments_to_string, map_usage_for, merge_usage_docs, normalize_effort,
    parse_encrypted_reasoning, parse_tool_arguments, raw_usage_is_empty, redacted_thinking_carrier,
    thinking_signature_carrier, ChatRequest, ChatResponse, ContentBlock, EncryptedReasoning,
    FinishReason, Message, Role, StreamEvent, SystemBlock, ThinkingConfig, Tool, ToolChoice,
    ToolKind, ToolMedia, OPENAI_RESPONSES,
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
                let object = part.as_object().ok_or_else(|| {
                    ProtoError::invalid_request("input[].content parts must be objects.")
                })?;
                let kind = object
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("input_text");
                match kind {
                    "input_text" | "output_text" | "text" | "summary_text" => {
                        let text = object.get("text").and_then(Value::as_str).ok_or_else(|| {
                            ProtoError::invalid_request("content part is missing `text`.")
                        })?;
                        let cache_control = parse_prompt_cache_breakpoint(
                            object.get("prompt_cache_breakpoint"),
                            OPENAI_RESPONSES,
                        )?;
                        blocks.push(ContentBlock::Text {
                            text: text.to_owned(),
                            cache_control,
                        });
                    }
                    "refusal" => {
                        if let Some(text) = object.get("refusal").and_then(Value::as_str) {
                            blocks.push(ContentBlock::Text {
                                text: text.to_owned(),
                                cache_control: None,
                            });
                        }
                    }
                    "input_image" | "image_url" => {
                        let image = object.get("image_url");
                        let url = image
                            .and_then(|v| {
                                v.as_str().or_else(|| v.get("url").and_then(Value::as_str))
                            })
                            .ok_or_else(|| {
                                ProtoError::invalid_request("input_image is missing image_url.")
                            })?;
                        let detail = object
                            .get("detail")
                            .and_then(Value::as_str)
                            .or_else(|| image.and_then(|v| v.get("detail")).and_then(Value::as_str))
                            .map(str::to_owned);
                        let cache_control = parse_prompt_cache_breakpoint(
                            object.get("prompt_cache_breakpoint"),
                            OPENAI_RESPONSES,
                        )?;
                        blocks.push(ContentBlock::Image {
                            url: url.to_owned(),
                            detail,
                            cache_control,
                        });
                    }
                    other => {
                        return Err(ProtoError::unsupported_capability(
                            format!("input[].content[].type={other}"),
                            OPENAI_RESPONSES,
                        ));
                    }
                }
            }
            Ok(blocks)
        }
        Some(_) => Err(ProtoError::invalid_request(
            "input[].content must be a string or an array.",
        )),
    }
}

fn push_assistant_blocks(messages: &mut Vec<Message>, blocks: Vec<ContentBlock>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages.last_mut() {
        if last.role == Role::Assistant {
            last.content.extend(blocks);
            return;
        }
    }
    messages.push(Message::new(Role::Assistant, blocks));
}

fn parse_input_item(
    item: &Value,
    messages: &mut Vec<Message>,
    system_blocks: &mut Vec<SystemBlock>,
    tools: &mut Vec<Tool>,
    unsupported_tools: &mut Vec<String>,
) -> Result<(), ProtoError> {
    let object = item
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("input[] items must be objects."))?;
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("message");
    match kind {
        "additional_tools" => {
            let declared = object
                .get("tools")
                .ok_or_else(|| ProtoError::missing_field("input[].tools"))?;
            parse_tool_declarations(declared, None, None, tools, unsupported_tools)?;
        }
        "message" => {
            let role_text = object
                .get("role")
                .and_then(Value::as_str)
                .ok_or_else(|| ProtoError::missing_field("input[].role"))?;
            let role = Role::from_openai(role_text).ok_or_else(|| {
                ProtoError::unsupported_capability(
                    format!("input[].role={role_text}"),
                    OPENAI_RESPONSES,
                )
            })?;
            let blocks = parse_content(object.get("content"))?;
            if matches!(role, Role::System | Role::Developer) {
                if messages.is_empty() {
                    for block in blocks {
                        match block {
                            ContentBlock::Text {
                                text,
                                cache_control,
                            } => system_blocks
                                .push(SystemBlock::with_cache_control(text, cache_control)),
                            _ => {
                                return Err(ProtoError::unsupported_capability(
                                    "input[].content(system)",
                                    OPENAI_RESPONSES,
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
                            "input[].content(system)",
                            OPENAI_RESPONSES,
                        ));
                    }
                    if !blocks.is_empty() {
                        messages.push(Message::new(role, blocks));
                    }
                }
            } else if role == Role::Assistant {
                push_assistant_blocks(messages, blocks);
            } else {
                messages.push(Message::new(role, blocks));
            }
        }
        "function_call" => {
            let call_id = object
                .get("call_id")
                .or_else(|| object.get("id"))
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| ProtoError::missing_field("input[].call_id"))?;
            let name = object
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field("input[].name"))?;
            let namespace = object
                .get("namespace")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let name = resolve_called_tool_name(tools, name, namespace);
            let arguments = match object.get("arguments") {
                Some(Value::String(raw)) => raw.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            push_assistant_blocks(
                messages,
                vec![ContentBlock::ToolUse {
                    id: call_id.to_owned(),
                    name,
                    input: parse_tool_arguments(&arguments),
                    signature: None,
                }],
            );
        }
        "custom_tool_call" => {
            let call_id = object
                .get("call_id")
                .or_else(|| object.get("id"))
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| ProtoError::missing_field("input[].call_id"))?;
            let raw_name = object
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field("input[].name"))?;
            let namespace = object
                .get("namespace")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let name = resolve_called_tool_name(tools, raw_name, namespace);
            let input = match object.get("input") {
                Some(Value::String(input)) => input.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            push_assistant_blocks(
                messages,
                vec![ContentBlock::ToolUse {
                    id: call_id.to_owned(),
                    name,
                    input: json!({"input": input}),
                    signature: None,
                }],
            );
        }
        "function_call_output" | "custom_tool_call_output" => {
            let call_id = object
                .get("call_id")
                .or_else(|| object.get("id"))
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| ProtoError::missing_field("input[].call_id"))?;
            let mut output = String::new();
            let mut media = Vec::new();
            match object.get("output") {
                Some(Value::String(text)) => output.push_str(text),
                Some(Value::Array(parts)) => {
                    for part in parts {
                        match part {
                            Value::String(part) => output.push_str(part),
                            Value::Object(part_object) => {
                                let kind = part_object
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                match kind {
                                    "" | "text" | "input_text" | "output_text" => {
                                        if let Some(part_text) =
                                            part_object.get("text").and_then(Value::as_str)
                                        {
                                            output.push_str(part_text);
                                        }
                                    }
                                    "refusal" => {
                                        if let Some(refusal) =
                                            part_object.get("refusal").and_then(Value::as_str)
                                        {
                                            output.push_str(refusal);
                                        }
                                    }
                                    "input_image" | "image_url" => {
                                        let image = part_object.get("image_url");
                                        let url = image
                                            .and_then(|value| {
                                                value.as_str().or_else(|| {
                                                    value.get("url").and_then(Value::as_str)
                                                })
                                            })
                                            .ok_or_else(|| {
                                                ProtoError::invalid_request(
                                                    "input_image is missing image_url.",
                                                )
                                            })?;
                                        let detail = part_object
                                            .get("detail")
                                            .and_then(Value::as_str)
                                            .or_else(|| {
                                                image
                                                    .and_then(|value| value.get("detail"))
                                                    .and_then(Value::as_str)
                                            })
                                            .map(str::to_owned);
                                        media.push(ToolMedia::Image {
                                            url: url.to_owned(),
                                            detail,
                                        });
                                    }
                                    "input_file" => {
                                        let file_data = part_object
                                            .get("file_data")
                                            .and_then(Value::as_str)
                                            .or_else(|| {
                                                part_object.get("file").and_then(|file| {
                                                    file.get("file_data").and_then(Value::as_str)
                                                })
                                            })
                                            .ok_or_else(|| {
                                                if part_object.get("file_id").is_some() {
                                                    ProtoError::unsupported_capability(
                                                        "input[].output[].file_id",
                                                        OPENAI_RESPONSES,
                                                    )
                                                } else {
                                                    ProtoError::missing_field(
                                                        "input[].output[].file_data",
                                                    )
                                                }
                                            })?;
                                        let filename = part_object
                                            .get("filename")
                                            .and_then(Value::as_str)
                                            .or_else(|| {
                                                part_object.get("file").and_then(|file| {
                                                    file.get("filename").and_then(Value::as_str)
                                                })
                                            })
                                            .map(str::to_owned);
                                        media.push(ToolMedia::File {
                                            filename,
                                            file_data: file_data.to_owned(),
                                        });
                                    }
                                    other => {
                                        return Err(ProtoError::unsupported_capability(
                                            format!("input[].output[].type={other}"),
                                            OPENAI_RESPONSES,
                                        ));
                                    }
                                }
                            }
                            _ => {
                                return Err(ProtoError::invalid_request(
                                    "function_call_output output parts must be strings or objects.",
                                ))
                            }
                        }
                    }
                }
                Some(other) => output.push_str(&other.to_string()),
                None => {}
            }
            messages.push(Message::new(
                Role::Tool,
                vec![ContentBlock::ToolResult {
                    tool_use_id: call_id.to_owned(),
                    content: output,
                    media,
                    is_error: false,
                }],
            ));
        }
        "reasoning" => {
            let mut thinking = String::new();
            for key in ["summary", "content"] {
                if let Some(parts) = object.get(key).and_then(Value::as_array) {
                    for part in parts {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            thinking.push_str(text);
                        }
                    }
                }
            }
            let encrypted = object
                .get("encrypted_content")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            match encrypted.and_then(parse_encrypted_reasoning) {
                Some(EncryptedReasoning::Redacted(data)) => {
                    push_assistant_blocks(messages, vec![ContentBlock::RedactedThinking { data }]);
                }
                Some(EncryptedReasoning::Signature(signature)) => {
                    if !thinking.is_empty() || !signature.is_empty() {
                        push_assistant_blocks(
                            messages,
                            vec![ContentBlock::Thinking {
                                thinking,
                                signature: Some(signature),
                            }],
                        );
                    }
                }
                None => {
                    if !thinking.is_empty() {
                        push_assistant_blocks(
                            messages,
                            vec![ContentBlock::Thinking {
                                thinking,
                                signature: None,
                            }],
                        );
                    }
                }
            }
        }
        other => {
            return Err(ProtoError::unsupported_capability(
                format!("input[].type={other}"),
                OPENAI_RESPONSES,
            ));
        }
    }
    Ok(())
}

pub(crate) fn qualify_namespace_tool_name(namespace: &str, child: &str) -> String {
    let namespace = namespace.trim();
    let child = child.trim();
    if child.is_empty() || namespace.is_empty() || child.starts_with("mcp__") {
        return child.to_owned();
    }
    if child == namespace || child.starts_with(&format!("{namespace}__")) {
        return child.to_owned();
    }
    if namespace.ends_with("__") {
        format!("{namespace}{child}")
    } else {
        format!("{namespace}__{child}")
    }
}

fn combine_tool_description(
    namespace_description: Option<&str>,
    description: Option<&str>,
) -> Option<String> {
    let namespace_description = namespace_description
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let description = description.map(str::trim).filter(|value| !value.is_empty());
    match (namespace_description, description) {
        (Some(namespace), Some(description)) => Some(format!("{namespace}\n\n{description}")),
        (Some(namespace), None) => Some(namespace.to_owned()),
        (None, Some(description)) => Some(description.to_owned()),
        (None, None) => None,
    }
}

fn push_tool(tools: &mut Vec<Tool>, tool: Tool) {
    if let Some(index) = tools.iter().position(|existing| existing.name == tool.name) {
        tools[index] = tool;
    } else {
        tools.push(tool);
    }
}

fn custom_tool_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {"input": {"type": "string"}},
        "required": ["input"],
        "additionalProperties": false
    })
}

fn parse_tool_declarations(
    value: &Value,
    namespace: Option<&str>,
    namespace_description: Option<&str>,
    tools: &mut Vec<Tool>,
    unsupported_tools: &mut Vec<String>,
) -> Result<(), ProtoError> {
    let items = value
        .as_array()
        .ok_or_else(|| ProtoError::invalid_request("tools must be an array."))?;
    for item in items {
        let tool = item
            .as_object()
            .ok_or_else(|| ProtoError::invalid_request("tools[] must be objects."))?;
        let kind = tool
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("function");
        match kind {
            "namespace" => {
                if namespace.is_some() {
                    return Err(ProtoError::unsupported_capability(
                        "tools[].type=namespace",
                        OPENAI_RESPONSES,
                    ));
                }
                let namespace_name = tool
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| ProtoError::missing_field("tools[].name"))?;
                let description = match tool.get("description") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(description)) => Some(description.as_str()),
                    Some(_) => {
                        return Err(ProtoError::invalid_request(
                            "tools[].description must be a string.",
                        ))
                    }
                };
                let children = tool
                    .get("tools")
                    .ok_or_else(|| ProtoError::missing_field("tools[].tools"))?;
                parse_tool_declarations(
                    children,
                    Some(namespace_name),
                    description,
                    tools,
                    unsupported_tools,
                )?;
            }
            "function" | "custom" => {
                let function = tool.get("function").and_then(Value::as_object);
                let name = tool
                    .get("name")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        function
                            .and_then(|function| function.get("name"))
                            .and_then(Value::as_str)
                    })
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| ProtoError::missing_field("tools[].name"))?;
                let description = tool.get("description").and_then(Value::as_str).or_else(|| {
                    function
                        .and_then(|function| function.get("description"))
                        .and_then(Value::as_str)
                });
                let qualified = namespace
                    .map(|namespace| qualify_namespace_tool_name(namespace, name))
                    .unwrap_or_else(|| name.to_owned());
                let parameters = if kind == "custom" {
                    custom_tool_parameters()
                } else {
                    tool.get("parameters")
                        .or_else(|| function.and_then(|function| function.get("parameters")))
                        .cloned()
                        .unwrap_or_else(|| json!({"type": "object", "properties": {}}))
                };
                let cache_control = parse_prompt_cache_breakpoint(
                    tool.get("prompt_cache_breakpoint").or_else(|| {
                        function.and_then(|function| function.get("prompt_cache_breakpoint"))
                    }),
                    OPENAI_RESPONSES,
                )?;
                let strict = if kind == "custom" {
                    None
                } else {
                    parse_optional_bool(
                        tool.get("strict")
                            .or_else(|| function.and_then(|function| function.get("strict"))),
                        "tools[].strict",
                    )?
                };
                push_tool(
                    tools,
                    Tool {
                        name: qualified,
                        original_name: Some(name.to_owned()),
                        namespace: namespace.map(str::to_owned),
                        kind: if kind == "custom" {
                            ToolKind::Custom
                        } else {
                            ToolKind::Function
                        },
                        description: combine_tool_description(namespace_description, description),
                        parameters,
                        cache_control,
                        strict,
                    },
                );
            }
            other => unsupported_tools.push(format!("tools[].type={other}")),
        }
    }
    Ok(())
}

fn parse_tools(object: &Map<String, Value>) -> Result<(Vec<Tool>, Vec<String>), ProtoError> {
    let mut tools = Vec::new();
    let mut unsupported_tools = Vec::new();
    if let Some(value) = object.get("tools").filter(|value| !value.is_null()) {
        parse_tool_declarations(value, None, None, &mut tools, &mut unsupported_tools)?;
    }
    Ok((tools, unsupported_tools))
}

pub(crate) fn resolve_called_tool_name(
    tools: &[Tool],
    raw_name: &str,
    namespace: Option<&str>,
) -> String {
    let raw_name = raw_name.trim();
    if let Some(namespace) = namespace.map(str::trim).filter(|value| !value.is_empty()) {
        return qualify_namespace_tool_name(namespace, raw_name);
    }
    if tools.iter().any(|tool| tool.name == raw_name) {
        return raw_name.to_owned();
    }
    let matches: Vec<&Tool> = tools
        .iter()
        .filter(|tool| tool.original_name.as_deref() == Some(raw_name))
        .collect();
    if matches.len() == 1 {
        return matches[0].name.clone();
    }
    raw_name.to_owned()
}

pub(crate) fn lookup_tool<'a>(tools: &'a [Tool], called_name: &str) -> Option<&'a Tool> {
    if let Some(tool) = tools.iter().find(|tool| tool.name == called_name) {
        return Some(tool);
    }
    let mut matches = tools
        .iter()
        .filter(|tool| tool.original_name.as_deref() == Some(called_name));
    let first = matches.next()?;
    if matches.next().is_none() {
        Some(first)
    } else {
        None
    }
}

fn parse_tool_choice(
    object: &Map<String, Value>,
    tools: &[Tool],
) -> Result<Option<ToolChoice>, ProtoError> {
    match object.get("tool_choice") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(choice)) => match choice.as_str() {
            "auto" => Ok(Some(ToolChoice::Auto)),
            "none" => Ok(Some(ToolChoice::None)),
            "required" => Ok(Some(ToolChoice::Required)),
            other => Err(ProtoError::unsupported_capability(
                format!("tool_choice={other}"),
                OPENAI_RESPONSES,
            )),
        },
        Some(Value::Object(choice)) => {
            let kind = choice.get("type").and_then(Value::as_str).unwrap_or("");
            if !matches!(kind, "function" | "custom") {
                return Err(ProtoError::unsupported_capability(
                    format!("tool_choice.type={kind}"),
                    OPENAI_RESPONSES,
                ));
            }
            let nested = choice.get(kind).and_then(Value::as_object);
            let name = choice
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| nested.and_then(|nested| nested.get("name").and_then(Value::as_str)))
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field("tool_choice.name"))?;
            let namespace = choice.get("namespace").and_then(Value::as_str).or_else(|| {
                nested.and_then(|nested| nested.get("namespace").and_then(Value::as_str))
            });
            Ok(Some(ToolChoice::Tool {
                name: resolve_called_tool_name(tools, name, namespace),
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
    if object.get("stop").is_some_and(|value| !value.is_null()) {
        return Err(ProtoError::unsupported_capability("stop", OPENAI_RESPONSES));
    }
    let model = object
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .ok_or_else(|| ProtoError::missing_field("model"))?
        .to_owned();
    let mut system_blocks: Vec<SystemBlock> = Vec::new();
    if let Some(instructions) = object.get("instructions") {
        match instructions {
            Value::Null => {}
            Value::String(text) => {
                if !text.trim().is_empty() {
                    system_blocks.push(SystemBlock::new(text.clone()));
                }
            }
            Value::Array(parts) => {
                for part in parts {
                    let text = part
                        .as_str()
                        .or_else(|| part.get("text").and_then(Value::as_str));
                    let cache_control = if part.is_object() {
                        parse_prompt_cache_breakpoint(
                            part.get("prompt_cache_breakpoint"),
                            OPENAI_RESPONSES,
                        )?
                    } else {
                        None
                    };
                    if let Some(text) = text {
                        system_blocks.push(SystemBlock::with_cache_control(text, cache_control));
                    }
                }
            }
            _ => {
                return Err(ProtoError::invalid_request(
                    "instructions must be a string or an array.",
                ));
            }
        }
    }
    let (mut tools, mut unsupported_tools) = parse_tools(object)?;
    let mut messages = Vec::new();
    match object.get("input") {
        Some(Value::String(text)) => {
            messages.push(Message::text(Role::User, text.clone()));
        }
        Some(Value::Array(items)) => {
            for item in items {
                parse_input_item(
                    item,
                    &mut messages,
                    &mut system_blocks,
                    &mut tools,
                    &mut unsupported_tools,
                )?;
            }
        }
        Some(Value::Null) | None => {
            return Err(ProtoError::missing_field("input"));
        }
        Some(_) => {
            return Err(ProtoError::invalid_request(
                "input must be a string or an array.",
            ));
        }
    }
    let tool_choice = parse_tool_choice(object, &tools)?;
    let max_tokens =
        parse_optional_i64(object.get("max_output_tokens")).filter(|tokens| *tokens > 0);
    let stop = parse_stop_list(None, "stop")?;
    let thinking = match object.get("reasoning") {
        None | Some(Value::Null) => None,
        Some(Value::Object(reasoning)) => {
            let effort = reasoning
                .get("effort")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|effort| !effort.is_empty())
                .map(|effort| normalize_effort(effort).to_owned());
            Some(ThinkingConfig {
                enabled: true,
                effort,
                budget_tokens: None,
            })
        }
        Some(_) => {
            return Err(ProtoError::invalid_request("reasoning must be an object."));
        }
    };
    let stream = object
        .get("stream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let prompt_cache_options = parse_prompt_cache_options(object)?;
    let prompt_cache_key = parse_prompt_cache_key(object)?;
    let store = parse_optional_bool(object.get("store"), "store")?;
    let metadata = parse_metadata(object)?;
    let parallel_tool_calls =
        parse_optional_bool(object.get("parallel_tool_calls"), "parallel_tool_calls")?;
    let response_format = match object.get("text") {
        None | Some(Value::Null) => None,
        Some(Value::Object(text)) => {
            for key in text.keys() {
                if key != "format" && key != "verbosity" {
                    return Err(ProtoError::unsupported_capability(
                        format!("text.{key}"),
                        OPENAI_RESPONSES,
                    ));
                }
            }
            if let Some(verbosity) = text.get("verbosity").filter(|value| !value.is_null()) {
                let value = verbosity.as_str().ok_or_else(|| {
                    ProtoError::invalid_request("text.verbosity must be a string.")
                })?;
                if !matches!(value, "low" | "medium" | "high") {
                    return Err(ProtoError::unsupported_capability(
                        format!("text.verbosity={value}"),
                        OPENAI_RESPONSES,
                    ));
                }
            }
            parse_openai_response_format(text.get("format"), "text.format", OPENAI_RESPONSES)?
        }
        Some(_) => return Err(ProtoError::invalid_request("text must be an object.")),
    };
    let service_tier = parse_service_tier(object.get("service_tier"), OPENAI_RESPONSES)?;
    if let Some(include) = object.get("include").filter(|value| !value.is_null()) {
        let items = include
            .as_array()
            .ok_or_else(|| ProtoError::invalid_request("include must be an array of strings."))?;
        if items.iter().any(|item| !item.is_string()) {
            return Err(ProtoError::invalid_request(
                "include must be an array of strings.",
            ));
        }
    }
    let mut extra = Map::new();
    for (key, value) in object {
        if !matches!(
            key.as_str(),
            "model"
                | "instructions"
                | "input"
                | "tools"
                | "tool_choice"
                | "temperature"
                | "top_p"
                | "max_output_tokens"
                | "stream"
                | "reasoning"
                | "prompt_cache_options"
                | "prompt_cache_key"
                | "store"
                | "include"
                | "metadata"
                | "text"
                | "parallel_tool_calls"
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
        stream_options: None,
        store,
        metadata,
        extra,
        unsupported_tools,
    })
}

fn custom_input_from_value(input: &Value) -> String {
    match input {
        Value::Object(object) => match object.get("input") {
            Some(Value::String(input)) => input.clone(),
            Some(other) => arguments_to_string(other),
            None => input.to_string(),
        },
        Value::String(input) => input.clone(),
        other => other.to_string(),
    }
}

fn custom_input_from_arguments(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(object)) => match object.get("input") {
            Some(Value::String(input)) => input.clone(),
            Some(other) => arguments_to_string(other),
            None => trimmed.to_owned(),
        },
        Ok(Value::String(input)) => input,
        _ => trimmed.to_owned(),
    }
}

pub fn render_response(response: &ChatResponse) -> Value {
    render_response_with_tools(response, &[])
}

pub fn render_response_with_tools(response: &ChatResponse, tools: &[Tool]) -> Value {
    let mut message_content = Vec::new();
    let mut output_text = String::new();
    let mut reasoning_items = Vec::new();
    let mut function_calls = Vec::new();
    let incomplete_reason = match response.finish_reason {
        FinishReason::Length => Some("max_output_tokens"),
        FinishReason::ContentFilter => Some("content_filter"),
        _ => None,
    };
    let status = if incomplete_reason.is_some() {
        "incomplete"
    } else {
        "completed"
    };
    let base_id = if response.id.is_empty() {
        "resp-mf"
    } else {
        response.id.as_str()
    };
    for block in &response.content {
        match block {
            ContentBlock::Text { text, .. } => {
                output_text.push_str(text);
                message_content.push(json!({
                    "type": "output_text",
                    "text": text,
                    "annotations": []
                }));
            }
            ContentBlock::Thinking {
                thinking,
                signature,
            } => {
                let encrypted = signature
                    .as_deref()
                    .filter(|signature| !signature.is_empty())
                    .map(thinking_signature_carrier)
                    .unwrap_or_default();
                reasoning_items.push(json!({
                    "type": "reasoning",
                    "id": format!("rs_{base_id}_{}", reasoning_items.len()),
                    "status": status,
                    "encrypted_content": encrypted,
                    "summary": [{"type": "summary_text", "text": thinking}]
                }));
            }
            ContentBlock::RedactedThinking { data } => {
                reasoning_items.push(json!({
                    "type": "reasoning",
                    "id": format!("rs_{base_id}_{}", reasoning_items.len()),
                    "status": status,
                    "encrypted_content": redacted_thinking_carrier(data),
                    "summary": []
                }));
            }
            ContentBlock::ToolUse {
                id, name, input, ..
            } => {
                let tool = lookup_tool(tools, name);
                let wire_name = tool
                    .and_then(|tool| tool.original_name.as_deref())
                    .unwrap_or(name.as_str());
                let mut item = if tool.is_some_and(|tool| tool.kind == ToolKind::Custom) {
                    json!({
                        "type": "custom_tool_call",
                        "id": format!("ctc_{id}"),
                        "call_id": id,
                        "name": wire_name,
                        "input": custom_input_from_value(input),
                        "status": status
                    })
                } else {
                    json!({
                        "type": "function_call",
                        "id": format!("fc_{id}"),
                        "call_id": id,
                        "name": wire_name,
                        "arguments": arguments_to_string(input),
                        "status": status
                    })
                };
                if let Some(namespace) = tool.and_then(|tool| tool.namespace.as_deref()) {
                    item["namespace"] = json!(namespace);
                }
                function_calls.push(item);
            }
            _ => {}
        }
    }
    let mut output = reasoning_items;
    if !message_content.is_empty() || function_calls.is_empty() {
        output.push(json!({
            "type": "message",
            "id": format!("msg_{base_id}"),
            "status": status,
            "role": "assistant",
            "content": message_content
        }));
    }
    output.extend(function_calls);
    let mut body = json!({
        "id": base_id,
        "object": "response",
        "created_at": 0,
        "status": status,
        "model": response.model,
        "output": output,
        "output_text": output_text
    });
    if let Some(reason) = incomplete_reason {
        body["incomplete_details"] = json!({"reason": reason});
    }
    let usage = map_usage_for(OPENAI_RESPONSES, &response.usage_raw);
    if !usage.is_null() {
        body["usage"] = usage;
    }
    body
}

pub fn render_error(error: &ProtocolError) -> (u16, Value) {
    render_openai_error(error)
}

struct TextItem {
    item_id: String,
    output_index: u64,
    buffer: String,
    done: bool,
}

struct ReasoningItem {
    item_id: String,
    output_index: u64,
    buffer: String,
    signature: String,
    redacted: Option<String>,
    done: bool,
}

struct ToolItem {
    ir_index: usize,
    item_id: String,
    call_id: String,
    name: String,
    namespace: Option<String>,
    custom: bool,
    output_index: u64,
    arguments: String,
    added: bool,
    done: bool,
}

/// OpenAI Responses 流式编码器。
pub struct StreamEncoder {
    model: String,
    id: String,
    started: bool,
    finished: bool,
    seq: u64,
    next_output_index: u64,
    text_item: Option<TextItem>,
    reasoning_items: Vec<ReasoningItem>,
    active_reasoning: Option<usize>,
    tool_items: Vec<ToolItem>,
    tools: Vec<Tool>,
    last_usage: Value,
    finish_reason: Option<FinishReason>,
}

impl StreamEncoder {
    pub fn new(model: impl Into<String>) -> Self {
        Self::new_with_tools(model, Vec::new())
    }

    pub fn new_with_tools(model: impl Into<String>, tools: Vec<Tool>) -> Self {
        Self {
            model: model.into(),
            id: "resp-mf".to_owned(),
            started: false,
            finished: false,
            seq: 0,
            next_output_index: 0,
            text_item: None,
            reasoning_items: Vec::new(),
            active_reasoning: None,
            tool_items: Vec::new(),
            tools,
            last_usage: Value::Null,
            finish_reason: None,
        }
    }

    fn make_event(seq: &mut u64, event_type: &str, mut payload: Value) -> String {
        if let Some(object) = payload.as_object_mut() {
            object.insert("type".to_owned(), json!(event_type));
            object.insert("sequence_number".to_owned(), json!(*seq));
        } else {
            payload = json!({
                "type": event_type,
                "sequence_number": *seq
            });
        }
        *seq += 1;
        format!("event: {event_type}\ndata: {payload}\n\n")
    }

    fn emit(&mut self, event_type: &str, payload: Value) -> String {
        Self::make_event(&mut self.seq, event_type, payload)
    }

    fn ensure_started(&mut self, out: &mut String) {
        if self.started {
            return;
        }
        self.started = true;
        let response = json!({
            "id": self.id,
            "object": "response",
            "created_at": 0,
            "status": "in_progress",
            "model": self.model,
            "output": []
        });
        let frame = self.emit("response.created", json!({"response": response}));
        out.push_str(&frame);
        let response = json!({
            "id": self.id,
            "object": "response",
            "created_at": 0,
            "status": "in_progress",
            "model": self.model,
            "output": []
        });
        let frame = self.emit("response.in_progress", json!({"response": response}));
        out.push_str(&frame);
    }

    fn take_output_index(&mut self) -> u64 {
        let index = self.next_output_index;
        self.next_output_index += 1;
        index
    }

    fn start_reasoning_item(&mut self, out: &mut String, redacted: Option<String>) -> usize {
        let output_index = self.take_output_index();
        let index = self.reasoning_items.len();
        let item_id = format!("rs_{}_{}", self.id, index);
        let encrypted = redacted
            .as_deref()
            .map(redacted_thinking_carrier)
            .unwrap_or_default();
        let frame = self.emit(
            "response.output_item.added",
            json!({
                "output_index": output_index,
                "item": {
                    "id": item_id,
                    "type": "reasoning",
                    "status": "in_progress",
                    "encrypted_content": encrypted,
                    "summary": []
                }
            }),
        );
        out.push_str(&frame);
        if redacted.is_none() {
            let frame = self.emit(
                "response.reasoning_summary_part.added",
                json!({
                    "item_id": item_id,
                    "output_index": output_index,
                    "summary_index": 0,
                    "part": {"type": "summary_text", "text": ""}
                }),
            );
            out.push_str(&frame);
        }
        self.reasoning_items.push(ReasoningItem {
            item_id,
            output_index,
            buffer: String::new(),
            signature: String::new(),
            redacted,
            done: false,
        });
        index
    }

    fn ensure_active_reasoning(&mut self, out: &mut String) -> usize {
        if let Some(index) = self.active_reasoning {
            if self
                .reasoning_items
                .get(index)
                .is_some_and(|item| !item.done)
            {
                return index;
            }
        }
        let index = self.start_reasoning_item(out, None);
        self.active_reasoning = Some(index);
        index
    }
}

impl StreamEncoder {
    fn finalize_open_items(&mut self, out: &mut String, item_status: &str) -> Vec<Value> {
        let mut completed_items: Vec<(u64, Value)> = Vec::new();
        if let Some(item) = self.text_item.as_mut() {
            if !item.done {
                item.done = true;
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.output_text.done",
                    json!({
                        "item_id": item.item_id,
                        "output_index": item.output_index,
                        "content_index": 0,
                        "text": item.buffer
                    }),
                );
                out.push_str(&frame);
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.content_part.done",
                    json!({
                        "item_id": item.item_id,
                        "output_index": item.output_index,
                        "content_index": 0,
                        "part": {
                            "type": "output_text",
                            "text": item.buffer,
                            "annotations": []
                        }
                    }),
                );
                out.push_str(&frame);
                let output_item = json!({
                    "id": item.item_id,
                    "type": "message",
                    "status": item_status,
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": item.buffer,
                        "annotations": []
                    }]
                });
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.output_item.done",
                    json!({
                        "output_index": item.output_index,
                        "item": output_item
                    }),
                );
                out.push_str(&frame);
                completed_items.push((item.output_index, output_item));
            }
        }
        for index in 0..self.reasoning_items.len() {
            if self.reasoning_items[index].done {
                continue;
            }
            let (item_id, output_index, buffer, encrypted, redacted) = {
                let item = &mut self.reasoning_items[index];
                item.done = true;
                let encrypted = if let Some(redacted) = &item.redacted {
                    redacted_thinking_carrier(redacted)
                } else if !item.signature.is_empty() {
                    thinking_signature_carrier(&item.signature)
                } else {
                    String::new()
                };
                (
                    item.item_id.clone(),
                    item.output_index,
                    item.buffer.clone(),
                    encrypted,
                    item.redacted.is_some(),
                )
            };
            if !redacted {
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.reasoning_summary_text.done",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "summary_index": 0,
                        "text": buffer
                    }),
                );
                out.push_str(&frame);
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.reasoning_summary_part.done",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "summary_index": 0,
                        "part": {"type": "summary_text", "text": buffer}
                    }),
                );
                out.push_str(&frame);
            }
            let summary = if redacted {
                json!([])
            } else {
                json!([{"type": "summary_text", "text": buffer}])
            };
            let output_item = json!({
                "id": item_id,
                "type": "reasoning",
                "status": item_status,
                "encrypted_content": encrypted,
                "summary": summary
            });
            let frame = Self::make_event(
                &mut self.seq,
                "response.output_item.done",
                json!({
                    "output_index": output_index,
                    "item": output_item
                }),
            );
            out.push_str(&frame);
            completed_items.push((output_index, output_item));
        }
        for index in 0..self.tool_items.len() {
            if self.tool_items[index].done {
                continue;
            }
            self.tool_items[index].done = true;
            let (item_id, output_index, call_id, name, namespace, custom, arguments) = {
                let item = &self.tool_items[index];
                (
                    item.item_id.clone(),
                    item.output_index,
                    item.call_id.clone(),
                    item.name.clone(),
                    item.namespace.clone(),
                    item.custom,
                    item.arguments.clone(),
                )
            };
            if custom {
                let input = custom_input_from_arguments(&arguments);
                if !input.is_empty() {
                    let frame = Self::make_event(
                        &mut self.seq,
                        "response.custom_tool_call_input.delta",
                        json!({
                            "item_id": item_id,
                            "output_index": output_index,
                            "delta": input
                        }),
                    );
                    out.push_str(&frame);
                }
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.custom_tool_call_input.done",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "input": input
                    }),
                );
                out.push_str(&frame);
                let mut output_item = json!({
                    "id": item_id,
                    "type": "custom_tool_call",
                    "status": item_status,
                    "call_id": call_id,
                    "name": name,
                    "input": input
                });
                if let Some(namespace) = namespace {
                    output_item["namespace"] = json!(namespace);
                }
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.output_item.done",
                    json!({
                        "output_index": output_index,
                        "item": output_item
                    }),
                );
                out.push_str(&frame);
                completed_items.push((output_index, output_item));
            } else {
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.function_call_arguments.done",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "arguments": arguments
                    }),
                );
                out.push_str(&frame);
                let mut output_item = json!({
                    "id": item_id,
                    "type": "function_call",
                    "status": item_status,
                    "call_id": call_id,
                    "name": name,
                    "arguments": arguments
                });
                if let Some(namespace) = namespace {
                    output_item["namespace"] = json!(namespace);
                }
                let frame = Self::make_event(
                    &mut self.seq,
                    "response.output_item.done",
                    json!({
                        "output_index": output_index,
                        "item": output_item
                    }),
                );
                out.push_str(&frame);
                completed_items.push((output_index, output_item));
            }
        }
        completed_items.sort_by_key(|(index, _)| *index);
        completed_items.into_iter().map(|(_, item)| item).collect()
    }
}

impl SseEncoder for StreamEncoder {
    fn protocol(&self) -> &'static str {
        OPENAI_RESPONSES
    }

    fn encode(&mut self, event: &StreamEvent) -> String {
        let mut out = String::new();
        if self.finished {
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
                self.active_reasoning = None;
                if self.text_item.is_none() {
                    let output_index = self.take_output_index();
                    let item_id = format!("msg_{}", self.id);
                    let frame = self.emit(
                        "response.output_item.added",
                        json!({
                            "output_index": output_index,
                            "item": {
                                "id": item_id,
                                "type": "message",
                                "status": "in_progress",
                                "role": "assistant",
                                "content": []
                            }
                        }),
                    );
                    out.push_str(&frame);
                    let frame = self.emit(
                        "response.content_part.added",
                        json!({
                            "item_id": item_id,
                            "output_index": output_index,
                            "content_index": 0,
                            "part": {"type": "output_text", "text": "", "annotations": []}
                        }),
                    );
                    out.push_str(&frame);
                    self.text_item = Some(TextItem {
                        item_id,
                        output_index,
                        buffer: String::new(),
                        done: false,
                    });
                }
                let Some(item) = self.text_item.as_mut() else {
                    return out;
                };
                item.buffer.push_str(text);
                let item_id = item.item_id.clone();
                let output_index = item.output_index;
                let frame = self.emit(
                    "response.output_text.delta",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "content_index": 0,
                        "delta": text
                    }),
                );
                out.push_str(&frame);
            }
            StreamEvent::ThinkingDelta { thinking } => {
                self.ensure_started(&mut out);
                let index = self.ensure_active_reasoning(&mut out);
                let item = &mut self.reasoning_items[index];
                item.buffer.push_str(thinking);
                let item_id = item.item_id.clone();
                let output_index = item.output_index;
                let frame = self.emit(
                    "response.reasoning_summary_text.delta",
                    json!({
                        "item_id": item_id,
                        "output_index": output_index,
                        "summary_index": 0,
                        "delta": thinking
                    }),
                );
                out.push_str(&frame);
            }
            StreamEvent::ThinkingSignatureDelta { signature } => {
                self.ensure_started(&mut out);
                let index = self.ensure_active_reasoning(&mut out);
                self.reasoning_items[index].signature.push_str(signature);
            }
            StreamEvent::RedactedThinking { data } => {
                self.ensure_started(&mut out);
                self.start_reasoning_item(&mut out, Some(data.clone()));
                self.active_reasoning = None;
            }
            StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
                ..
            } => {
                self.ensure_started(&mut out);
                self.active_reasoning = None;
                let existing = self
                    .tool_items
                    .iter()
                    .position(|item| item.ir_index == *index);
                let position = match existing {
                    Some(position) => position,
                    None => {
                        let output_index = self.take_output_index();
                        let call_id = id.clone().unwrap_or_else(|| format!("call_{index}"));
                        let tool = name
                            .as_deref()
                            .and_then(|name| lookup_tool(&self.tools, name));
                        let custom = tool.is_some_and(|tool| tool.kind == ToolKind::Custom);
                        let wire_name = tool
                            .and_then(|tool| tool.original_name.clone())
                            .or_else(|| name.clone())
                            .unwrap_or_default();
                        let namespace = tool.and_then(|tool| tool.namespace.clone());
                        let item_id = if custom {
                            format!("ctc_{call_id}")
                        } else {
                            format!("fc_{call_id}")
                        };
                        self.tool_items.push(ToolItem {
                            ir_index: *index,
                            item_id,
                            call_id,
                            name: wire_name,
                            namespace,
                            custom,
                            output_index,
                            arguments: String::new(),
                            added: false,
                            done: false,
                        });
                        self.tool_items.len() - 1
                    }
                };
                let added_frame = if self.tool_items[position].added {
                    None
                } else {
                    self.tool_items[position].added = true;
                    if let Some(id) = id {
                        if self.tool_items[position].call_id.starts_with("call_") {
                            self.tool_items[position].call_id = id.clone();
                        }
                    }
                    if let Some(raw_name) = name {
                        if let Some(tool) = lookup_tool(&self.tools, raw_name) {
                            self.tool_items[position].name = tool.wire_name().to_owned();
                            self.tool_items[position].namespace = tool.namespace.clone();
                            self.tool_items[position].custom = tool.kind == ToolKind::Custom;
                        } else if self.tool_items[position].name.is_empty() {
                            self.tool_items[position].name = raw_name.clone();
                        }
                    }
                    let (output_index, item_json) = {
                        let item = &mut self.tool_items[position];
                        item.item_id = if item.custom {
                            format!("ctc_{}", item.call_id)
                        } else {
                            format!("fc_{}", item.call_id)
                        };
                        let mut item_json = json!({
                            "id": item.item_id,
                            "type": if item.custom { "custom_tool_call" } else { "function_call" },
                            "status": "in_progress",
                            "call_id": item.call_id,
                            "name": item.name
                        });
                        if item.custom {
                            item_json["input"] = json!("");
                        } else {
                            item_json["arguments"] = json!("");
                        }
                        if let Some(namespace) = &item.namespace {
                            item_json["namespace"] = json!(namespace);
                        }
                        (item.output_index, item_json)
                    };
                    Some(self.emit(
                        "response.output_item.added",
                        json!({
                            "output_index": output_index,
                            "item": item_json
                        }),
                    ))
                };
                if let Some(frame) = added_frame {
                    out.push_str(&frame);
                }
                self.tool_items[position]
                    .arguments
                    .push_str(arguments_delta);
                if !arguments_delta.is_empty() && !self.tool_items[position].custom {
                    let item = &self.tool_items[position];
                    let item_id = item.item_id.clone();
                    let output_index = item.output_index;
                    let frame = self.emit(
                        "response.function_call_arguments.delta",
                        json!({
                            "item_id": item_id,
                            "output_index": output_index,
                            "delta": arguments_delta
                        }),
                    );
                    out.push_str(&frame);
                }
            }
            StreamEvent::Usage(raw) => {
                if !raw_usage_is_empty(raw) {
                    self.last_usage = merge_usage_docs(&self.last_usage, raw);
                }
            }
            StreamEvent::MessageStop { finish_reason } => {
                if self.finish_reason.is_none() {
                    self.finish_reason = Some(finish_reason.clone().unwrap_or(FinishReason::Stop));
                }
            }
            StreamEvent::Error(error) => {
                self.ensure_started(&mut out);
                let output = self.finalize_open_items(&mut out, "incomplete");
                let frame = self.emit(
                    "error",
                    json!({
                        "code": error.code,
                        "message": error.message,
                        "param": error.param
                    }),
                );
                out.push_str(&frame);
                let mut response = json!({
                    "id": self.id,
                    "object": "response",
                    "created_at": 0,
                    "status": "failed",
                    "model": self.model,
                    "output": output,
                    "error": {
                        "code": error.code,
                        "type": error.error_type,
                        "message": error.message,
                        "param": error.param
                    }
                });
                if !raw_usage_is_empty(&self.last_usage) {
                    response["usage"] = map_usage_for(OPENAI_RESPONSES, &self.last_usage);
                }
                let frame = self.emit("response.failed", json!({"response": response}));
                out.push_str(&frame);
                self.finished = true;
            }
        }
        out
    }

    fn finish(&mut self) -> String {
        if self.finished {
            return String::new();
        }
        self.finished = true;
        let mut out = String::new();
        self.ensure_started(&mut out);

        let incomplete_reason = match self.finish_reason {
            Some(FinishReason::Length) => Some("max_output_tokens"),
            Some(FinishReason::ContentFilter) => Some("content_filter"),
            _ => None,
        };
        let item_status = if incomplete_reason.is_some() {
            "incomplete"
        } else {
            "completed"
        };
        let output = self.finalize_open_items(&mut out, item_status);
        let status = if incomplete_reason.is_some() {
            "incomplete"
        } else {
            "completed"
        };
        let mut response = json!({
            "id": self.id,
            "object": "response",
            "created_at": 0,
            "status": status,
            "model": self.model,
            "output": output
        });
        if let Some(reason) = incomplete_reason {
            response["incomplete_details"] = json!({"reason": reason});
        }
        if !raw_usage_is_empty(&self.last_usage) {
            response["usage"] = map_usage_for(OPENAI_RESPONSES, &self.last_usage);
        }
        let event_type = if incomplete_reason.is_some() {
            "response.incomplete"
        } else {
            "response.completed"
        };
        let frame = self.emit(event_type, json!({"response": response}));
        out.push_str(&frame);
        out
    }
}
