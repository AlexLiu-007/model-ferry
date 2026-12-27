use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use mf_config::Config;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::digest::{Context, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use thiserror::Error;

pub const KEY_BYTES: usize = 32;
pub const NONCE_BYTES: usize = 12;
pub const CIPHERTEXT_PREFIX: &str = "v1:";
const DERIVATION_PREFIX: &str = "model-ferry:channel-secret:v1:";
const VIRTUAL_KEY_DERIVATION_PREFIX: &str = "model-ferry:virtual-key-secret:v1:";
const TAG_BYTES: usize = 16;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid channel secret key")]
    InvalidKey,
    #[error("invalid secret ciphertext")]
    InvalidCiphertext,
    #[error("secret encryption failed")]
    Encryption,
}

fn derive_key(prefix: &str, jwt_secret: &str) -> [u8; KEY_BYTES] {
    let mut context = Context::new(&SHA256);
    context.update(prefix.as_bytes());
    context.update(jwt_secret.as_bytes());
    let digest = context.finish();
    let mut key = [0u8; KEY_BYTES];
    key.copy_from_slice(digest.as_ref());
    key
}

pub fn derive_key_from_jwt(jwt_secret: &str) -> [u8; KEY_BYTES] {
    derive_key(DERIVATION_PREFIX, jwt_secret)
}

/// 虚拟 Key 明文密文专用密钥：与通道密钥/JWT_SECRET 域分离派生，不复用 `CHANNEL_SECRET_KEY`。
pub fn virtual_key_key_from_config(config: &Config) -> [u8; KEY_BYTES] {
    derive_key(VIRTUAL_KEY_DERIVATION_PREFIX, config.jwt_secret.expose())
}

pub fn channel_key_from_config(config: &Config) -> Result<[u8; KEY_BYTES], CryptoError> {
    match &config.channel_secret_key {
        Some(secret) => {
            let bytes = STANDARD
                .decode(secret.expose())
                .map_err(|_| CryptoError::InvalidKey)?;
            <[u8; KEY_BYTES]>::try_from(bytes.as_slice()).map_err(|_| CryptoError::InvalidKey)
        }
        None => {
            tracing::warn!(
                "CHANNEL_SECRET_KEY is not configured; deriving the channel secret key from JWT_SECRET. Configure CHANNEL_SECRET_KEY explicitly in production"
            );
            Ok(derive_key_from_jwt(config.jwt_secret.expose()))
        }
    }
}

pub fn encrypt_secret(key: &[u8; KEY_BYTES], plaintext: &str) -> Result<String, CryptoError> {
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| CryptoError::InvalidKey)?;
    let sealing_key = LessSafeKey::new(unbound);
    let mut nonce_bytes = [0u8; NONCE_BYTES];
    SystemRandom::new()
        .fill(&mut nonce_bytes)
        .map_err(|_| CryptoError::Encryption)?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = plaintext.as_bytes().to_vec();
    sealing_key
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
        .map_err(|_| CryptoError::Encryption)?;
    let mut payload = Vec::with_capacity(NONCE_BYTES + in_out.len());
    payload.extend_from_slice(&nonce_bytes);
    payload.extend_from_slice(&in_out);
    Ok(format!("{CIPHERTEXT_PREFIX}{}", STANDARD.encode(payload)))
}

pub fn decrypt_secret(key: &[u8; KEY_BYTES], token: &str) -> Result<String, CryptoError> {
    let encoded = token
        .strip_prefix(CIPHERTEXT_PREFIX)
        .ok_or(CryptoError::InvalidCiphertext)?;
    let payload = STANDARD
        .decode(encoded)
        .map_err(|_| CryptoError::InvalidCiphertext)?;
    if payload.len() < NONCE_BYTES + TAG_BYTES {
        return Err(CryptoError::InvalidCiphertext);
    }
    let (nonce_bytes, ciphertext) = payload.split_at(NONCE_BYTES);
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| CryptoError::InvalidKey)?;
    let opening_key = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(nonce_bytes)
        .map_err(|_| CryptoError::InvalidCiphertext)?;
    let mut in_out = ciphertext.to_vec();
    let plaintext = opening_key
        .open_in_place(nonce, Aad::empty(), &mut in_out)
        .map_err(|_| CryptoError::InvalidCiphertext)?;
    String::from_utf8(plaintext.to_vec()).map_err(|_| CryptoError::InvalidCiphertext)
}

