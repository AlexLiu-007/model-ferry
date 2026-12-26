use serde_json::Value;

pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_TIMEZONE_CHARS: usize = 64;
pub const MAX_HOLIDAY_CALENDAR_CHARS: usize = 32;
pub const MAX_DESCRIPTION_CHARS: usize = 500;
pub const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_NAME_CHARS
}

/// IANA 时区简单格式校验：非空、≤64 字符、无空白/控制字符，
/// 允许 `UTC`/`GMT` 或 `Area[/SubArea]/Location` 形式的分段标识。
pub fn timezone_is_valid(raw: &str) -> bool {
    let timezone = raw.trim();
    if timezone.is_empty() || timezone.chars().count() > MAX_TIMEZONE_CHARS {
        return false;
    }
    if timezone.chars().any(|value| value.is_whitespace()) {
        return false;
    }
    if !timezone
        .chars()
        .all(|value| value.is_ascii_alphanumeric() || matches!(value, '_' | '-' | '+' | '/' | '.'))
    {
        return false;
    }
    if matches!(timezone, "UTC" | "GMT") {
        return true;
    }
    let segments: Vec<&str> = timezone.split('/').collect();
    segments.len() >= 2
        && segments
            .iter()
            .all(|segment| !segment.is_empty() && *segment != "." && *segment != "..")
}

pub fn holiday_calendar_is_valid(value: &str) -> bool {
    value.trim().chars().count() <= MAX_HOLIDAY_CALENDAR_CHARS
}

pub fn description_is_valid(value: &str) -> bool {
    value.chars().count() <= MAX_DESCRIPTION_CHARS
}

/// 复用价格模块的时段规则校验：rules 为 1~20 条规则数组，每条规则合法即可，不要求兜底规则。
pub fn rules_are_valid(rules: &Value) -> bool {
    crate::modules::prices::validation::schedule_rules_are_valid(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn schedule_field_boundaries() {
        assert!(name_is_valid("DeepSeek 分时（工作日高峰）"));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"名".repeat(MAX_NAME_CHARS + 1)));
        assert!(name_is_valid(&"名".repeat(MAX_NAME_CHARS)));

        assert!(timezone_is_valid("Asia/Shanghai"));
        assert!(timezone_is_valid("UTC"));
        assert!(timezone_is_valid("America/Argentina/Buenos_Aires"));
        assert!(!timezone_is_valid(""));
        assert!(!timezone_is_valid("Asia Shanghai"));
        assert!(!timezone_is_valid("invalid-timezone"));
        assert!(!timezone_is_valid("Asia//Shanghai"));
        assert!(!timezone_is_valid(&"a/".repeat(MAX_TIMEZONE_CHARS / 2 + 1)));

        assert!(holiday_calendar_is_valid(""));
        assert!(holiday_calendar_is_valid("CN"));
        assert!(!holiday_calendar_is_valid(
            &"c".repeat(MAX_HOLIDAY_CALENDAR_CHARS + 1)
        ));
        assert!(description_is_valid(&"字".repeat(MAX_DESCRIPTION_CHARS)));
        assert!(!description_is_valid(
            &"字".repeat(MAX_DESCRIPTION_CHARS + 1)
        ));

        assert!(rules_are_valid(&json!([
            {"key": "peak", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 10000},
            {"key": "off-peak", "when": {}, "multiplier_bp": 5000}
        ])));
        // 不要求兜底规则：仅高峰 2 条（最后一条带条件）、仅 1 条高峰、空 when 均合法
        assert!(rules_are_valid(&json!([
            {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000},
            {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
        ])));
        assert!(rules_are_valid(&json!([
            {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000}
        ])));
        assert!(rules_are_valid(&json!([
            {"when": {}, "multiplier_bp": 10000}
        ])));
        assert!(!rules_are_valid(&json!([])));
        assert!(!rules_are_valid(&json!({})));
        assert!(!rules_are_valid(&json!([
            {"key": "peak", "when": {"days": "mon-funday"}, "multiplier_bp": 10000}
        ])));
        assert!(!rules_are_valid(&json!([
            {"key": "peak", "when": {}, "multiplier_bp": 1000001}
        ])));
        assert!(!rules_are_valid(&json!([
            {"key": "off", "when": {}, "multiplier_bp": 10000},
            {"key": "bad", "when": {}, "multiplier_bp": 1, "applies_to": "other"}
        ])));
    }
}
