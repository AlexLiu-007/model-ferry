use crate::modules::portal_auth::service::ROLE_OWNER;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use ring::digest::{digest, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use uuid::Uuid;

pub const KEY_PREFIX_LITERAL: &str = "sk-mf-";
pub const KEY_RANDOM_BYTES: usize = 32;
pub const KEY_PREFIX_CHARS: usize = 12;
pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_KEYS_PER_TENANT: i64 = 100;
pub const MAX_ALLOWED_MODELS: usize = 100;
pub const MAX_RPM_LIMIT: i64 = 1_000_000;
pub const MAX_TPM_LIMIT: i64 = 1_000_000_000;
pub const MAX_MONTHLY_TOKEN_LIMIT: i64 = 1_000_000_000_000;

pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_DISABLED: &str = "disabled";

pub const APPROVAL_PENDING: &str = "pending";
pub const APPROVAL_APPROVED: &str = "approved";
pub const APPROVAL_REJECTED: &str = "rejected";

pub fn generate_key_from_bytes(bytes: [u8; KEY_RANDOM_BYTES]) -> (String, String, Vec<u8>) {
    let secret = format!("{KEY_PREFIX_LITERAL}{}", URL_SAFE_NO_PAD.encode(bytes));
    let key_prefix = secret[..KEY_PREFIX_CHARS].to_owned();
    let key_hash = digest(&SHA256, secret.as_bytes()).as_ref().to_vec();
    (secret, key_prefix, key_hash)
}

pub fn generate_key() -> (String, String, Vec<u8>) {
    let mut bytes = [0u8; KEY_RANDOM_BYTES];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system random source is available");
    generate_key_from_bytes(bytes)
}

pub fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    let length = trimmed.chars().count();
    (1..=MAX_NAME_CHARS).contains(&length) && !trimmed.chars().any(char::is_control)
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, STATUS_ACTIVE | STATUS_DISABLED)
}

pub fn key_limit_reached(existing: i64) -> bool {
    existing >= MAX_KEYS_PER_TENANT
}

pub fn can_assign(role: &str) -> bool {
    role == ROLE_OWNER
}

pub fn initial_approval_status(role: &str) -> &'static str {
    if role == ROLE_OWNER {
        APPROVAL_APPROVED
    } else {
        APPROVAL_PENDING
    }
}

pub fn can_review(approval_status: &str) -> bool {
    approval_status == APPROVAL_PENDING
}

pub fn rpm_limit_is_valid(value: i64) -> bool {
    (1..=MAX_RPM_LIMIT).contains(&value)
}

pub fn tpm_limit_is_valid(value: i64) -> bool {
    (1..=MAX_TPM_LIMIT).contains(&value)
}

pub fn monthly_token_limit_is_valid(value: i64) -> bool {
    (1..=MAX_MONTHLY_TOKEN_LIMIT).contains(&value)
}

pub fn visible_to(
    role: &str,
    actor_id: Uuid,
    created_by: Uuid,
    assigned_user_id: Option<Uuid>,
) -> bool {
    role == ROLE_OWNER || created_by == actor_id || assigned_user_id == Some(actor_id)
}

pub fn can_manage(role: &str, actor_id: Uuid, created_by: Uuid) -> bool {
    role == ROLE_OWNER || created_by == actor_id
}

pub fn normalize_allowed_models(models: &[String]) -> Option<Vec<String>> {
    if models.len() > MAX_ALLOWED_MODELS {
        return None;
    }
    let mut normalized: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for model in models {
        let trimmed = model.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return None;
        }
        let key = trimmed.to_lowercase();
        if !seen.iter().any(|existing| existing == &key) {
            seen.push(key);
            normalized.push(trimmed.to_owned());
        }
    }
    Some(normalized)
}

pub fn canonicalize_allowed_models(
    normalized: &[String],
    active_names: &[String],
) -> Option<Vec<String>> {
    let mut canonical: Vec<String> = Vec::new();
    for model in normalized {
        let lower = model.to_lowercase();
        let name = active_names
            .iter()
            .find(|candidate| candidate.to_lowercase() == lower)?;
        if !canonical.iter().any(|existing| existing == name) {
            canonical.push(name.clone());
        }
    }
    Some(canonical)
}

