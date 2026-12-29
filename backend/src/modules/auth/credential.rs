use super::repository;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, TimeDelta, Utc};
use mf_config::Config;
use rand::{rngs::OsRng, RngCore};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use rsa::pkcs8::DecodePrivateKey;
use rsa::traits::PublicKeyParts;
use rsa::{Oaep, RsaPrivateKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::error::Error;
use std::fmt;
use thiserror::Error;

pub const CHALLENGE_TTL_SECONDS: i64 = 120;
pub const CREDENTIAL_ALGORITHM: &str = "RSA-OAEP-256+A256GCM";
const CHALLENGE_ID_BYTES: usize = 32;
const AES_KEY_BYTES: usize = 32;
const AES_IV_BYTES: usize = 12;
const MIN_RSA_BITS: usize = 2048;
const MAX_ENCRYPTED_KEY_BYTES: usize = 1024;
const MAX_CIPHERTEXT_BYTES: usize = 16 * 1024;
const MAX_PLAINTEXT_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialPurpose {
    Login,
    ChangePassword,
    AdminCreate,
    AdminReset,
    TenantRegister,
    MemberRegister,
    PortalLogin,
}

impl CredentialPurpose {
    pub fn parse_admin(value: &str) -> Option<Self> {
        match value {
            "login" => Some(Self::Login),
            "change_password" => Some(Self::ChangePassword),
            "admin_create" => Some(Self::AdminCreate),
            "admin_reset" => Some(Self::AdminReset),
            _ => None,
        }
    }

    pub fn parse_portal(value: &str) -> Option<Self> {
        match value {
            "tenant_register" => Some(Self::TenantRegister),
            "member_register" => Some(Self::MemberRegister),
            "portal_login" => Some(Self::PortalLogin),
            "change_password" => Some(Self::ChangePassword),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::ChangePassword => "change_password",
            Self::AdminCreate => "admin_create",
            Self::AdminReset => "admin_reset",
            Self::TenantRegister => "tenant_register",
            Self::MemberRegister => "member_register",
            Self::PortalLogin => "portal_login",
        }
    }
}

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("AUTH_LOGIN_PRIVATE_KEY is not configured")]
    MissingPrivateKey,
    #[error("AUTH_LOGIN_PRIVATE_KEY is invalid: {0}")]
    InvalidPrivateKey(String),
    #[error("invalid credential request")]
    InvalidRequest,
    #[error("credential operation failed")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialEnvelope {
    pub challenge_id: String,
    pub key_id: String,
    pub encrypted_key: String,
    pub iv: String,
    pub ciphertext: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChallengeResponse {
    pub challenge_id: String,
    pub key_id: String,
    pub algorithm: &'static str,
    pub public_key_jwk: Value,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordPayload {
    pub password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordPayload {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPasswordPayload {
    pub new_password: String,
}

pub struct CredentialKeys {
    key_id: String,
    private_key: RsaPrivateKey,
    public_key_jwk: Value,
}

impl fmt::Debug for CredentialKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialKeys")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl CredentialKeys {
    pub fn from_config(config: &Config) -> Result<Self, CredentialError> {
        match &config.auth_login_private_key {
            Some(secret) => {
                Self::from_private_key(config.auth_login_key_id.clone(), secret.expose())
            }
            None => {
                tracing::warn!(
                    "AUTH_LOGIN_PRIVATE_KEY is not configured; generating an ephemeral RSA-2048 key for dev. Multi-replica deployments must configure a shared key"
                );
                let private_key = RsaPrivateKey::new(&mut OsRng, 2048)
                    .map_err(|error| CredentialError::Internal(Box::new(error)))?;
                Self::build(config.auth_login_key_id.clone(), private_key)
            }
        }
    }

    pub fn from_private_key(key_id: String, encoded: &str) -> Result<Self, CredentialError> {
        let der = decode_private_key(encoded)?;
        let private_key = RsaPrivateKey::from_pkcs8_der(&der).map_err(|error| {
            CredentialError::InvalidPrivateKey(format!("PKCS8 DER decode failed: {error}"))
        })?;
        Self::build(key_id, private_key)
    }

    fn build(key_id: String, private_key: RsaPrivateKey) -> Result<Self, CredentialError> {
        let public_key = private_key.to_public_key();
        if public_key.n().bits() < MIN_RSA_BITS {
            return Err(CredentialError::InvalidPrivateKey(
                "RSA key must be at least 2048 bits".to_owned(),
            ));
        }
        let public_key_jwk = json!({
            "kty": "RSA",
            "n": URL_SAFE_NO_PAD.encode(public_key.n().to_bytes_be()),
            "e": URL_SAFE_NO_PAD.encode(public_key.e().to_bytes_be()),
            "alg": "RSA-OAEP-256",
            "use": "enc",
        });
        Ok(Self {
            key_id,
            private_key,
            public_key_jwk,
        })
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    pub fn public_key_jwk(&self) -> &Value {
        &self.public_key_jwk
    }

    pub fn decrypt(&self, envelope: &CredentialEnvelope) -> Result<Vec<u8>, CredentialError> {
        if envelope.key_id != self.key_id {
            return Err(CredentialError::InvalidRequest);
        }
        let encrypted_key = decode_base64url(&envelope.encrypted_key)?;
        if encrypted_key.is_empty() || encrypted_key.len() > MAX_ENCRYPTED_KEY_BYTES {
            return Err(CredentialError::InvalidRequest);
        }
        let iv = decode_base64url(&envelope.iv)?;
        if iv.len() != AES_IV_BYTES {
            return Err(CredentialError::InvalidRequest);
        }
        let ciphertext = decode_base64url(&envelope.ciphertext)?;
        if ciphertext.len() < AES_IV_BYTES || ciphertext.len() > MAX_CIPHERTEXT_BYTES {
            return Err(CredentialError::InvalidRequest);
        }
        let aes_key = self
            .private_key
            .decrypt(Oaep::new::<Sha256>(), &encrypted_key)
            .map_err(|_| CredentialError::InvalidRequest)?;
        if aes_key.len() != AES_KEY_BYTES {
            return Err(CredentialError::InvalidRequest);
        }
        let unbound =
            UnboundKey::new(&AES_256_GCM, &aes_key).map_err(|_| CredentialError::InvalidRequest)?;
        let key = LessSafeKey::new(unbound);
        let nonce =
            Nonce::try_assume_unique_for_key(&iv).map_err(|_| CredentialError::InvalidRequest)?;
        let mut buffer = ciphertext;
        let plaintext = key
            .open_in_place(
                nonce,
                Aad::from(envelope.challenge_id.as_bytes()),
                &mut buffer,
            )
            .map_err(|_| CredentialError::InvalidRequest)?;
        if plaintext.len() > MAX_PLAINTEXT_BYTES {
            return Err(CredentialError::InvalidRequest);
        }
        Ok(plaintext.to_vec())
    }
}

pub async fn issue_challenge(
    pool: &PgPool,
    keys: &CredentialKeys,
    purpose: CredentialPurpose,
) -> Result<ChallengeResponse, CredentialError> {
    let mut raw_id = [0u8; CHALLENGE_ID_BYTES];
    OsRng.fill_bytes(&mut raw_id);
    let challenge_id = URL_SAFE_NO_PAD.encode(raw_id);
    let challenge_hash = hash_challenge_id(&challenge_id)?;
    let expires_at = Utc::now() + TimeDelta::seconds(CHALLENGE_TTL_SECONDS);
    repository::insert_credential_challenge(
        pool,
        &challenge_hash,
        purpose.as_str(),
        keys.key_id(),
        expires_at,
    )
    .await
    .map_err(|error| CredentialError::Internal(Box::new(error)))?;
    Ok(ChallengeResponse {
        challenge_id,
        key_id: keys.key_id().to_owned(),
        algorithm: CREDENTIAL_ALGORITHM,
        public_key_jwk: keys.public_key_jwk().clone(),
        expires_at,
    })
}

pub async fn decrypt_request<T: DeserializeOwned>(
    pool: &PgPool,
    keys: &CredentialKeys,
    purpose: CredentialPurpose,
    envelope: &CredentialEnvelope,
) -> Result<T, CredentialError> {
    if envelope.key_id != keys.key_id() {
        return Err(CredentialError::InvalidRequest);
    }
    let challenge_hash = hash_challenge_id(&envelope.challenge_id)?;
    let consumed = repository::consume_credential_challenge(
        pool,
        &challenge_hash,
        purpose.as_str(),
        keys.key_id(),
    )
    .await
    .map_err(|error| CredentialError::Internal(Box::new(error)))?;
    if !consumed {
        return Err(CredentialError::InvalidRequest);
    }
    let plaintext = keys.decrypt(envelope)?;
    serde_json::from_slice(&plaintext).map_err(|_| CredentialError::InvalidRequest)
}

fn hash_challenge_id(challenge_id: &str) -> Result<Vec<u8>, CredentialError> {
    let raw = decode_base64url(challenge_id)?;
    if raw.len() != CHALLENGE_ID_BYTES {
        return Err(CredentialError::InvalidRequest);
    }
    Ok(Sha256::digest(raw).to_vec())
}

fn decode_base64url(value: &str) -> Result<Vec<u8>, CredentialError> {
    if value.is_empty() || value.len() > MAX_CIPHERTEXT_BYTES * 2 {
        return Err(CredentialError::InvalidRequest);
    }
    URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| CredentialError::InvalidRequest)
}

fn decode_private_key(encoded: &str) -> Result<Vec<u8>, CredentialError> {
    let trimmed = encoded.trim();
    if trimmed.contains("-----BEGIN") {
        let body: String = trimmed
            .lines()
            .filter(|line| !line.trim_start().starts_with("-----"))
            .collect::<Vec<_>>()
            .join("");
        return STANDARD
            .decode(body)
            .map_err(|error| CredentialError::InvalidPrivateKey(error.to_string()));
    }
    let compact: String = trimmed
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    STANDARD
        .decode(&compact)
        .or_else(|_| URL_SAFE_NO_PAD.decode(&compact))
        .map_err(|error| CredentialError::InvalidPrivateKey(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::pkcs8::EncodePrivateKey;

    fn keys() -> CredentialKeys {
        let private_key = RsaPrivateKey::new(&mut OsRng, 2048).expect("generate key");
        let der = private_key
            .to_pkcs8_der()
            .expect("encode pkcs8")
            .as_bytes()
            .to_vec();
        CredentialKeys::from_private_key("v1".to_owned(), &STANDARD.encode(der)).expect("load key")
    }

    fn encrypt(keys: &CredentialKeys, challenge_id: &str, plaintext: &[u8]) -> CredentialEnvelope {
        let public = keys.private_key.to_public_key();
        let mut aes_key = [0u8; AES_KEY_BYTES];
        let mut iv = [0u8; AES_IV_BYTES];
        OsRng.fill_bytes(&mut aes_key);
        OsRng.fill_bytes(&mut iv);
        let mut in_out = plaintext.to_vec();
        let unbound = UnboundKey::new(&AES_256_GCM, &aes_key).expect("aes key");
        let key = LessSafeKey::new(unbound);
        let nonce = Nonce::assume_unique_for_key(iv);
        key.seal_in_place_append_tag(nonce, Aad::from(challenge_id.as_bytes()), &mut in_out)
            .expect("seal");
        let encrypted_key = public
            .encrypt(&mut OsRng, Oaep::new::<Sha256>(), &aes_key)
            .expect("rsa encrypt");
        CredentialEnvelope {
            challenge_id: challenge_id.to_owned(),
            key_id: "v1".to_owned(),
            encrypted_key: URL_SAFE_NO_PAD.encode(encrypted_key),
            iv: URL_SAFE_NO_PAD.encode(iv),
            ciphertext: URL_SAFE_NO_PAD.encode(in_out),
        }
    }

    #[test]
    fn envelope_round_trip_rejects_tampering_and_aad_mismatch() {
        let keys = keys();
        let challenge_id = URL_SAFE_NO_PAD.encode([7u8; CHALLENGE_ID_BYTES]);
        let envelope = encrypt(&keys, &challenge_id, br#"{"password":"Secret#2026"}"#);
        let plaintext = keys.decrypt(&envelope).expect("decrypt envelope");
        assert_eq!(plaintext, br#"{"password":"Secret#2026"}"#);

        let mut wrong_aad = envelope.clone();
        wrong_aad.challenge_id = URL_SAFE_NO_PAD.encode([8u8; CHALLENGE_ID_BYTES]);
        assert!(matches!(
            keys.decrypt(&wrong_aad),
            Err(CredentialError::InvalidRequest)
        ));

        let mut tampered_ciphertext = envelope.clone();
        let mut bytes = decode_base64url(&tampered_ciphertext.ciphertext).expect("decode");
        bytes[0] ^= 0x01;
        tampered_ciphertext.ciphertext = URL_SAFE_NO_PAD.encode(bytes);
        assert!(matches!(
            keys.decrypt(&tampered_ciphertext),
            Err(CredentialError::InvalidRequest)
        ));

        let mut tampered_key = envelope.clone();
        let mut bytes = decode_base64url(&tampered_key.encrypted_key).expect("decode");
        bytes[0] ^= 0x01;
        tampered_key.encrypted_key = URL_SAFE_NO_PAD.encode(bytes);
        assert!(matches!(
            keys.decrypt(&tampered_key),
            Err(CredentialError::InvalidRequest)
        ));

        let mut wrong_key_id = envelope;
        wrong_key_id.key_id = "v2".to_owned();
        assert!(matches!(
            keys.decrypt(&wrong_key_id),
            Err(CredentialError::InvalidRequest)
        ));
    }
}
