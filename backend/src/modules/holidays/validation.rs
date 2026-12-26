use chrono::NaiveDate;

pub const MAX_NAME_CHARS: usize = 128;
pub const MAX_TIMEZONE_CHARS: usize = 64;
pub const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";

pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    if raw.len() != 10 {
        return None;
    }
    let bytes = raw.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()
}

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_NAME_CHARS
}

pub fn timezone_is_valid(timezone: &str) -> bool {
    let trimmed = timezone.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_TIMEZONE_CHARS
        && !trimmed.chars().any(char::is_whitespace)
}

pub fn year_is_valid(year: i32) -> bool {
    (1900..=3000).contains(&year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_name_and_timezone_boundaries() {
        assert!(parse_date("2026-01-01").is_some());
        assert!(parse_date("2024-02-29").is_some());
        assert!(parse_date("2026-02-29").is_none());
        assert!(parse_date("2026-1-1").is_none());
        assert!(parse_date("2026/01/01").is_none());
        assert!(parse_date("bad").is_none());

        assert!(name_is_valid("元旦"));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"名".repeat(MAX_NAME_CHARS + 1)));
        assert!(timezone_is_valid("Asia/Shanghai"));
        assert!(!timezone_is_valid(" "));
        assert!(!timezone_is_valid("Asia Shanghai"));
        assert!(!timezone_is_valid(&"a".repeat(MAX_TIMEZONE_CHARS + 1)));
        assert!(year_is_valid(2026));
        assert!(!year_is_valid(0));
        assert!(!year_is_valid(3001));
    }
}