pub fn next_disabled_at(
    current_status: &str,
    next_status: &str,
    current_disabled_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    if next_status == STATUS_ACTIVE {
        None
    } else if current_status == STATUS_ACTIVE || current_disabled_at.is_none() {
        Some(now)
    } else {
        current_disabled_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    #[test]
    fn generated_key_format_prefix_and_hash() {
        let bytes = [7u8; KEY_RANDOM_BYTES];
        let (secret, key_prefix, key_hash) = generate_key_from_bytes(bytes);
        let (again, prefix_again, hash_again) = generate_key_from_bytes(bytes);
        assert_eq!(secret, again);
        assert_eq!(key_prefix, prefix_again);
        assert_eq!(key_hash, hash_again);

        assert!(secret.starts_with(KEY_PREFIX_LITERAL));
        assert_eq!(secret.len(), KEY_PREFIX_LITERAL.len() + 43);
        assert_eq!(key_prefix.len(), KEY_PREFIX_CHARS);
        assert_eq!(key_prefix, secret[..KEY_PREFIX_CHARS]);
        assert_eq!(key_hash.len(), 32);
        assert_eq!(key_hash, digest(&SHA256, secret.as_bytes()).as_ref());

        let (other_secret, other_prefix, other_hash) =
            generate_key_from_bytes([8u8; KEY_RANDOM_BYTES]);
        assert_ne!(other_secret, secret);
        assert_ne!(other_prefix, key_prefix);
        assert_ne!(other_hash, key_hash);

        let (random_secret, random_prefix, random_hash) = generate_key();
        assert!(random_secret.starts_with(KEY_PREFIX_LITERAL));
        assert_eq!(random_prefix, random_secret[..KEY_PREFIX_CHARS]);
        assert_eq!(random_hash.len(), 32);
    }

    #[test]
    fn name_and_status_validation() {
        assert!(name_is_valid("prod"));
        assert!(name_is_valid("  prod  "));
        assert!(name_is_valid(&"名".repeat(MAX_NAME_CHARS)));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid("   "));
        assert!(!name_is_valid(&"a".repeat(MAX_NAME_CHARS + 1)));
        assert!(!name_is_valid("bad\u{0007}name"));
        assert!(!name_is_valid("bad\nname"));

        assert!(status_is_valid("active"));
        assert!(status_is_valid("disabled"));
        assert!(!status_is_valid("revoked"));
        assert!(!status_is_valid(""));
    }

    #[test]
    fn visibility_and_management_matrix() {
        let owner = Uuid::new_v4();
        let member = Uuid::new_v4();
        let other = Uuid::new_v4();

        assert!(visible_to("owner", owner, other, None));
        assert!(can_manage("owner", owner, other));

        assert!(visible_to("member", member, member, None));
        assert!(can_manage("member", member, member));
        assert!(visible_to("member", member, other, Some(member)));
        assert!(!can_manage("member", member, other));
        assert!(!visible_to("member", member, other, None));
        assert!(!visible_to("member", member, other, Some(owner)));
        assert!(!can_manage("member", member, other));
    }

    #[test]
    fn rate_limit_boundaries() {
        assert!(!rpm_limit_is_valid(0));
        assert!(rpm_limit_is_valid(1));
        assert!(rpm_limit_is_valid(MAX_RPM_LIMIT));
        assert!(!rpm_limit_is_valid(MAX_RPM_LIMIT + 1));
        assert!(!rpm_limit_is_valid(-1));

        assert!(!tpm_limit_is_valid(0));
        assert!(tpm_limit_is_valid(1));
        assert!(tpm_limit_is_valid(MAX_TPM_LIMIT));
        assert!(!tpm_limit_is_valid(MAX_TPM_LIMIT + 1));
        assert!(!tpm_limit_is_valid(-1));
    }

    #[test]
    fn approval_status_rules() {
        assert_eq!(initial_approval_status("owner"), APPROVAL_APPROVED);
        assert_eq!(initial_approval_status("member"), APPROVAL_PENDING);
        assert_eq!(initial_approval_status(""), APPROVAL_PENDING);

        assert!(can_review(APPROVAL_PENDING));
        assert!(!can_review(APPROVAL_APPROVED));
        assert!(!can_review(APPROVAL_REJECTED));
        assert!(!can_review(""));
    }

    #[test]
    fn key_limit_and_assignment_rules() {
        assert!(!key_limit_reached(0));
        assert!(!key_limit_reached(MAX_KEYS_PER_TENANT - 1));
        assert!(key_limit_reached(MAX_KEYS_PER_TENANT));
        assert!(key_limit_reached(MAX_KEYS_PER_TENANT + 1));

        assert!(can_assign("owner"));
        assert!(!can_assign("member"));
        assert!(!can_assign(""));
    }

    #[test]
    fn allowed_models_normalization_and_canonicalization() {
        assert_eq!(
            normalize_allowed_models(&[
                "  gpt-4o  ".to_owned(),
                "Claude-3".to_owned(),
                "gpt-4o".to_owned(),
                "claude-3".to_owned(),
            ]),
            Some(vec!["gpt-4o".to_owned(), "Claude-3".to_owned()])
        );
        assert_eq!(normalize_allowed_models(&[]), Some(Vec::new()));
        assert_eq!(normalize_allowed_models(&["  ".to_owned()]), None);
        assert_eq!(normalize_allowed_models(&["bad\nname".to_owned()]), None);
        let hundred: Vec<String> = (0..MAX_ALLOWED_MODELS)
            .map(|index| format!("m-{index}"))
            .collect();
        assert_eq!(normalize_allowed_models(&hundred), Some(hundred));
        let hundred_one: Vec<String> = (0..=MAX_ALLOWED_MODELS)
            .map(|index| format!("m-{index}"))
            .collect();
        assert_eq!(normalize_allowed_models(&hundred_one), None);

        let active = vec!["GPT-4o".to_owned(), "claude-3".to_owned()];
        assert_eq!(
            canonicalize_allowed_models(
                &[
                    "gpt-4o".to_owned(),
                    "CLAUDE-3".to_owned(),
                    "Gpt-4O".to_owned()
                ],
                &active,
            ),
            Some(vec!["GPT-4o".to_owned(), "claude-3".to_owned()])
        );
        assert_eq!(
            canonicalize_allowed_models(&["missing".to_owned()], &active),
            None
        );
    }

    #[test]
    fn disabled_at_follows_status_transitions() {
        let now = Utc::now();
        let previous = now - TimeDelta::seconds(60);

        assert_eq!(next_disabled_at("active", "disabled", None, now), Some(now));
        assert_eq!(
            next_disabled_at("disabled", "disabled", Some(previous), now),
            Some(previous)
        );
        assert_eq!(
            next_disabled_at("disabled", "disabled", None, now),
            Some(now)
        );
        assert_eq!(
            next_disabled_at("disabled", "active", Some(previous), now),
            None
        );
        assert_eq!(next_disabled_at("active", "active", None, now), None);
    }
}
