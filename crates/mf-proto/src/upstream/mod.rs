//! 上游适配器：IR → 上游请求；上游响应 / SSE → IR；原始 usage 捕获与错误映射。

pub mod anthropic_messages;
pub mod gemini_generate_content;
pub mod openai_chat;
pub mod openai_responses;

use crate::error::{ProtoError, ProtocolError};
use crate::ir::{
    ChatRequest, ChatResponse, StreamEvent, ANTHROPIC_MESSAGES, GEMINI_GENERATE_CONTENT,
    OPENAI_CHAT, OPENAI_RESPONSES,
};
use serde_json::Value;
use std::collections::HashMap;

/// 上游流式解码器（有状态，逐 SSE data 负载产出 IR 事件）。
pub trait StreamDecoder: Send {
    fn decode(&mut self, data: &str) -> Vec<StreamEvent>;
    fn finish(&mut self) -> Vec<StreamEvent>;
}

/// 上游协议缺省输出上限（Anthropic 需要显式 `max_tokens`，默认 32000）。
pub fn default_max_tokens_for_protocol(protocol: &str) -> i64 {
    match protocol {
        crate::ir::ANTHROPIC_MESSAGES => {
            crate::upstream::anthropic_messages::DEFAULT_ANTHROPIC_MAX_TOKENS
        }
        _ => 1024,
    }
}

/// 上游协议相对路径后缀（不自动补 `/v1`；最终 URL = base.trim_end('/') + "/" + suffix）。
pub fn endpoint_suffix(protocol: &str) -> Option<&'static str> {
    match protocol {
        OPENAI_CHAT => Some("chat/completions"),
        OPENAI_RESPONSES => Some("responses"),
        ANTHROPIC_MESSAGES => Some("v1/messages"),
        GEMINI_GENERATE_CONTENT => Some(gemini_generate_content::ENDPOINT_SUFFIX),
        _ => None,
    }
}

/// 上游请求相对路径（含 query 时一并返回）；`model` 仅对路径含模型名的协议生效。
pub fn endpoint_path(protocol: &str, model: &str, stream: bool) -> Option<String> {
    match protocol {
        OPENAI_CHAT => Some("chat/completions".to_owned()),
        OPENAI_RESPONSES => Some("responses".to_owned()),
        ANTHROPIC_MESSAGES => Some("v1/messages".to_owned()),
        GEMINI_GENERATE_CONTENT => {
            let model = model.trim().trim_start_matches("models/");
            let action = if stream {
                "streamGenerateContent?alt=sse"
            } else {
                "generateContent"
            };
            Some(format!("v1beta/models/{model}:{action}"))
        }
        _ => None,
    }
}

/// canonical 转换结果：上游请求体 + 因目标协议不支持而被丢弃的字段列表。
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltRequest {
    pub body: Value,
    pub dropped_fields: Vec<String>,
}

pub(crate) fn record_dropped_field(dropped: &mut Vec<String>, field: impl Into<String>) {
    let field = field.into();
    if !field.is_empty() && !dropped.iter().any(|existing| existing == &field) {
        dropped.push(field);
    }
}

