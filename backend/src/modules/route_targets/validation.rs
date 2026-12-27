pub const MAX_UPSTREAM_MODEL_CHARS: usize = 128;
pub const MAX_PRIORITY: i64 = 1000;
pub const MAX_WEIGHT: i64 = 1000;

use crate::modules::protocols::protocol_is_valid;

pub fn normalize_protocols(protocols: &[String]) -> Option<Vec<String>> {
    if protocols.is_empty() {
        return None;
    }
    let mut normalized: Vec<String> = Vec::new();
    for protocol in protocols {
        if !protocol_is_valid(protocol) {
            return None;
        }
        if !normalized.iter().any(|existing| existing == protocol) {
            normalized.push(protocol.clone());
        }
    }
    Some(normalized)
}

pub fn upstream_model_is_valid(upstream_model: &str) -> bool {
    let trimmed = upstream_model.trim();
    let length = trimmed.chars().count();
    (1..=MAX_UPSTREAM_MODEL_CHARS).contains(&length)
        && trimmed.chars().all(|value| {
            value.is_ascii_alphanumeric() || matches!(value, '.' | '_' | ':' | '/' | '-')
        })
}

pub fn priority_is_valid(priority: i64) -> bool {
    (0..=MAX_PRIORITY).contains(&priority)
}

pub fn weight_is_valid(weight: i64) -> bool {
    (0..=MAX_WEIGHT).contains(&weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_target_upstream_priority_weight_boundaries() {
        assert!(upstream_model_is_valid("gpt-4o-mini"));
        assert!(upstream_model_is_valid("Qwen/Qwen2.5-72B-Instruct"));
        assert!(upstream_model_is_valid(&"m".repeat(128)));
        assert!(!upstream_model_is_valid(""));
        assert!(!upstream_model_is_valid("   "));
        assert!(!upstream_model_is_valid(&"m".repeat(129)));
        assert!(!upstream_model_is_valid("gpt 4o"));
        assert!(!upstream_model_is_valid("gpt\n4o"));

        assert!(priority_is_valid(0));
        assert!(priority_is_valid(100));
        assert!(priority_is_valid(1000));
        assert!(!priority_is_valid(-1));
        assert!(!priority_is_valid(1001));

        assert!(weight_is_valid(0));
        assert!(weight_is_valid(1));
        assert!(weight_is_valid(1000));
        assert!(!weight_is_valid(-1));
        assert!(!weight_is_valid(1001));
    }

    #[test]
    fn route_target_protocols_preserve_order_and_enforce_whitelist() {
        assert_eq!(normalize_protocols(&[]), None);
        assert_eq!(normalize_protocols(&["openai".to_owned()]), None);
        assert_eq!(normalize_protocols(&["".to_owned()]), None);
        assert_eq!(
            normalize_protocols(&[
                "anthropic_messages".to_owned(),
                "openai_chat".to_owned(),
                "anthropic_messages".to_owned(),
                "ark_images".to_owned(),
            ]),
            Some(vec![
                "anthropic_messages".to_owned(),
                "openai_chat".to_owned(),
                "ark_images".to_owned(),
            ])
        );
        assert_eq!(
            normalize_protocols(&["openai_chat".to_owned()]),
            Some(vec!["openai_chat".to_owned()])
        );
    }
}
