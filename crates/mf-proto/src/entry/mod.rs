//! 入口适配器：客户端协议 → IR；IR → 响应 / SSE / 错误。
//!
//! 流式由有状态 [`SseEncoder`] 逐事件编码；终止帧（含 usage 的收尾/结束标记）
//! 在 [`SseEncoder::finish`] 输出，以便上游 usage 事件晚于 finish_reason 到达时仍能完整带入。

pub mod anthropic_messages;
pub mod openai_chat;
pub mod openai_responses;

use crate::error::{ProtoError, ProtocolError};
use crate::ir::{ChatRequest, ChatResponse, StreamEvent};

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
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 按入口协议渲染非流式响应。
pub fn render_response(
    protocol: &str,
    response: &ChatResponse,
) -> Result<serde_json::Value, ProtoError> {
    match protocol {
        crate::ir::OPENAI_CHAT => Ok(openai_chat::render_response(response)),
        crate::ir::OPENAI_RESPONSES => Ok(openai_responses::render_response(response)),
        crate::ir::ANTHROPIC_MESSAGES => Ok(anthropic_messages::render_response(response)),
        other => Err(ProtoError::UnknownProtocol(other.to_owned())),
    }
}

/// 按入口协议格式渲染错误体，返回 `(http_status, json_body)`。
pub fn render_error(protocol: &str, error: &ProtocolError) -> (u16, serde_json::Value) {
    match protocol {
        crate::ir::ANTHROPIC_MESSAGES => anthropic_messages::render_error(error),
        crate::ir::OPENAI_RESPONSES => openai_responses::render_error(error),
        _ => openai_chat::render_error(error),
    }
}

/// 构造入口流式编码器。
pub fn build_encoder(protocol: &str, model: &str) -> Result<Box<dyn SseEncoder>, ProtoError> {
    match protocol {
        crate::ir::OPENAI_CHAT => Ok(Box::new(openai_chat::StreamEncoder::new(model))),
        crate::ir::OPENAI_RESPONSES => Ok(Box::new(openai_responses::StreamEncoder::new(model))),
        crate::ir::ANTHROPIC_MESSAGES => {
            Ok(Box::new(anthropic_messages::StreamEncoder::new(model)))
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
        403 => "permission_error",
        404 => "not_found_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        529 => "overloaded_error",
        500..=599 => "api_error",
        _ => "invalid_request_error",
    }
}
