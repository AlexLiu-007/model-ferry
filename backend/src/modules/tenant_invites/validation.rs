use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};

pub const INVITE_TOKEN_BYTES: usize = 32;
pub const INVITE_TOKEN_MAX_ENCODED_CHARS: usize = 512;
pub const INVITE_DEFAULT_TTL_SECONDS: i64 = 604_800;
pub const INVITE_MIN_TTL_SECONDS: i64 = 3_600;
pub const INVITE_MAX_TTL_SECONDS: i64 = 2_592_000;

pub fn generate_invite_token() -> (String, Vec<u8>) {
    let mut raw = [0u8; INVITE_TOKEN_BYTES];
    OsRng.fill_bytes(&mut raw);
    let hash = Sha256::digest(raw).to_vec();
    (URL_SAFE_NO_PAD.encode(raw), hash)
}

pub fn hash_invite_token(token: &str) -> Option<Vec<u8>> {
    if token.is_empty() || token.len() > INVITE_TOKEN_MAX_ENCODED_CHARS {
        return None;
    }
    let raw = URL_SAFE_NO_PAD.decode(token).ok()?;
    if raw.len() != INVITE_TOKEN_BYTES {
        return None;
    }
    Some(Sha256::digest(&raw).to_vec())
}

pub fn ttl_is_valid(seconds: i64) -> bool {
    (INVITE_MIN_TTL_SECONDS..=INVITE_MAX_TTL_SECONDS).contains(&seconds)
}

pub fn invite_status_is_valid(status: &str) -> bool {
    matches!(status, "pending" | "accepted" | "revoked" | "expired")
}

pub fn invite_usable(status: &str, expires_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    status == "pending" && expires_at > now
}

pub fn invite_email_matches(bound_email: &str, submitted_email: &str) -> bool {
    bound_email
        .trim()
        .eq_ignore_ascii_case(submitted_email.trim())
}

pub fn invite_url(base_url: Option<&str>, token: &str) -> String {
    match base_url.map(str::trim).filter(|value| !value.is_empty()) {
        Some(base) => format!("{}/register?token={token}", base.trim_end_matches('/')),
        None => format!("/register?token={token}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    #[test]
    fn invite_token_hash_ttl_status_email_and_url_rules() {
        let (token, hash) = generate_invite_token();
        assert_eq!(hash.len(), 32);
        assert_eq!(hash_invite_token(&token).as_deref(), Some(hash.as_slice()));

        let raw = URL_SAFE_NO_PAD.decode(&token).expect("decode token");
        assert_eq!(raw.len(), INVITE_TOKEN_BYTES);
        assert_eq!(hash, Sha256::digest(&raw).to_vec());

        assert!(hash_invite_token("").is_none());
        assert!(hash_invite_token("not base64url!").is_none());
        assert!(
            hash_invite_token(&URL_SAFE_NO_PAD.encode([1u8; INVITE_TOKEN_BYTES - 1])).is_none()
        );
        assert!(hash_invite_token(&"a".repeat(INVITE_TOKEN_MAX_ENCODED_CHARS + 1)).is_none());

        assert!(!ttl_is_valid(0));
        assert!(!ttl_is_valid(INVITE_MIN_TTL_SECONDS - 1));
        assert!(ttl_is_valid(INVITE_MIN_TTL_SECONDS));
        assert!(ttl_is_valid(INVITE_DEFAULT_TTL_SECONDS));
        assert!(ttl_is_valid(INVITE_MAX_TTL_SECONDS));
        assert!(!ttl_is_valid(INVITE_MAX_TTL_SECONDS + 1));

        let now = Utc::now();
        assert!(invite_usable("pending", now + TimeDelta::seconds(1), now));
        assert!(!invite_usable("pending", now, now));
        assert!(!invite_usable("pending", now - TimeDelta::seconds(1), now));
        assert!(!invite_usable(
            "accepted",
            now + TimeDelta::seconds(60),
            now
        ));
        assert!(!invite_usable("revoked", now + TimeDelta::seconds(60), now));
        assert!(!invite_usable("expired", now + TimeDelta::seconds(60), now));

        assert!(invite_email_matches("New@Acme.Test", " new@acme.test "));
        assert!(!invite_email_matches("new@acme.test", "other@acme.test"));

        for status in ["pending", "accepted", "revoked", "expired"] {
            assert!(invite_status_is_valid(status));
        }
        assert!(!invite_status_is_valid("consumed"));

        assert_eq!(
            invite_url(Some("https://portal.example.test"), "tok"),
            "https://portal.example.test/register?token=tok"
        );
        assert_eq!(
            invite_url(Some("https://portal.example.test/"), "tok"),
            "https://portal.example.test/register?token=tok"
        );
        assert_eq!(invite_url(None, "tok"), "/register?token=tok");
        assert_eq!(invite_url(Some("   "), "tok"), "/register?token=tok");
    }
}
