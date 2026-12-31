//! 入口适配器：客户端协议 → IR；IR → 响应 / SSE / 错误。
//!
//! 流式由有状态 [`SseEncoder`] 逐事件编码；终止帧（含 usage 的收尾/结束标记）
//! 在 [`SseEncoder::finish`] 输出，以便上游 usage 事件晚于 finish_reason 到达时仍能完整带入。

pub mod anthropic_messages;
pub mod gemini_generate_content;
pub mod openai_chat;
pub mod openai_responses;

use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    CacheControl, ChatRequest, ChatResponse, ResponseFormat, ServiceTier, StreamEvent, Tool,
    ANTHROPIC_MESSAGES, OPENAI_CHAT, OPENAI_RESPONSES,
};

/// 入口流式编码器（有状态，逐事件输出 SSE 文本帧）。
pub trait SseEncoder: Send {
    fn protocol(&self) -> &'static str;
    fn encode(&mut self, event: &StreamEvent) -> String;
    fn finish(&mut self) -> String;
}

/// 按入口协议解析客户端请求为 IR。
pub fn parse_request(protocol: &str, body: &serde_json::Value) -> Result<ChatRequest, ProtoError> {
    match protocol {
        crate::ir::OPENAI_CHAT => openai_chat::parse_request(body),
        crate::ir::OPENAI_RESPONSES => openai_responses::parse_request(body),
        crate::ir::ANTHROPIC_MESSAGES => anthropic_messages::parse_request(body),
        crate::ir::GEMINI_GENERATE_CONTENT => gemini_generate_content::parse_request(body),
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 按入口协议渲染非流式响应。
pub fn render_response(
    protocol: &str,
    response: &ChatResponse,
) -> Result<serde_json::Value, ProtoError> {
    render_response_with_tools(protocol, response, &[])
}

/// 按入口协议渲染非流式响应，并携带请求工具声明以恢复 Responses namespace/custom 工具调用身份。
pub fn render_response_with_tools(
    protocol: &str,
    response: &ChatResponse,
    tools: &[Tool],
) -> Result<serde_json::Value, ProtoError> {
    match protocol {
        crate::ir::OPENAI_CHAT => Ok(openai_chat::render_response(response)),
        crate::ir::OPENAI_RESPONSES => Ok(openai_responses::render_response_with_tools(
            response, tools,
        )),
        crate::ir::ANTHROPIC_MESSAGES => Ok(anthropic_messages::render_response(response)),
        crate::ir::GEMINI_GENERATE_CONTENT => {
            Ok(gemini_generate_content::render_response(response))
        }
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 按入口协议格式渲染错误体，返回 `(http_status, json_body)`。
pub fn render_error(protocol: &str, error: &ProtocolError) -> (u16, serde_json::Value) {
    match protocol {
        crate::ir::ANTHROPIC_MESSAGES => anthropic_messages::render_error(error),
        crate::ir::OPENAI_RESPONSES => openai_responses::render_error(error),
        crate::ir::GEMINI_GENERATE_CONTENT => gemini_generate_content::render_error(error),
        _ => openai_chat::render_error(error),
    }
}

/// 构造入口流式编码器。
pub fn build_encoder(protocol: &str, model: &str) -> Result<Box<dyn SseEncoder>, ProtoError> {
    build_encoder_with_tools(protocol, model, &[])
}

/// 构造入口流式编码器，并携带请求工具声明以恢复 Responses namespace/custom 工具调用身份。
pub fn build_encoder_with_tools(
    protocol: &str,
    model: &str,
    tools: &[Tool],
) -> Result<Box<dyn SseEncoder>, ProtoError> {
    match protocol {
        crate::ir::OPENAI_CHAT => Ok(Box::new(openai_chat::StreamEncoder::new(model))),
        crate::ir::OPENAI_RESPONSES => Ok(Box::new(
            openai_responses::StreamEncoder::new_with_tools(model, tools.to_vec()),
        )),
        crate::ir::ANTHROPIC_MESSAGES => {
            Ok(Box::new(anthropic_messages::StreamEncoder::new(model)))
        }
        crate::ir::GEMINI_GENERATE_CONTENT => {
            Ok(Box::new(gemini_generate_content::StreamEncoder::new(model)))
        }
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 单事件便捷渲染（等价于新建编码器 encode 一次；完整流请使用有状态编码器）。
pub fn render_sse(protocol: &str, model: &str, event: &StreamEvent) -> String {
    match build_encoder(protocol, model) {
        Ok(mut encoder) => encoder.encode(event),
        Err(_) => String::new(),
    }
}

/// 解析 Anthropic `cache_control`（`{type:"ephemeral", ttl?}`）。
pub(crate) fn parse_cache_control(
    value: Option<&serde_json::Value>,
    protocol: &str,
) -> Result<Option<CacheControl>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("cache_control must be an object."))?;
    if let Some(kind) = object.get("type").and_then(serde_json::Value::as_str) {
        if kind != "ephemeral" {
            return Err(ProtoError::unsupported_capability(
                format!("cache_control.type={kind}"),
                protocol,
            ));
        }
    }
    let ttl = match object.get("ttl") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(ttl)) if matches!(ttl.as_str(), "5m" | "1h") => {
            Some(ttl.clone())
        }
        Some(other) => {
            return Err(ProtoError::unsupported_capability(
                format!("cache_control.ttl={other}"),
                protocol,
            ));
        }
    };
    Ok(Some(CacheControl::new(ttl)))
}

/// 解析 OpenAI `prompt_cache_breakpoint`（`{mode:"explicit", ttl?}`）。
pub(crate) fn parse_prompt_cache_breakpoint(
    value: Option<&serde_json::Value>,
    protocol: &str,
) -> Result<Option<CacheControl>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("prompt_cache_breakpoint must be an object."))?;
    if let Some(mode) = object.get("mode").and_then(serde_json::Value::as_str) {
        if mode != "explicit" {
            return Err(ProtoError::unsupported_capability(
                format!("prompt_cache_breakpoint.mode={mode}"),
                protocol,
            ));
        }
    }
    let ttl = match object.get("ttl") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(ttl)) if matches!(ttl.as_str(), "30m" | "12h") => {
            Some(ttl.clone())
        }
        Some(other) => {
            return Err(ProtoError::unsupported_capability(
                format!("prompt_cache_breakpoint.ttl={other}"),
                protocol,
            ));
        }
    };
    Ok(Some(CacheControl::new(ttl)))
}