pub fn secret_last4(plaintext: &str) -> String {
    let characters: Vec<char> = plaintext.chars().collect();
    let start = characters.len().saturating_sub(4);
    characters[start..].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; KEY_BYTES] = [9u8; KEY_BYTES];

    #[test]
    fn encrypts_with_version_prefix_and_unique_nonces() {
        let secret = "sk-test-secret-1234";
        let first = encrypt_secret(&KEY, secret).expect("encrypt secret");
        let second = encrypt_secret(&KEY, secret).expect("encrypt secret again");
        assert!(first.starts_with(CIPHERTEXT_PREFIX));
        assert!(second.starts_with(CIPHERTEXT_PREFIX));
        assert_ne!(first, second);
        assert_eq!(decrypt_secret(&KEY, &first).expect("decrypt"), secret);
        assert_eq!(decrypt_secret(&KEY, &second).expect("decrypt"), secret);
    }

    #[test]
    fn decryption_rejects_tampering_and_wrong_keys() {
        let token = encrypt_secret(&KEY, "sk-test-secret-1234").expect("encrypt secret");
        let encoded = token
            .strip_prefix(CIPHERTEXT_PREFIX)
            .expect("version prefix");
        let mut payload = STANDARD.decode(encoded).expect("decode payload");
        payload[NONCE_BYTES + 3] ^= 0x01;
        let tampered = format!("{CIPHERTEXT_PREFIX}{}", STANDARD.encode(payload));
        assert!(decrypt_secret(&KEY, &tampered).is_err());
        assert!(decrypt_secret(&[8u8; KEY_BYTES], &token).is_err());
        assert!(decrypt_secret(&KEY, "v2:payload").is_err());
        assert!(decrypt_secret(&KEY, "v1:not-base64").is_err());
    }

    #[test]
    fn last4_and_derivation_are_stable() {
        assert_eq!(secret_last4("sk-abcdef"), "cdef");
        assert_eq!(secret_last4("abc"), "abc");
        assert_eq!(secret_last4(""), "");
        assert_eq!(
            derive_key_from_jwt("jwt-secret-a"),
            derive_key_from_jwt("jwt-secret-a")
        );
        assert_ne!(
            derive_key_from_jwt("jwt-secret-a"),
            derive_key_from_jwt("jwt-secret-b")
        );

        for app_env in ["dev", "test"] {
            let config = Config::from_lookup(|name| match name {
                "DB_PRIMARY_URL" => Some("postgres://user:secret@127.0.0.1:1/mf".to_owned()),
                "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
                "APP_ENV" => Some(app_env.to_owned()),
                "AUTH_LOGIN_PRIVATE_KEY" => Some("c2VjcmV0".to_owned()),
                _ => None,
            })
            .expect("dev/test config");
            assert_eq!(
                channel_key_from_config(&config).expect("derived channel key"),
                derive_key_from_jwt("test-only-jwt-secret-0123456789abcdef")
            );
        }

        let explicit = STANDARD.encode([5u8; KEY_BYTES]);
        let config = Config::from_lookup(|name| match name {
            "DB_PRIMARY_URL" => Some("postgres://user:secret@127.0.0.1:1/mf".to_owned()),
            "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
            "APP_ENV" => Some("prod".to_owned()),
            "AUTH_LOGIN_PRIVATE_KEY" => Some("c2VjcmV0".to_owned()),
            "CHANNEL_SECRET_KEY" => Some(explicit.clone()),
            "SMTP_HOST" => Some("smtp.example.test".to_owned()),
            "SMTP_FROM" => Some("no-reply@example.test".to_owned()),
            _ => None,
        })
        .expect("prod config");
        assert_eq!(
            channel_key_from_config(&config).expect("explicit channel key"),
            [5u8; KEY_BYTES]
        );

        let config = Config::from_lookup(|name| match name {
            "DB_PRIMARY_URL" => Some("postgres://user:secret@127.0.0.1:1/mf".to_owned()),
            "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
            "APP_ENV" => Some("prod".to_owned()),
            "AUTH_LOGIN_PRIVATE_KEY" => Some("c2VjcmV0".to_owned()),
            "CHANNEL_SECRET_KEY" => Some(explicit.clone()),
            "SMTP_HOST" => Some("smtp.example.test".to_owned()),
            "SMTP_FROM" => Some("no-reply@example.test".to_owned()),
            _ => None,
        })
        .expect("prod config with virtual key");
        let virtual_key = virtual_key_key_from_config(&config);
        assert_eq!(virtual_key, virtual_key_key_from_config(&config));
        assert_ne!(
            virtual_key,
            channel_key_from_config(&config).expect("channel key")
        );
        assert_ne!(
            virtual_key,
            derive_key_from_jwt("test-only-jwt-secret-0123456789abcdef")
        );
        assert_ne!(
            virtual_key,
            virtual_key_key_from_config(
                &Config::from_lookup(|name| match name {
                    "DB_PRIMARY_URL" => Some("postgres://user:secret@127.0.0.1:1/mf".to_owned()),
                    "JWT_SECRET" => Some("other-jwt-secret-0123456789abcdef".to_owned()),
                    _ => None,
                })
                .expect("other config")
            )
        );
    }
}
