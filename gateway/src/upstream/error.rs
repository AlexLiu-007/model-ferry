//! 上游错误摘要：截断（≤2KB）与脱敏（sk-*/Bearer/URL 凭据），不泄漏密钥。

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

pub const MAX_RAW_EXCERPT_BYTES: usize = 2048;

/// 对外暴露文本脱敏（用于翻译路径的上游错误消息）。
pub fn redact_text(input: &str) -> String {
    redact_excerpt(input)
}

/// 带显式 query 参数名的脱敏：渠道 `auth_query_name`/`extra_query` 的自定义名称也能覆盖。
pub fn redact_text_with_params(input: &str, extra_params: &[String]) -> String {
    redact_excerpt_with_params(input, extra_params)
}

fn is_sensitive_query_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "key"
        || lower == "sig"
        || lower == "signature"
        || lower == "auth"
        || lower.contains("auth")
        || lower.contains("sig")
        || lower.contains("key")
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
        || lower.contains("credential")
        || lower.contains("signature")
        || lower.contains("apikey")
}

/// 脱敏 URL query 中的认证参数值（`?key=...`、`&access_token=...`、渠道自定义 auth 参数等）。
fn redact_query_parameters(input: &str, extra_params: &[String]) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if (byte == b'?' || byte == b'&') && index + 1 < bytes.len() {
            let name_start = index + 1;
            let mut cursor = name_start;
            while cursor < bytes.len()
                && bytes[cursor] != b'='
                && !bytes[cursor].is_ascii_whitespace()
                && bytes[cursor] != b'&'
            {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                let name = &input[name_start..cursor];
                let sensitive = is_sensitive_query_name(name)
                    || extra_params
                        .iter()
                        .any(|param| param.eq_ignore_ascii_case(name));
                out.push(byte as char);
                out.push_str(name);
                out.push('=');
                cursor += 1;
                if sensitive {
                    out.push_str("***");
                    while cursor < bytes.len()
                        && !bytes[cursor].is_ascii_whitespace()
                        && !matches!(bytes[cursor], b'&' | b'#' | b'"' | b'\'' | b'}' | b']')
                    {
                        cursor += 1;
                    }
                } else {
                    // 非敏感参数原样复制到下一个分隔符。
                    let value_start = cursor;
                    while cursor < bytes.len()
                        && !bytes[cursor].is_ascii_whitespace()
                        && !matches!(bytes[cursor], b'&' | b'#' | b'"' | b'\'' | b'}' | b']')
                    {
                        cursor += 1;
                    }
                    out.push_str(&input[value_start..cursor]);
                }
                index = cursor;
                continue;
            }
        }
        let ch = input[index..].chars().next().unwrap();
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn redact_excerpt(input: &str) -> String {
    redact_excerpt_with_params(input, &[])
}

fn redact_excerpt_with_params(input: &str, extra_params: &[String]) -> String {
    let redacted = mf_obs::redact_credentials(input);
    let redacted = redact_query_parameters(&redacted, extra_params);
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
    build_upstream_error_with_params(http_status, body_text, transport_error, &[])
}

/// 同上，额外传入渠道自定义 query 参数名参与脱敏。
pub fn build_upstream_error_with_params(
    http_status: Option<u16>,
    body_text: &str,
    transport_error: Option<&str>,
    extra_params: &[String],
) -> Value {
    let mut code = Value::Null;
    let mut error_type = Value::Null;
    let mut message = String::new();
    if let Some(transport) = transport_error {
        code = Value::String("connection_error".to_owned());
        error_type = Value::String("transport_error".to_owned());
        message = redact_excerpt_with_params(transport, extra_params);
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
                    message = redact_excerpt_with_params(value, extra_params);
                }
            } else if let Some(text) = error.as_str() {
                message = redact_excerpt_with_params(text, extra_params);
            }
        } else if let Some(value) = parsed.get("message").and_then(Value::as_str) {
            message = redact_excerpt_with_params(value, extra_params);
        }
    }
    if message.is_empty() {
        message = redact_excerpt_with_params(
            &truncate_utf8(body_text, MAX_RAW_EXCERPT_BYTES),
            extra_params,
        );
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
    let excerpt = truncate_utf8(
        &redact_excerpt_with_params(body_text, extra_params),
        MAX_RAW_EXCERPT_BYTES,
    );
    json!({
        "code": code,
        "type": error_type,
        "message": truncate_utf8(&message, 1024),
        "raw_excerpt": excerpt,
        "http_status": http_status
    })
}

/// 解析上游 `Retry-After`（秒或 HTTP-date），裁剪到 1..=3600 秒；缺失/非法返回 `None`。
pub fn parse_retry_after(raw: &str, now: DateTime<Utc>) -> Option<u64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(seconds) = raw.parse::<i64>() {
        return Some(seconds.clamp(1, 3600) as u64);
    }
    let at = DateTime::parse_from_rfc2822(raw).ok()?.with_timezone(&Utc);
    let seconds = (at - now).num_seconds();
    Some(seconds.clamp(1, 3600) as u64)
}

pub fn parse_retry_after_header(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get("retry-after")?.to_str().ok()?;
    parse_retry_after(raw, Utc::now())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_text_masks_query_credentials_and_custom_auth_params() {
        let text = "error sending request for url (https://api.example.com/v1/chat?key=sk-secret&api_key=abc&token=tok&access_token=at&auth_sig=sig&alt=sse)";
        let redacted = redact_text(text);
        for secret in [
            "sk-secret",
            "api_key=abc",
            "token=tok",
            "access_token=at",
            "auth_sig=sig",
        ] {
            assert!(!redacted.contains(secret), "redacted={redacted}");
        }
        assert!(redacted.contains("key=***"));
        assert!(
            redacted.contains("alt=sse"),
            "non-sensitive params preserved"
        );

        let extra = vec!["x_custom_auth".to_owned()];
        let custom = redact_text_with_params(
            "upstream https://api.example.com/v1?x_custom_auth=verysecret&model=m",
            &extra,
        );
        assert!(!custom.contains("verysecret"), "redacted={custom}");
        assert!(custom.contains("x_custom_auth=***"));
        assert!(custom.contains("model=m"));
    }

    #[test]
    fn parse_retry_after_accepts_seconds_and_http_date_with_clamp() {
        let now = DateTime::parse_from_rfc3339("2026-12-31T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(parse_retry_after("5", now), Some(5));
        assert_eq!(parse_retry_after("0", now), Some(1));
        assert_eq!(parse_retry_after("999999", now), Some(3600));
        let date = (now + chrono::Duration::seconds(42)).to_rfc2822();
        assert_eq!(parse_retry_after(&date, now), Some(42));
        let past = (now - chrono::Duration::seconds(10)).to_rfc2822();
        assert_eq!(parse_retry_after(&past, now), Some(1));
        assert_eq!(parse_retry_after("not-a-date", now), None);
    }
}
