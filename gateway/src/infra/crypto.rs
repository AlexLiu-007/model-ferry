//! 渠道密钥解密（与 `backend/src/modules/channels/crypto.rs` 的 AES-256-GCM `v1:` 格式一致）。
//! 仅用于上游请求头；明文不落日志/事件/错误摘要。

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use thiserror::Error;

pub const NONCE_BYTES: usize = 12;
pub const CIPHERTEXT_PREFIX: &str = "v1:";
const TAG_BYTES: usize = 16;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("invalid channel secret key")]
    InvalidKey,
    #[error("invalid secret ciphertext")]
    InvalidCiphertext,
}

pub fn decrypt_secret(key: &[u8; 32], token: &str) -> Result<String, CryptoError> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use ring::aead::LessSafeKey;
    use ring::rand::{SecureRandom, SystemRandom};

    fn encrypt(key: &[u8; 32], plaintext: &str) -> String {
        let unbound = UnboundKey::new(&AES_256_GCM, key).expect("key");
        let key = LessSafeKey::new(unbound);
        let mut nonce_bytes = [0u8; NONCE_BYTES];
        SystemRandom::new().fill(&mut nonce_bytes).expect("nonce");
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut out = plaintext.as_bytes().to_vec();
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut out)
            .expect("seal");
        let mut payload = nonce_bytes.to_vec();
        payload.extend_from_slice(&out);
        format!("{CIPHERTEXT_PREFIX}{}", STANDARD.encode(payload))
    }

    #[test]
    fn decrypts_v1_ciphertext_and_rejects_wrong_key() {
        let key = [7u8; 32];
        let token = encrypt(&key, "sk-upstream-secret");
        assert_eq!(decrypt_secret(&key, &token).unwrap(), "sk-upstream-secret");
        assert!(decrypt_secret(&[8u8; 32], &token).is_err());
        assert!(decrypt_secret(&key, "v2:abc").is_err());
    }
}
