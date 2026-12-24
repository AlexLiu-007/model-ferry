pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_DESCRIPTION_CHARS: usize = 500;
pub const MIN_MULTIPLIER_BP: i64 = 1;
pub const MAX_MULTIPLIER_BP: i64 = 100_000;

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_NAME_CHARS
}

pub fn multiplier_bp_is_valid(multiplier_bp: i64) -> bool {
    (MIN_MULTIPLIER_BP..=MAX_MULTIPLIER_BP).contains(&multiplier_bp)
}

pub fn description_is_valid(description: &str) -> bool {
    description.chars().count() <= MAX_DESCRIPTION_CHARS
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_name_and_multiplier_boundaries() {
        assert!(name_is_valid("default"));
        assert!(name_is_valid("vip"));
        assert!(name_is_valid(&"组".repeat(64)));
        assert!(name_is_valid("  vip  "));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"组".repeat(65)));

        assert!(multiplier_bp_is_valid(1));
        assert!(multiplier_bp_is_valid(10_000));
        assert!(multiplier_bp_is_valid(100_000));
        assert!(!multiplier_bp_is_valid(0));
        assert!(!multiplier_bp_is_valid(-1));
        assert!(!multiplier_bp_is_valid(100_001));
        assert!(description_is_valid(&"字".repeat(500)));
        assert!(!description_is_valid(&"字".repeat(501)));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("archived"));
    }
}
