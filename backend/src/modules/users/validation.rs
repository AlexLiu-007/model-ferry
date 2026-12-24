pub use crate::modules::common::email_is_valid;

pub const MAX_DISPLAY_NAME_CHARS: usize = 64;

pub fn display_name_is_valid(display_name: &str) -> bool {
    !display_name.trim().is_empty() && display_name.chars().count() <= MAX_DISPLAY_NAME_CHARS
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_field_boundaries() {
        assert!(email_is_valid("u1@acme.test"));
        assert!(email_is_valid("U1@ACME.TEST"));
        assert!(email_is_valid(&format!("{}@a.test", "x".repeat(247))));
        assert!(!email_is_valid(&format!("{}@a.test", "x".repeat(248))));
        assert!(!email_is_valid(""));
        assert!(!email_is_valid("not-an-email"));
        assert!(!email_is_valid("@acme.test"));
        assert!(!email_is_valid("u1@"));
        assert!(!email_is_valid("u1 @acme.test"));

        assert!(display_name_is_valid("Alice"));
        assert!(display_name_is_valid(&"名".repeat(64)));
        assert!(!display_name_is_valid(""));
        assert!(!display_name_is_valid("   "));
        assert!(!display_name_is_valid(&"名".repeat(65)));

        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("locked"));
    }
}
