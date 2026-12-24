use crate::modules::common::email_is_valid;
use crate::modules::tenants::validation as tenant_validation;
use crate::modules::users::validation as user_validation;
use rand::{rngs::OsRng, RngCore};

pub const AUTO_SLUG_PREFIX: &str = "t-";
pub const AUTO_SLUG_RANDOM_CHARS: usize = 8;
pub const AUTO_SLUG_ATTEMPTS: usize = 3;

const AUTO_SLUG_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

pub fn auto_slug_candidates() -> impl Iterator<Item = String> {
    (0..AUTO_SLUG_ATTEMPTS).map(|_| auto_slug())
}

fn auto_slug() -> String {
    let mut random = [0u8; AUTO_SLUG_RANDOM_CHARS];
    OsRng.fill_bytes(&mut random);
    let mut slug = String::with_capacity(AUTO_SLUG_PREFIX.len() + AUTO_SLUG_RANDOM_CHARS);
    slug.push_str(AUTO_SLUG_PREFIX);
    for byte in random {
        slug.push(AUTO_SLUG_ALPHABET[byte as usize % AUTO_SLUG_ALPHABET.len()] as char);
    }
    slug
}

pub fn tenant_registration_fields_valid(
    name: &str,
    slug: Option<&str>,
    contact_email: Option<&str>,
    contact_phone: Option<&str>,
    email: &str,
    display_name: &str,
) -> bool {
    tenant_validation::name_is_valid(name)
        && slug.is_none_or(tenant_validation::slug_is_valid)
        && tenant_validation::contact_email_is_valid(contact_email)
        && tenant_validation::contact_phone_is_valid(contact_phone)
        && user_validation::email_is_valid(email)
        && user_validation::display_name_is_valid(display_name)
}

pub fn member_registration_fields_valid(email: &str, display_name: &str) -> bool {
    email_is_valid(email) && user_validation::display_name_is_valid(display_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenant_registration_fields_and_auto_slug_candidates() {
        assert!(tenant_registration_fields_valid(
            "Acme",
            None,
            Some("ops@acme.test"),
            Some("021-1234"),
            "owner@acme.test",
            "Owner",
        ));
        assert!(tenant_registration_fields_valid(
            "Acme",
            Some("acme"),
            None,
            None,
            "owner@acme.test",
            "Owner",
        ));
        assert!(!tenant_registration_fields_valid(
            " ",
            None,
            None,
            None,
            "owner@acme.test",
            "Owner"
        ));
        assert!(!tenant_registration_fields_valid(
            "Acme",
            Some("Acme"),
            None,
            None,
            "owner@acme.test",
            "Owner"
        ));
        assert!(!tenant_registration_fields_valid(
            "Acme",
            None,
            Some("not-an-email"),
            None,
            "owner@acme.test",
            "Owner"
        ));
        assert!(!tenant_registration_fields_valid(
            "Acme",
            None,
            None,
            None,
            "not-an-email",
            "Owner"
        ));
        assert!(!tenant_registration_fields_valid(
            "Acme",
            None,
            None,
            None,
            "owner@acme.test",
            ""
        ));
        assert!(!member_registration_fields_valid("not-an-email", "Member"));
        assert!(member_registration_fields_valid("new@acme.test", "Member"));

        let candidates: Vec<String> = auto_slug_candidates().collect();
        assert_eq!(candidates.len(), AUTO_SLUG_ATTEMPTS);
        for candidate in candidates {
            assert_eq!(
                candidate.len(),
                AUTO_SLUG_PREFIX.len() + AUTO_SLUG_RANDOM_CHARS
            );
            assert!(candidate.starts_with(AUTO_SLUG_PREFIX));
            assert!(candidate[AUTO_SLUG_PREFIX.len()..]
                .chars()
                .all(|value| value.is_ascii_lowercase() || value.is_ascii_digit()));
            assert!(tenant_validation::slug_is_valid(&candidate));
        }
    }
}
