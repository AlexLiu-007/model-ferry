pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_DESCRIPTION_CHARS: usize = 500;
pub const MAX_TOKEN_LIMIT: i32 = 10_000_000;
pub const DEFAULT_MAX_CONTEXT_TOKENS: i32 = 1_000_000;
pub const DEFAULT_MAX_OUTPUT_TOKENS: i32 = 128_000;
pub const DEFAULT_THINKING_ENABLED: bool = true;
pub const ALLOWED_REASONING_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const ALLOWED_MODALITIES: [&str; 4] = ["text", "image", "audio", "video"];
pub const ALLOWED_ENTRY_PROTOCOLS: [&str; 4] = [
    "openai_chat",
    "openai_responses",
    "anthropic_messages",
    "gemini_generate_content",
];
/// 新模型默认对外入口协议（四协议全开）。
pub const DEFAULT_ENTRY_PROTOCOLS: [&str; 4] = [
    "openai_chat",
    "openai_responses",
    "anthropic_messages",
    "gemini_generate_content",
];
pub const DEFAULT_DISCOUNT_BP: i32 = 10_000;
pub const MIN_DISCOUNT_BP: i32 = 1;
pub const MAX_DISCOUNT_BP: i32 = 100_000;

/// 模型别名规范化与校验：trim → lowercase，必须匹配 `^[a-z0-9][a-z0-9._/-]{0,63}$`。
pub fn normalize_name(name: &str) -> Option<String> {
    let normalized = name.trim().to_ascii_lowercase();
    let length = normalized.chars().count();
    if !(1..=MAX_NAME_CHARS).contains(&length) {
        return None;
    }
    let mut chars = normalized.chars();
    let first = chars.next()?;
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return None;
    }
    if !chars.all(|value| {
        value.is_ascii_lowercase()
            || value.is_ascii_digit()
            || matches!(value, '.' | '_' | '/' | '-')
    }) {
        return None;
    }
    Some(normalized)
}