/// 构造上游请求体（`upstream_model` 为重写后的上游模型名）；unsupported 字段直接丢弃，
/// 调用方需使用 [`build_request_with_report`] 获取丢弃列表用于日志/可观测。
pub fn build_request(
    protocol: &str,
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<Value, ProtoError> {
    build_request_with_report(protocol, request, upstream_model, stream).map(|built| built.body)
}

/// 构造上游请求体并返回被丢弃的不支持字段列表（仅 canonical 协议转换使用）。
pub fn build_request_with_report(
    protocol: &str,
    request: &ChatRequest,
    upstream_model: &str,
    stream: bool,
) -> Result<BuiltRequest, ProtoError> {
    match protocol {
        OPENAI_CHAT => openai_chat::build_request(request, upstream_model, stream),
        OPENAI_RESPONSES => openai_responses::build_request(request, upstream_model, stream),
        ANTHROPIC_MESSAGES => anthropic_messages::build_request(request, upstream_model, stream),
        GEMINI_GENERATE_CONTENT => {
            gemini_generate_content::build_request(request, upstream_model, stream)
        }
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 解析上游非流式响应为 IR（usage 原始捕获不裁剪）。
pub fn parse_response(protocol: &str, body: &Value) -> Result<ChatResponse, ProtoError> {
    match protocol {
        OPENAI_CHAT => openai_chat::parse_response(body),
        OPENAI_RESPONSES => openai_responses::parse_response(body),
        ANTHROPIC_MESSAGES => anthropic_messages::parse_response(body),
        GEMINI_GENERATE_CONTENT => gemini_generate_content::parse_response(body),
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 构造上游流式解码器。
pub fn build_decoder(protocol: &str) -> Result<Box<dyn StreamDecoder>, ProtoError> {
    match protocol {
        OPENAI_CHAT => Ok(Box::new(openai_chat::Decoder::default())),
        OPENAI_RESPONSES => Ok(Box::new(openai_responses::Decoder::default())),
        ANTHROPIC_MESSAGES => Ok(Box::new(anthropic_messages::Decoder::default())),
        GEMINI_GENERATE_CONTENT => Ok(Box::new(gemini_generate_content::Decoder::default())),
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 单事件便捷解析（等价于新建解码器 decode 一次；完整流请使用有状态解码器）。
pub fn parse_sse_event(protocol: &str, data: &str) -> Vec<StreamEvent> {
    match build_decoder(protocol) {
        Ok(mut decoder) => {
            let mut events = decoder.decode(data);
            events.extend(decoder.finish());
            events
        }
        Err(_) => Vec::new(),
    }
}

/// 上游错误响应 → 协议错误（按协议提取 code/type/message）。
pub fn map_error(protocol: &str, http_status: u16, body_text: &str) -> ProtocolError {
    match protocol {
        OPENAI_CHAT => openai_chat::map_error(http_status, body_text),
        OPENAI_RESPONSES => openai_responses::map_error(http_status, body_text),
        ANTHROPIC_MESSAGES => anthropic_messages::map_error(http_status, body_text),
        GEMINI_GENERATE_CONTENT => gemini_generate_content::map_error(http_status, body_text),
        other => ProtocolError::new(
            http_status,
            "upstream_error",
            "upstream_error",
            format!("Upstream protocol `{other}` failed with status {http_status}."),
        ),
    }
}

pub(crate) fn default_error_code(http_status: u16) -> &'static str {
    match http_status {
        429 => "rate_limit_exceeded",
        400..=499 => "invalid_request_error",
        500..=599 => "upstream_error",
        _ => "upstream_error",
    }
}

pub(crate) fn default_error_type(http_status: u16) -> &'static str {
    match http_status {
        429 => "rate_limit_error",
        500..=599 => "server_error",
        _ => "invalid_request_error",
    }
}

pub(crate) fn fallback_error_message(http_status: u16, body_text: &str) -> String {
    let trimmed = body_text.trim();
    if trimmed.is_empty() {
        let reason = match http_status {
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            429 => "Too Many Requests",
            500..=599 => "Upstream Server Error",
            _ => "Upstream Request Failed",
        };
        format!("Upstream returned HTTP {http_status} ({reason}).")
    } else {
        let mut end = trimmed.len().min(512);
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        trimmed[..end].to_owned()
    }
}

/// 工具调用 index 归一化（不同上游 index 可能非连续或含非工具块索引）。
pub(crate) fn normalize_index(
    map: &mut HashMap<usize, usize>,
    next: &mut usize,
    raw: usize,
) -> usize {
    if let Some(existing) = map.get(&raw) {
        return *existing;
    }
    let normalized = *next;
    *next += 1;
    map.insert(raw, normalized);
    normalized
}
