pub const MIN_DISCOUNT_BP: i64 = 1;
pub const MAX_DISCOUNT_BP: i64 = 100_000;
pub const DEFAULT_STATUS: &str = "active";

pub fn discount_bp_is_valid(value: i64) -> bool {
    (MIN_DISCOUNT_BP..=MAX_DISCOUNT_BP).contains(&value)
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discount_and_status_boundaries() {
        assert!(discount_bp_is_valid(1));
        assert!(discount_bp_is_valid(10_000));
        assert!(discount_bp_is_valid(100_000));
        assert!(!discount_bp_is_valid(0));
        assert!(!discount_bp_is_valid(100_001));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("archived"));
    }
}
