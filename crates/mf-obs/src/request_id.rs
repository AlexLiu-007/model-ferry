//! 请求 ID 格式：`MF-` + 6 位大写字母/数字（36^6 ≈ 21.7 亿组合）。
//!
//! 生成使用随机候选值；调用方需通过 Redis/数据库做冲突检查与重试，
//! 以保证实际分配的请求 ID 不重复。

use rand::Rng;

pub const REQUEST_ID_PREFIX: &str = "MF-";
pub const REQUEST_ID_LENGTH: usize = 6;
pub const REQUEST_ID_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
/// Redis 中去重保留的键前缀；后端 API 永久保留，网关保留 7 天并由 usage_requests 唯一约束兜底。
pub const REDIS_KEY_PREFIX: &str = "mf:request-id:";
/// 网关临时预占 TTL（秒）：覆盖 Redis 流/worker 落库延迟；历史冲突由 usage_requests 校验。
pub const GATEWAY_RESERVATION_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// 生成一个符合格式的随机请求 ID 候选值（不保证全局唯一，需调用方检查冲突）。
pub fn generate_candidate() -> String {
    let mut rng = rand::thread_rng();
    let mut id = String::with_capacity(REQUEST_ID_PREFIX.len() + REQUEST_ID_LENGTH);
    id.push_str(REQUEST_ID_PREFIX);
    for _ in 0..REQUEST_ID_LENGTH {
        let index = rng.gen_range(0..REQUEST_ID_ALPHABET.len());
        id.push(REQUEST_ID_ALPHABET[index] as char);
    }
    id
}

/// 判断是否为本系统请求 ID 格式：`MF-[A-Z0-9]{6}`。
pub fn is_valid(value: &str) -> bool {
    let Some(suffix) = value.strip_prefix(REQUEST_ID_PREFIX) else {
        return false;
    };
    suffix.len() == REQUEST_ID_LENGTH
        && suffix
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn candidate_matches_prefix_and_charset() {
        for _ in 0..256 {
            let id = generate_candidate();
            assert!(id.starts_with(REQUEST_ID_PREFIX));
            assert_eq!(id.len(), REQUEST_ID_PREFIX.len() + REQUEST_ID_LENGTH);
            assert!(is_valid(&id), "invalid generated id: {id}");
        }
    }

    #[test]
    fn validation_rejects_uuid_and_legacy_formats() {
        assert!(!is_valid("1bb9e83f-8f13-4fb2-bbf1-c014d4f41a66"));
        assert!(!is_valid("MF-abc123"));
        assert!(!is_valid("MF-ABC12"));
        assert!(!is_valid("MF-ABC1234"));
        assert!(!is_valid("MF-ABC12-"));
        assert!(!is_valid("XX-ABC123"));
        assert!(is_valid("MF-ABC123"));
        assert!(is_valid("MF-000000"));
        assert!(is_valid("MF-ZZZZZZ"));
    }

    #[test]
    fn candidates_are_randomized() {
        let ids: HashSet<String> = (0..256).map(|_| generate_candidate()).collect();
        assert!(ids.len() > 240);
    }
}
