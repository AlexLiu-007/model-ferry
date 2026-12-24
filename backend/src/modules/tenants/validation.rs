use crate::modules::common::email_is_valid;

pub const MAX_NAME_CHARS: usize = 64;
pub const MIN_SLUG_CHARS: usize = 2;
pub const MAX_SLUG_CHARS: usize = 32;
pub const MAX_CONTACT_PHONE_CHARS: usize = 32;
pub const MAX_REMARK_CHARS: usize = 500;

pub fn name_is_valid(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_NAME_CHARS
}

pub fn slug_is_valid(slug: &str) -> bool {
    let length = slug.chars().count();
    if !(MIN_SLUG_CHARS..=MAX_SLUG_CHARS).contains(&length) {
        return false;
    }
    let mut characters = slug.chars();
    let first = characters.next();
    let last = slug.chars().last();
    let edge_ok = |character: Option<char>| {
        character.is_some_and(|value| value.is_ascii_lowercase() || value.is_ascii_digit())
    };
    edge_ok(first)
        && edge_ok(last)
        && slug
            .chars()
            .all(|value| value.is_ascii_lowercase() || value.is_ascii_digit() || value == '-')
}

pub fn contact_email_is_valid(email: Option<&str>) -> bool {
    match email {
        None => true,
        Some(value) => email_is_valid(value),
    }
}

pub fn contact_phone_is_valid(phone: Option<&str>) -> bool {
    match phone {
        None => true,
        Some(value) => value.chars().count() <= MAX_CONTACT_PHONE_CHARS,
    }
}

pub fn remark_is_valid(remark: &str) -> bool {
    remark.chars().count() <= MAX_REMARK_CHARS
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenant_field_boundaries() {
        assert!(name_is_valid("Acme"));
        assert!(name_is_valid(&"名".repeat(64)));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"名".repeat(65)));

        assert!(slug_is_valid("ab"));
        assert!(slug_is_valid("acme-corp-01"));
        assert!(slug_is_valid(&format!("a{}", "b".repeat(31))));
        assert!(!slug_is_valid("a"));
        assert!(!slug_is_valid(&format!("a{}", "b".repeat(32))));
        assert!(!slug_is_valid("Acme"));
        assert!(!slug_is_valid("acme corp"));
        assert!(!slug_is_valid("-acme"));
        assert!(!slug_is_valid("acme-"));

        assert!(contact_email_is_valid(None));
        assert!(contact_email_is_valid(Some("ops@acme.test")));
        assert!(!contact_email_is_valid(Some("not-an-email")));
        assert!(contact_phone_is_valid(None));
        assert!(contact_phone_is_valid(Some(&"1".repeat(32))));
        assert!(!contact_phone_is_valid(Some(&"1".repeat(33))));
        assert!(remark_is_valid(&"字".repeat(500)));
        assert!(!remark_is_valid(&"字".repeat(501)));
        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("locked"));
    }
}
