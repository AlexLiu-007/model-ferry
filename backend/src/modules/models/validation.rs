pub const MAX_NAME_CHARS: usize = 128;
pub const MAX_OWNED_BY_CHARS: usize = 64;
pub const MAX_DESCRIPTION_CHARS: usize = 500;

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    let length = trimmed.chars().count();
    (1..=MAX_NAME_CHARS).contains(&length)
        && trimmed.chars().all(|value| {
            value.is_ascii_alphanumeric() || matches!(value, '.' | '_' | ':' | '/' | '-')
        })
}

pub fn owned_by_is_valid(owned_by: &str) -> bool {
    owned_by.chars().count() <= MAX_OWNED_BY_CHARS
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
        assert!(!owned_by_is_valid(&"名".repeat(65)));
        assert!(owned_by_is_valid(&"名".repeat(64)));
        assert!(description_is_valid(&"字".repeat(500)));
        assert!(!description_is_valid(&"字".repeat(501)));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("enabled"));
        assert!(deletion_allowed(0, 0));
        assert!(!deletion_allowed(1, 0));
        assert!(!deletion_allowed(0, 1));
    }
}
