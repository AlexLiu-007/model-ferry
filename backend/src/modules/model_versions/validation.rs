pub const MAX_VERSION_CHARS: usize = 32;

/// 版本号规范化与校验：trim 后必须匹配 `^[A-Za-z0-9._-]{1,32}$`。
pub fn normalize_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let length = trimmed.chars().count();
    if !(1..=MAX_VERSION_CHARS).contains(&length) {
        return None;
    }
    if !trimmed
        .chars()
        .all(|value| value.is_ascii_alphanumeric() || matches!(value, '.' | '_' | '-'))
    {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn description_is_valid(description: &str) -> bool {
    crate::modules::models::validation::description_is_valid(description)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_and_description_boundaries() {
        assert_eq!(normalize_version("v1"), Some("v1".to_owned()));
        assert_eq!(normalize_version(" 2026-12 "), Some("2026-12".to_owned()));
        assert_eq!(normalize_version("V2.0_beta"), Some("V2.0_beta".to_owned()));
        assert_eq!(normalize_version(&"a".repeat(32)), Some("a".repeat(32)));
        assert_eq!(normalize_version(""), None);
        assert_eq!(normalize_version("   "), None);
        assert_eq!(normalize_version(&"a".repeat(33)), None);
        assert_eq!(normalize_version("v 1"), None);
        assert_eq!(normalize_version("v/1"), None);
        assert_eq!(normalize_version("版本1"), None);
        assert_eq!(normalize_version("v1\n"), Some("v1".to_owned()));
        assert!(description_is_valid(""));
        assert!(description_is_valid(&"字".repeat(500)));
        assert!(!description_is_valid(&"字".repeat(501)));
    }
}
