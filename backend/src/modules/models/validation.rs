pub const MAX_NAME_CHARS: usize = 128;
pub const MAX_DESCRIPTION_CHARS: usize = 500;
pub const MAX_TOKEN_LIMIT: i32 = 10_000_000;
pub const ALLOWED_MODALITIES: [&str; 4] = ["text", "image", "audio", "video"];

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    let length = trimmed.chars().count();
    (1..=MAX_NAME_CHARS).contains(&length)
        && trimmed.chars().all(|value| {
            value.is_ascii_alphanumeric() || matches!(value, '.' | '_' | ':' | '/' | '-')
        })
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

pub fn token_limit_is_valid(value: i32) -> bool {
    (1..=MAX_TOKEN_LIMIT).contains(&value)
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
        assert!(name_is_valid("gpt-4o"));
        assert!(name_is_valid("qwen-max"));
        assert!(name_is_valid("claude-3.5-sonnet"));
        assert!(name_is_valid("vendor/model:v1_2"));
        assert!(name_is_valid(&"a".repeat(128)));
        assert!(name_is_valid("  gpt-4o  "));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"a".repeat(129)));
        assert!(!name_is_valid("gpt 4o"));
        assert!(!name_is_valid("gpt\n4o"));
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
    }
}
