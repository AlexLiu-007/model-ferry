use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::Rng;
use thiserror::Error;

pub const DUMMY_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$K05rWv+A8tdKJAN+xy968Q$wGKcZPqXZy87W6FEpSIGv64M8gaJXUzCPSFiFOHnaA0";
pub const MAX_PASSWORD_BYTES: usize = 1024;
const TEMP_PASSWORD_LENGTH: usize = 16;
const TEMP_PASSWORD_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";

fn temporary_password_length() -> usize {
    std::env::var("TEMPORARY_PASSWORD_LENGTH")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| (8..=64).contains(value))
        .unwrap_or(TEMP_PASSWORD_LENGTH)
}

/// 生成管理员/租户管理员重置密码时使用的一次性临时密码（满足至少 8 位长度要求）。
pub fn generate_temporary_password() -> String {
    let mut rng = rand::thread_rng();
    let length = temporary_password_length();
    let mut password = String::with_capacity(length);
    for _ in 0..length {
        let index = rng.gen_range(0..TEMP_PASSWORD_ALPHABET.len());
        password.push(TEMP_PASSWORD_ALPHABET[index] as char);
    }
    password
}

#[derive(Debug, Error)]
#[error("password hashing failed: {0}")]
pub struct PasswordError(#[from] argon2::password_hash::Error);

pub fn password_is_valid(password: &str) -> bool {
    !password.is_empty() && password.len() <= MAX_PASSWORD_BYTES
}

pub fn hash_password(password: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default());
    let hash = argon2.hash_password(password.as_bytes(), &salt)?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, encoded_hash: &str) -> Result<bool, PasswordError> {
    let parsed = PasswordHash::new(encoded_hash)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_hashes_and_verifies_passwords() {
        let password = "Admin#2026Test";
        let hash = hash_password(password).expect("hash password");
        assert!(hash.starts_with("$argon2id$v=19$"));
        assert_ne!(hash, password);
        assert!(verify_password(password, &hash).expect("verify password"));
        assert!(!verify_password("Wrong#Password1", &hash).expect("reject wrong password"));
        assert!(
            verify_password("model-ferry-dummy-password", DUMMY_PASSWORD_HASH)
                .expect("verify dummy password")
        );
        assert!(password_is_valid(password));
        assert!(!password_is_valid(""));
        assert!(!password_is_valid(&"x".repeat(MAX_PASSWORD_BYTES + 1)));
    }

    #[test]
    fn temporary_password_is_random_and_valid() {
        let first = generate_temporary_password();
        let second = generate_temporary_password();
        assert_eq!(first.len(), TEMP_PASSWORD_LENGTH);
        assert_ne!(first, second);
        assert!(password_is_valid(&first));
        assert!(first.chars().all(|ch| ch.is_ascii_alphanumeric()));
    }
}
