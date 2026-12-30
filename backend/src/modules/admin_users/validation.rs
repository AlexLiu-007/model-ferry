use uuid::Uuid;

pub const BUILT_IN_ADMIN_USERNAME: &str = "admin";
pub const ADMIN_ROLE: &str = crate::modules::auth::permissions::ROLE_ADMIN;
pub const SUPER_ADMIN_ROLE: &str = crate::modules::auth::permissions::ROLE_SUPER_ADMIN;
pub const OPERATIONS_ROLE: &str = crate::modules::auth::permissions::ROLE_OPERATIONS;
pub const FINANCE_ROLE: &str = crate::modules::auth::permissions::ROLE_FINANCE;
pub const ACTIVE_STATUS: &str = "active";
pub const DISABLED_STATUS: &str = "disabled";

pub const MIN_USERNAME_CHARS: usize = 3;
pub const MAX_USERNAME_CHARS: usize = 64;
pub const MAX_DISPLAY_NAME_CHARS: usize = 64;
pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_BYTES: usize = 1024;

pub fn is_built_in_admin(username: &str) -> bool {
    username == BUILT_IN_ADMIN_USERNAME
}

pub fn username_is_valid(username: &str) -> bool {
    let length = username.chars().count();
    (MIN_USERNAME_CHARS..=MAX_USERNAME_CHARS).contains(&length)
        && username.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

pub fn email_is_valid(email: &str) -> bool {
    !email.is_empty()
        && !email.chars().any(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
}

pub fn display_name_is_valid(display_name: &str) -> bool {
    !display_name.trim().is_empty() && display_name.chars().count() <= MAX_DISPLAY_NAME_CHARS
}

pub fn password_is_valid(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_CHARS && password.len() <= MAX_PASSWORD_BYTES
}

pub fn role_is_valid(role: &str) -> bool {
    matches!(
        role,
        ADMIN_ROLE | SUPER_ADMIN_ROLE | OPERATIONS_ROLE | FINANCE_ROLE
    )
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, ACTIVE_STATUS | DISABLED_STATUS)
}

pub fn password_change_is_valid(current_password: &str, new_password: &str) -> bool {
    password_is_valid(new_password) && new_password != current_password
}

pub fn modifies_own_role_or_status(
    actor_id: Uuid,
    target_id: Uuid,
    role: Option<&str>,
    status: Option<&str>,
) -> bool {
    actor_id == target_id && (role.is_some() || status.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_email_and_display_name_boundaries() {
        assert!(username_is_valid("abc"));
        assert!(username_is_valid("Alice_01.x-y"));
        assert!(username_is_valid(&"a".repeat(64)));
        assert!(!username_is_valid("ab"));
        assert!(!username_is_valid(&"a".repeat(65)));
        assert!(!username_is_valid("alice@example.com"));
        assert!(!username_is_valid("ali ce"));
        assert!(!username_is_valid(" alice"));

        assert!(email_is_valid("Alice@Example.COM"));
        assert!(email_is_valid("a+b@sub.example.com"));
        assert!(!email_is_valid(""));
        assert!(!email_is_valid("not-an-email"));
        assert!(!email_is_valid("@example.com"));
        assert!(!email_is_valid("alice@"));
        assert!(!email_is_valid("alice @example.com"));
        assert!(!email_is_valid(" alice@example.com"));

        assert!(display_name_is_valid("Alice"));
        assert!(display_name_is_valid(&"名".repeat(64)));
        assert!(!display_name_is_valid(""));
        assert!(!display_name_is_valid("   "));
        assert!(!display_name_is_valid(&"名".repeat(65)));
    }

    #[test]
    fn password_role_status_and_builtin_rules() {
        assert!(password_is_valid("12345678"));
        assert!(!password_is_valid("1234567"));
        assert!(password_is_valid(&"a".repeat(MAX_PASSWORD_BYTES)));
        assert!(!password_is_valid(&"a".repeat(MAX_PASSWORD_BYTES + 1)));
        assert!(password_change_is_valid("Old#2026", "New#2026"));
        assert!(!password_change_is_valid("Same#2026", "Same#2026"));
        assert!(!password_change_is_valid("Old#2026", "short"));

        assert!(role_is_valid("admin"));
        assert!(role_is_valid("super_admin"));
        assert!(role_is_valid("operations"));
        assert!(role_is_valid("finance"));
        assert!(!role_is_valid("root"));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("locked"));

        assert!(is_built_in_admin("admin"));
        assert!(!is_built_in_admin("Admin"));
        assert!(!is_built_in_admin("admin2"));
    }

    #[test]
    fn self_role_or_status_guard() {
        let actor = Uuid::new_v4();
        let other = Uuid::new_v4();
        assert!(modifies_own_role_or_status(
            actor,
            actor,
            Some("admin"),
            None
        ));
        assert!(modifies_own_role_or_status(
            actor,
            actor,
            None,
            Some("disabled")
        ));
        assert!(!modifies_own_role_or_status(actor, actor, None, None));
        assert!(!modifies_own_role_or_status(
            actor,
            other,
            Some("admin"),
            Some("disabled")
        ));
    }
}
