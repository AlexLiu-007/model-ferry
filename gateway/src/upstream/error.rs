//! 上游错误摘要：截断（≤2KB）与脱敏（sk-*/Bearer/URL 凭据），不泄漏密钥。

use serde_json::{json, Value};

pub const MAX_RAW_EXCERPT_BYTES: usize = 2048;

/// 对外暴露文本脱敏（用于翻译路径的上游错误消息）。
pub fn redact_text(input: &str) -> String {
    redact_excerpt(input)
}

fn redact_excerpt(input: &str) -> String {
    let redacted = mf_obs::redact_credentials(input);
    let mut output = String::with_capacity(redacted.len());
    let bytes = redacted.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let rest = &redacted[index..];
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("sk-") {
            // 脱敏 sk- 形式密钥
            let end = rest
                .char_indices()
                .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.'))
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            if end > 3 {
                output.push_str("sk-***");
                index += end;
                continue;
            }
        }
        if lower.starts_with("bearer ") {
            let after = &rest[7..];
            let end = after
                .char_indices()
                .find(|(_, c)| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}'))
                .map(|(i, _)| i)
                .unwrap_or(after.len());
            output.push_str("Bearer ***");
            index += 7 + end;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

/// 截断到 <= max_bytes 的 UTF-8 字符串。
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_owned()
}

/// 构造 `upstream_error{code,type,message,raw_excerpt,http_status}`（raw_excerpt ≤2KB 脱敏）。
pub fn build_upstream_error(
    http_status: Option<u16>,
    body_text: &str,
    transport_error: Option<&str>,
) -> Value {
    let mut code = Value::Null;
    let mut error_type = Value::Null;
    let mut message = String::new();
    if let Some(transport) = transport_error {
        code = Value::String("connection_error".to_owned());
        error_type = Value::String("transport_error".to_owned());
        message = redact_excerpt(transport);
    } else if let Ok(parsed) = serde_json::from_str::<Value>(body_text) {
        if let Some(error) = parsed.get("error") {
            if let Some(obj) = error.as_object() {
                if let Some(value) = obj.get("code") {
                    code = value.clone();
                }
                if let Some(value) = obj.get("type") {
                    error_type = value.clone();
                }
                if let Some(value) = obj.get("message").and_then(Value::as_str) {
                    message = redact_excerpt(value);
                }
            } else if let Some(text) = error.as_str() {
                message = redact_excerpt(text);
            }
        } else if let Some(value) = parsed.get("message").and_then(Value::as_str) {
            message = redact_excerpt(value);
        }
    }
    if message.is_empty() {
        message = redact_excerpt(&truncate_utf8(body_text, MAX_RAW_EXCERPT_BYTES));
    }
    if code.is_null() {
        code = Value::String(
            match http_status.unwrap_or(0) {
                429 => "rate_limit_exceeded",
                500..=599 => "upstream_error",
                0 => "connection_error",
                _ => "upstream_error",
            }
            .to_owned(),
        );
    }
    if error_type.is_null() {
        error_type = Value::String("upstream_error".to_owned());
    }
    let excerpt = truncate_utf8(&redact_excerpt(body_text), MAX_RAW_EXCERPT_BYTES);
    json!({
        "code": code,
        "type": error_type,
        "message": truncate_utf8(&message, 1024),
        "raw_excerpt": excerpt,
        "http_status": http_status
    })
}

/// 上游错误体提取（用于 OpenAI 错误体透传/归一）。
pub fn upstream_error_summary(error: &Value) -> (String, String) {
    let code = error
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("upstream_error")
        .to_owned();
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Upstream request failed.")
        .to_owned();
    (code, message)
}