/// 解析 OpenAI `prompt_cache_options`（保留原始对象，校验已知字段）。
pub(crate) fn parse_prompt_cache_options(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<serde_json::Value>, ProtoError> {
    let Some(value) = object
        .get("prompt_cache_options")
        .filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    let options = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request("prompt_cache_options must be an object."))?;
    if let Some(mode) = options.get("mode").and_then(serde_json::Value::as_str) {
        if !matches!(mode, "implicit" | "explicit") {
            return Err(ProtoError::invalid_request(
                "prompt_cache_options.mode must be `implicit` or `explicit`.",
            ));
        }
    }
    if let Some(ttl) = options.get("ttl") {
        if !ttl.as_str().is_some_and(|ttl| matches!(ttl, "30m" | "12h")) {
            return Err(ProtoError::invalid_request(
                "prompt_cache_options.ttl must be `30m` or `12h`.",
            ));
        }
    }
    Ok(Some(value.clone()))
}

pub(crate) fn parse_optional_bool(
    value: Option<&serde_json::Value>,
    field: &str,
) -> Result<Option<bool>, ProtoError> {
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(ProtoError::invalid_request(format!(
            "{field} must be a boolean."
        ))),
    }
}

pub(crate) fn parse_service_tier(
    value: Option<&serde_json::Value>,
    protocol: &str,
) -> Result<Option<ServiceTier>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let raw = value
        .as_str()
        .ok_or_else(|| ProtoError::invalid_request("service_tier must be a string."))?;
    let normalized = raw.trim().to_ascii_lowercase();
    let parsed = match protocol {
        ANTHROPIC_MESSAGES => match normalized.as_str() {
            "auto" => Some(ServiceTier::Auto),
            "standard_only" => Some(ServiceTier::Standard),
            _ => None,
        },
        OPENAI_CHAT | OPENAI_RESPONSES => match normalized.as_str() {
            "auto" => Some(ServiceTier::Auto),
            "default" => Some(ServiceTier::Standard),
            "flex" => Some(ServiceTier::Flex),
            "priority" => Some(ServiceTier::Priority),
            _ => None,
        },
        _ => None,
    };
    parsed
        .map(Some)
        .ok_or_else(|| ProtoError::unsupported_capability(format!("service_tier={raw}"), protocol))
}