pub fn description_is_valid(description: &str) -> bool {
    description.chars().count() <= MAX_DESCRIPTION_CHARS
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

pub fn deletion_allowed(target_count: i64, price_count: i64) -> bool {
    target_count == 0 && price_count == 0
}

/// 模态数组校验：非空、白名单 text/image/audio/video、不允许重复且保持原有顺序。
pub fn normalize_modalities(values: &[String]) -> Option<Vec<String>> {
    if values.is_empty() {
        return None;
    }
    let mut normalized: Vec<String> = Vec::with_capacity(values.len());
    for value in values {
        if !ALLOWED_MODALITIES.contains(&value.as_str()) || normalized.contains(value) {
            return None;
        }
        normalized.push(value.clone());
    }
    Some(normalized)
}

pub fn discount_bp_is_valid(value: i64) -> bool {
    (MIN_DISCOUNT_BP as i64..=MAX_DISCOUNT_BP as i64).contains(&value)
}

pub fn token_limit_is_valid(value: i32) -> bool {
    (1..=MAX_TOKEN_LIMIT).contains(&value)
}

/// 对外入口协议集合默认值：四协议全开，保持固定顺序 openai_chat/openai_responses/anthropic_messages/gemini_generate_content。
pub fn default_entry_protocols() -> Vec<String> {
    DEFAULT_ENTRY_PROTOCOLS
        .iter()
        .map(|value| (*value).to_owned())
        .collect()
}

/// 对外入口协议多选校验：非空、白名单 openai_chat/openai_responses/anthropic_messages/gemini_generate_content、
/// 不允许重复且保持原有顺序；重复值由应用层拒绝（PostgreSQL CHECK 不校验数组元素唯一性）。
pub fn normalize_entry_protocols(values: &[String]) -> Option<Vec<String>> {
    if values.is_empty() {
        return None;
    }
    let mut normalized: Vec<String> = Vec::with_capacity(values.len());
    for value in values {
        if !ALLOWED_ENTRY_PROTOCOLS.contains(&value.as_str()) || normalized.contains(value) {
            return None;
        }
        normalized.push(value.clone());
    }
    Some(normalized)
}

/// 推理强度集合默认值：全选 5 档，保持固定顺序 low/medium/high/xhigh/max。
pub fn default_reasoning_efforts() -> Vec<String> {
    ALLOWED_REASONING_EFFORTS
        .iter()
        .map(|value| (*value).to_owned())
        .collect()
}

/// 推理强度多选校验：非空、白名单 low/medium/high/xhigh/max、不允许重复且保持原有顺序。
/// PostgreSQL CHECK 约束无法简洁校验数组元素唯一性，重复值在此由应用层拒绝。
pub fn normalize_reasoning_efforts(values: &[String]) -> Option<Vec<String>> {
    if values.is_empty() {
        return None;
    }
    let mut normalized: Vec<String> = Vec::with_capacity(values.len());
    for value in values {
        if !ALLOWED_REASONING_EFFORTS.contains(&value.as_str()) || normalized.contains(value) {
            return None;
        }
        normalized.push(value.clone());
    }
    Some(normalized)
}

/// 两者均非空时要求 max_output_tokens <= max_context_tokens。
pub fn token_limits_are_valid(max_context: Option<i32>, max_output: Option<i32>) -> bool {
    match (max_context, max_output) {
        (Some(context), Some(output)) => output <= context,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_alias_name_and_delete_guard_boundaries() {
        assert_eq!(normalize_name("GPT-4o"), Some("gpt-4o".to_owned()));
        assert_eq!(normalize_name("  Qwen-Max  "), Some("qwen-max".to_owned()));
        assert_eq!(
            normalize_name("Claude-3.5-Sonnet"),
            Some("claude-3.5-sonnet".to_owned())
        );
        assert_eq!(
            normalize_name("vendor/V1_2"),
            Some("vendor/v1_2".to_owned())
        );
        assert_eq!(normalize_name(&"A".repeat(64)), Some("a".repeat(64)));
        assert_eq!(normalize_name(""), None);
        assert_eq!(normalize_name("   "), None);
        assert_eq!(normalize_name(&"a".repeat(65)), None);
        assert_eq!(normalize_name("gpt 4o"), None);
        assert_eq!(normalize_name("gpt\n4o"), None);
        assert_eq!(normalize_name("-gpt"), None);
        assert_eq!(normalize_name(".gpt"), None);
        assert_eq!(normalize_name("vendor/model:v1"), None);
        assert!(description_is_valid(&"字".repeat(500)));
        assert!(!description_is_valid(&"字".repeat(501)));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("enabled"));
        assert!(deletion_allowed(0, 0));
        assert!(!deletion_allowed(1, 0));
        assert!(!deletion_allowed(0, 1));
    }

    #[test]
    fn model_modalities_and_token_limits() {
        assert_eq!(
            normalize_modalities(&["text".to_owned()]),
            Some(vec!["text".to_owned()])
        );
        assert_eq!(
            normalize_modalities(&["image".to_owned(), "text".to_owned(), "video".to_owned(),]),
            Some(vec![
                "image".to_owned(),
                "text".to_owned(),
                "video".to_owned()
            ])
        );
        assert_eq!(
            normalize_modalities(&["image".to_owned(), "text".to_owned(), "image".to_owned(),]),
            None
        );
        assert_eq!(
            normalize_modalities(&["video".to_owned(), "video".to_owned()]),
            None
        );
        assert_eq!(normalize_modalities(&[]), None);
        assert_eq!(normalize_modalities(&["pdf".to_owned()]), None);
        assert_eq!(normalize_modalities(&[" text ".to_owned()]), None);
        assert_eq!(normalize_modalities(&["".to_owned()]), None);

        assert!(token_limit_is_valid(1));
        assert!(token_limit_is_valid(MAX_TOKEN_LIMIT));
        assert!(!token_limit_is_valid(0));
        assert!(!token_limit_is_valid(-1));
        assert!(!token_limit_is_valid(MAX_TOKEN_LIMIT + 1));

        assert!(token_limits_are_valid(None, None));
        assert!(token_limits_are_valid(Some(1000), None));
        assert!(token_limits_are_valid(None, Some(1000)));
        assert!(token_limits_are_valid(Some(1000), Some(1000)));
        assert!(!token_limits_are_valid(Some(1000), Some(1001)));

        assert_eq!(
            default_reasoning_efforts(),
            vec![
                "low".to_owned(),
                "medium".to_owned(),
                "high".to_owned(),
                "xhigh".to_owned(),
                "max".to_owned()
            ]
        );
        assert_eq!(
            normalize_reasoning_efforts(&["low".to_owned(), "high".to_owned()]),
            Some(vec!["low".to_owned(), "high".to_owned()])
        );
        assert_eq!(
            normalize_reasoning_efforts(&[
                "max".to_owned(),
                "low".to_owned(),
                "medium".to_owned(),
                "high".to_owned(),
                "xhigh".to_owned()
            ]),
            Some(vec![
                "max".to_owned(),
                "low".to_owned(),
                "medium".to_owned(),
                "high".to_owned(),
                "xhigh".to_owned()
            ])
        );
        assert_eq!(normalize_reasoning_efforts(&[]), None);
        assert_eq!(
            normalize_reasoning_efforts(&["low".to_owned(), "low".to_owned()]),
            None
        );
        for effort in ["minimal", "ultra", "HIGH", " high", ""] {
            assert_eq!(
                normalize_reasoning_efforts(&[effort.to_owned()]),
                None,
                "{effort}"
            );
        }
    }

    #[test]
    fn model_entry_protocols_default_and_normalization() {
        assert_eq!(
            default_entry_protocols(),
            vec![
                "openai_chat".to_owned(),
                "openai_responses".to_owned(),
                "anthropic_messages".to_owned(),
                "gemini_generate_content".to_owned()
            ]
        );
        assert_eq!(
            normalize_entry_protocols(&["anthropic_messages".to_owned()]),
            Some(vec!["anthropic_messages".to_owned()])
        );
        assert_eq!(
            normalize_entry_protocols(&["openai_responses".to_owned(), "openai_chat".to_owned()]),
            Some(vec![
                "openai_responses".to_owned(),
                "openai_chat".to_owned()
            ])
        );
        assert_eq!(normalize_entry_protocols(&[]), None);
        assert_eq!(
            normalize_entry_protocols(&["openai_chat".to_owned(), "openai_chat".to_owned()]),
            None
        );
        assert_eq!(
            normalize_entry_protocols(&["gemini_generate_content".to_owned()]),
            Some(vec!["gemini_generate_content".to_owned()])
        );
        for protocol in ["openai_realtime", "OPENAI_CHAT", " openai_chat", ""] {
            assert_eq!(
                normalize_entry_protocols(&[protocol.to_owned()]),
                None,
                "{protocol}"
            );
        }
    }
}
