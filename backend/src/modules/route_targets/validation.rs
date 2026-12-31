pub const MAX_UPSTREAM_MODEL_CHARS: usize = 128;
pub const MAX_PRIORITY: i64 = 1000;
pub const MAX_WEIGHT: i64 = 1000;

use crate::modules::protocols::protocol_is_valid;
use std::collections::BTreeMap;

pub const NORMALIZE_ENTRY_PROTOCOLS: [&str; 4] = [
    "openai_chat",
    "openai_responses",
    "anthropic_messages",
    "gemini_generate_content",
];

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

/// 校验归一化映射：key 必须为入口协议白名单成员；value 非空且属于该路由的 `protocols`。
pub fn normalize_targets_are_valid(
    normalize_targets: &BTreeMap<String, String>,
    protocols: &[String],
) -> bool {
    normalize_targets
        .iter()
        .all(|(entry_protocol, target_protocol)| {
            NORMALIZE_ENTRY_PROTOCOLS.contains(&entry_protocol.as_str())
                && !target_protocol.is_empty()
                && protocols.iter().any(|protocol| protocol == target_protocol)
        })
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

    #[test]
    fn route_target_normalize_targets_enforce_entry_whitelist_and_protocols() {
        let protocols = vec!["openai_chat".to_owned(), "openai_responses".to_owned()];
        let mut valid = BTreeMap::new();
        valid.insert(
            "anthropic_messages".to_owned(),
            "openai_responses".to_owned(),
        );
        assert!(normalize_targets_are_valid(&valid, &protocols));
        assert!(normalize_targets_are_valid(&BTreeMap::new(), &protocols));

        let mut gemini_entry = BTreeMap::new();
        gemini_entry.insert(
            "gemini_generate_content".to_owned(),
            "openai_chat".to_owned(),
        );
        assert!(normalize_targets_are_valid(&gemini_entry, &protocols));

        let mut bad_entry = BTreeMap::new();
        bad_entry.insert("openai_realtime".to_owned(), "openai_chat".to_owned());
        assert!(!normalize_targets_are_valid(&bad_entry, &protocols));

        let mut target_not_declared = BTreeMap::new();
        target_not_declared.insert(
            "anthropic_messages".to_owned(),
            "anthropic_messages".to_owned(),
        );
        assert!(!normalize_targets_are_valid(
            &target_not_declared,
            &protocols
        ));

        let mut empty_target = BTreeMap::new();
        empty_target.insert("anthropic_messages".to_owned(), String::new());
        assert!(!normalize_targets_are_valid(&empty_target, &protocols));
    }
}
