use crate::modules::virtual_keys::validation::{rpm_limit_is_valid, tpm_limit_is_valid};

/// 一条租户限流规则至少配置 RPM/TPM 之一；已配置的维度必须在合法范围内。
pub fn limits_are_valid(rpm: Option<i64>, tpm: Option<i64>) -> bool {
    if rpm.is_none() && tpm.is_none() {
        return false;
    }
    rpm.map(rpm_limit_is_valid).unwrap_or(true) && tpm.map(tpm_limit_is_valid).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_at_least_one_valid_limit() {
        assert!(!limits_are_valid(None, None));
        assert!(limits_are_valid(Some(1), None));
        assert!(limits_are_valid(None, Some(1)));
        assert!(limits_are_valid(Some(1_000_000), Some(1_000_000_000)));
        assert!(!limits_are_valid(Some(0), None));
        assert!(!limits_are_valid(None, Some(1_000_000_001)));
        assert!(!limits_are_valid(Some(1), Some(0)));
    }
}
