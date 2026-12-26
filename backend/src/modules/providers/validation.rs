pub const MIN_CODE_CHARS: usize = 2;
pub const MAX_CODE_CHARS: usize = 32;
pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_REMARK_CHARS: usize = 500;

pub fn code_is_valid(code: &str) -> bool {
    let length = code.chars().count();
    if !(MIN_CODE_CHARS..=MAX_CODE_CHARS).contains(&length) {
        return false;
    }
    let mut characters = code.chars();
    let first_ok = characters
        .next()
        .is_some_and(|value| value.is_ascii_lowercase() || value.is_ascii_digit());
    first_ok
        && code
            .chars()
            .all(|value| value.is_ascii_lowercase() || value.is_ascii_digit() || value == '-')
}

pub fn name_is_valid(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_NAME_CHARS
}

pub fn remark_is_valid(remark: &str) -> bool {
    remark.chars().count() <= MAX_REMARK_CHARS
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

pub fn deletion_allowed(model_alias_count: i64) -> bool {
    model_alias_count == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_code_name_and_delete_guard_boundaries() {
        assert!(code_is_valid("openai"));
        assert!(code_is_valid("0-1"));
        assert!(code_is_valid(&format!("a{}", "b".repeat(31))));
        assert!(!code_is_valid("a"));
        assert!(!code_is_valid(&format!("a{}", "b".repeat(32))));
        assert!(!code_is_valid("OpenAI"));
        assert!(!code_is_valid("-openai"));
        assert!(!code_is_valid("open ai"));
        assert!(!code_is_valid("open_ai"));

        assert!(name_is_valid("OpenAI"));
        assert!(name_is_valid(&"名".repeat(64)));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"名".repeat(65)));
        assert!(remark_is_valid(&"字".repeat(500)));
        assert!(!remark_is_valid(&"字".repeat(501)));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("archived"));
        assert!(deletion_allowed(0));
        assert!(!deletion_allowed(1));
        assert!(!deletion_allowed(7));
    }
}
