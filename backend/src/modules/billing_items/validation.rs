pub const MIN_CODE_CHARS: usize = 2;
pub const MAX_CODE_CHARS: usize = 64;
pub const MAX_NAME_CHARS: usize = 128;
pub const MAX_DESCRIPTION_CHARS: usize = 500;

pub const UNITS: [&str; 7] = [
    "token",
    "image",
    "second",
    "request",
    "page",
    "character",
    "custom",
];
pub const CATEGORIES: [&str; 6] = ["input", "output", "cache", "media", "tool", "fixed"];

pub fn code_is_valid(code: &str) -> bool {
    let length = code.chars().count();
    if !(MIN_CODE_CHARS..=MAX_CODE_CHARS).contains(&length) {
        return false;
    }
    let mut characters = code.chars();
    let first_ok = characters
        .next()
        .is_some_and(|value| value.is_ascii_lowercase());
    first_ok
        && code
            .chars()
            .all(|value| value.is_ascii_lowercase() || value.is_ascii_digit() || value == '_')
}

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_NAME_CHARS
}

pub fn description_is_valid(description: &str) -> bool {
    description.chars().count() <= MAX_DESCRIPTION_CHARS
}

pub fn unit_is_valid(unit: &str) -> bool {
    UNITS.contains(&unit)
}

pub fn category_is_valid(category: &str) -> bool {
    CATEGORIES.contains(&category)
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn billing_item_field_boundaries() {
        assert!(code_is_valid("text_input"));
        assert!(code_is_valid("ab"));
        assert!(code_is_valid(&format!("a{}", "b".repeat(63))));
        assert!(!code_is_valid("a"));
        assert!(!code_is_valid(&format!("a{}", "b".repeat(64))));
        assert!(!code_is_valid("Text_Input"));
        assert!(!code_is_valid("1text"));
        assert!(!code_is_valid("text-input"));
        assert!(!code_is_valid("text input"));
        assert!(!code_is_valid(""));

        assert!(name_is_valid("文本输入"));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"名".repeat(129)));
        assert!(description_is_valid(&"字".repeat(500)));
        assert!(!description_is_valid(&"字".repeat(501)));

        assert!(unit_is_valid("token"));
        assert!(unit_is_valid("custom"));
        assert!(!unit_is_valid("word"));
        assert!(category_is_valid("cache"));
        assert!(category_is_valid("fixed"));
        assert!(!category_is_valid("other"));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("deleted"));
    }
}