pub(crate) fn parse_openai_response_format(
    value: Option<&serde_json::Value>,
    field: &str,
    protocol: &str,
) -> Result<Option<ResponseFormat>, ProtoError> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let object = value
        .as_object()
        .ok_or_else(|| ProtoError::invalid_request(format!("{field} must be an object.")))?;
    let kind = object
        .get("type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    match kind {
        "text" => Ok(Some(ResponseFormat::Text)),
        "json_object" => Ok(Some(ResponseFormat::JsonObject)),
        "json_schema" => {
            let nested = object.get("json_schema");
            if nested.is_some_and(|value| !value.is_object() && !value.is_null()) {
                return Err(ProtoError::invalid_request(format!(
                    "{field}.json_schema must be an object."
                )));
            }
            let schema_object = nested
                .and_then(serde_json::Value::as_object)
                .unwrap_or(object);
            let name = schema_object
                .get("name")
                .and_then(serde_json::Value::as_str)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| ProtoError::missing_field(format!("{field}.name")))?
                .to_owned();
            let schema = schema_object
                .get("schema")
                .cloned()
                .ok_or_else(|| ProtoError::missing_field(format!("{field}.schema")))?;
            let description = match schema_object.get("description") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(description)) => Some(description.clone()),
                Some(_) => {
                    return Err(ProtoError::invalid_request(format!(
                        "{field}.description must be a string."
                    )));
                }
            };
            let strict =
                parse_optional_bool(schema_object.get("strict"), &format!("{field}.strict"))?;
            Ok(Some(ResponseFormat::JsonSchema {
                name,
                description,
                schema,
                strict,
            }))
        }
        other => Err(ProtoError::unsupported_capability(
            format!("{field}.type={other}"),
            protocol,
        )),
    }
}

pub(crate) fn parse_metadata(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<serde_json::Map<String, serde_json::Value>>, ProtoError> {
    match object.get("metadata") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Object(metadata)) => Ok(Some(metadata.clone())),
        Some(_) => Err(ProtoError::invalid_request("metadata must be an object.")),
    }
}

pub(crate) fn parse_prompt_cache_key(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<String>, ProtoError> {
    match object.get("prompt_cache_key") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(key)) => Ok(Some(key.clone())),
        Some(_) => Err(ProtoError::invalid_request(
            "prompt_cache_key must be a string.",
        )),
    }
}

/// 解析非负整数选项（数字或数字字符串）。
pub(crate) fn parse_optional_i64(value: Option<&serde_json::Value>) -> Option<i64> {
    value.and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

/// 解析浮点采样参数。
pub(crate) fn parse_optional_f64(value: Option<&serde_json::Value>) -> Option<f64> {
    value.and_then(serde_json::Value::as_f64)
}

/// 解析字符串或字符串数组形式的 stop。
pub(crate) fn parse_stop_list(
    value: Option<&serde_json::Value>,
    field: &str,
) -> Result<Vec<String>, ProtoError> {
    match value {
        None | Some(serde_json::Value::Null) => Ok(Vec::new()),
        Some(serde_json::Value::String(text)) => {
            if text.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![text.clone()])
            }
        }
        Some(serde_json::Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let text = item.as_str().ok_or_else(|| {
                    ProtoError::invalid_request(format!("{field} must contain only strings."))
                })?;
                out.push(text.to_owned());
            }
            Ok(out)
        }
        Some(_) => Err(ProtoError::invalid_request(format!(
            "{field} must be a string or an array of strings."
        ))),
    }
}

/// 构造 OpenAI 风格错误体的共享实现。
pub(crate) fn render_openai_error(error: &ProtocolError) -> (u16, serde_json::Value) {
    (error.http_status, error.to_openai_json())
}

/// Anthropic 错误类型（按 HTTP 状态映射）。
pub(crate) fn anthropic_error_type(status: u16) -> &'static str {
    match status {
        400 => "invalid_request_error",
        401 => "authentication_error",
        402 => "insufficient_quota",
        403 => "permission_error",
        404 => "not_found_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        529 => "overloaded_error",
        500..=599 => "api_error",
        _ => "invalid_request_error",
    }
}
