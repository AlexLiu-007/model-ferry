pub const MAX_UPSTREAM_MODEL_CHARS: usize = 128;
pub const MAX_PRIORITY: i64 = 1000;
pub const MAX_WEIGHT: i64 = 1000;
pub const MAX_CAPABILITIES: usize = 20;
pub const MAX_CAPABILITY_CHARS: usize = 64;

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

pub fn transform_is_valid(transform: &str) -> bool {
    matches!(transform, "passthrough" | "canonical")
}

pub fn normalize_capabilities(capabilities: &[String]) -> Option<Vec<String>> {
    let mut normalized: Vec<String> = Vec::new();
    for capability in capabilities {
        let trimmed = capability.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_CAPABILITY_CHARS {
            return None;
        }
        if !normalized.iter().any(|existing| existing == trimmed) {
            normalized.push(trimmed.to_owned());
        }
    }
    if normalized.len() > MAX_CAPABILITIES {
        return None;
    }
    Some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_target_upstream_priority_weight_and_transform_boundaries() {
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

        assert!(transform_is_valid("passthrough"));
        assert!(transform_is_valid("canonical"));
        assert!(!transform_is_valid("rewrite"));
    }

    #[test]
    fn route_target_capabilities_dedupe_and_limits() {
        let deduped = normalize_capabilities(&[
            " vision ".to_owned(),
            "tools".to_owned(),
            "vision".to_owned(),
        ]);
        assert_eq!(deduped, Some(vec!["vision".to_owned(), "tools".to_owned()]));
        assert_eq!(normalize_capabilities(&[]), Some(Vec::new()));
        assert_eq!(normalize_capabilities(&["  ".to_owned()]), None);
        assert_eq!(normalize_capabilities(&["x".repeat(65)]), None);
        assert!(normalize_capabilities(&["x".repeat(64)]).is_some());

        let twenty: Vec<String> = (0..20).map(|index| format!("cap-{index}")).collect();
        assert_eq!(normalize_capabilities(&twenty), Some(twenty));
        let twenty_one: Vec<String> = (0..21).map(|index| format!("cap-{index}")).collect();
        assert_eq!(normalize_capabilities(&twenty_one), None);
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
