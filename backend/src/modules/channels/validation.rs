use crate::modules::protocols::protocol_is_valid;
use serde_json::Value;

pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_BASE_URL_CHARS: usize = 255;
pub const MAX_WEIGHT: i64 = 1000;
pub const MAX_REMARK_CHARS: usize = 500;
pub const MAX_LABEL_CHARS: usize = 64;
pub const MIN_SECRET_CHARS: usize = 8;
pub const MAX_SECRET_CHARS: usize = 16384;
pub const DEFAULT_DISCOUNT_BP: i64 = 10_000;
pub const MIN_DISCOUNT_BP: i64 = 1;
pub const MAX_DISCOUNT_BP: i64 = 100_000;

pub fn name_is_valid(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_NAME_CHARS
}

pub fn base_url_is_valid(base_url: &str) -> bool {
    if base_url.chars().count() > MAX_BASE_URL_CHARS {
        return false;
    }
    let remainder = base_url
        .strip_prefix("http://")
        .or_else(|| base_url.strip_prefix("https://"));
    remainder.is_some_and(|rest| {
        !rest.is_empty()
            && !rest
                .chars()
                .any(|value| value.is_whitespace() || value.is_control())
    })
}

/// 校验 `channels.protocol_base_urls`：JSON 对象；键必须是协议白名单，值为 http(s) URL 且 ≤255。
pub fn protocol_base_urls_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    object.iter().all(|(protocol_code, url)| {
        protocol_is_valid(protocol_code) && url.as_str().is_some_and(base_url_is_valid)
    })
}

pub fn weight_is_valid(weight: i64) -> bool {
    (0..=MAX_WEIGHT).contains(&weight)
}

pub fn discount_bp_is_valid(value: i64) -> bool {
    (MIN_DISCOUNT_BP..=MAX_DISCOUNT_BP).contains(&value)
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

pub fn remark_is_valid(remark: &str) -> bool {
    remark.chars().count() <= MAX_REMARK_CHARS
}

pub fn label_is_valid(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= MAX_LABEL_CHARS
}

pub fn secret_is_valid(secret: &str) -> bool {
    let trimmed = secret.trim();
    (MIN_SECRET_CHARS..=MAX_SECRET_CHARS).contains(&trimmed.chars().count())
}

pub fn deletion_allowed(key_count: i64) -> bool {
    key_count == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_url_weight_and_status_boundaries() {
        assert!(base_url_is_valid("https://api.example.com"));
        assert!(base_url_is_valid("http://127.0.0.1:8080/v1"));
        assert!(!base_url_is_valid("ftp://api.example.com"));
        assert!(!base_url_is_valid("https://"));
        assert!(!base_url_is_valid("https://api example.com"));
        assert!(!base_url_is_valid(&format!(
            "https://example.com/{}",
            "a".repeat(MAX_BASE_URL_CHARS)
        )));

        assert!(weight_is_valid(0));
        assert!(weight_is_valid(1000));
        assert!(!weight_is_valid(-1));
        assert!(!weight_is_valid(1001));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("paused"));
        assert!(remark_is_valid(&"字".repeat(500)));
        assert!(!remark_is_valid(&"字".repeat(501)));
    }

    #[test]
    fn channel_protocol_base_urls_validation() {
        use serde_json::json;

        assert!(protocol_base_urls_is_valid(&json!({})));
        assert!(protocol_base_urls_is_valid(&json!({
            "anthropic_messages": "https://api.deepseek.com/anthropic",
            "openai_chat": "https://api.deepseek.com"
        })));
        assert!(!protocol_base_urls_is_valid(&json!([])));
        assert!(!protocol_base_urls_is_valid(&json!(
            "https://api.deepseek.com"
        )));
        assert!(!protocol_base_urls_is_valid(&json!({
            "unknown_protocol": "https://api.deepseek.com"
        })));
        assert!(!protocol_base_urls_is_valid(&json!({
            "openai_chat": "ftp://api.deepseek.com"
        })));
        assert!(!protocol_base_urls_is_valid(&json!({
            "openai_chat": 123
        })));
        assert!(!protocol_base_urls_is_valid(&json!({
            "openai_chat": format!("https://example.com/{}", "a".repeat(MAX_BASE_URL_CHARS))
        })));
    }

    #[test]
    fn channel_key_label_secret_and_delete_boundaries() {
        assert!(label_is_valid("primary-key"));
        assert!(label_is_valid(&"名".repeat(64)));
        assert!(!label_is_valid(""));
        assert!(!label_is_valid("   "));
        assert!(!label_is_valid(&"名".repeat(65)));

        assert!(secret_is_valid("12345678"));
        assert!(secret_is_valid("  sk-secret-1234  "));
        assert!(secret_is_valid(&"x".repeat(512)));
        assert!(secret_is_valid(&"x".repeat(MAX_SECRET_CHARS)));
        assert!(!secret_is_valid("1234567"));
        assert!(!secret_is_valid(&"x".repeat(MAX_SECRET_CHARS + 1)));
        assert!(!secret_is_valid("         "));

        assert!(deletion_allowed(0));
        assert!(!deletion_allowed(1));
        assert!(!deletion_allowed(3));
    }
}
