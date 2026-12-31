//! 请求 ID 格式：`mf-` + 7 位小写字母/数字 + `-` + 6 位小写字母/数字
//! （36^13 ≈ 1.7e20 组合，示例 `mf-abc1234-d5e6f7`）。
//!
//! 生成使用随机候选值；调用方需通过 Redis/数据库做冲突检查与重试，
//! 以保证实际分配的请求 ID 不重复。

use rand::Rng;

pub const REQUEST_ID_PREFIX: &str = "mf-";
pub const REQUEST_ID_FIRST_LENGTH: usize = 7;
pub const REQUEST_ID_SECOND_LENGTH: usize = 6;
pub const REQUEST_ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
/// Redis 中去重保留的键前缀；后端 API 永久保留，网关保留 7 天并由 usage_requests 唯一约束兜底。
pub const REDIS_KEY_PREFIX: &str = "mf:request-id:";
/// 网关临时预占 TTL（秒）：覆盖 Redis 流/worker 落库延迟；历史冲突由 usage_requests 校验。
pub const GATEWAY_RESERVATION_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// 生成一个符合格式的随机请求 ID 候选值（不保证全局唯一，需调用方检查冲突）。
pub fn generate_candidate() -> String {
    let mut rng = rand::thread_rng();
    let mut id = String::with_capacity(
        REQUEST_ID_PREFIX.len() + REQUEST_ID_FIRST_LENGTH + 1 + REQUEST_ID_SECOND_LENGTH,
    );
    id.push_str(REQUEST_ID_PREFIX);
    for _ in 0..REQUEST_ID_FIRST_LENGTH {
        let index = rng.gen_range(0..REQUEST_ID_ALPHABET.len());
        id.push(REQUEST_ID_ALPHABET[index] as char);
    }
    id.push('-');
    for _ in 0..REQUEST_ID_SECOND_LENGTH {
        let index = rng.gen_range(0..REQUEST_ID_ALPHABET.len());
        id.push(REQUEST_ID_ALPHABET[index] as char);
    }
    id
}

fn is_lower_alnum(segment: &str) -> bool {
    segment
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

/// 判断是否为本系统请求 ID 格式：`mf-[a-z0-9]{7}-[a-z0-9]{6}`。
pub fn is_valid(value: &str) -> bool {
    let Some(suffix) = value.strip_prefix(REQUEST_ID_PREFIX) else {
        return false;
    };
    let mut parts = suffix.split('-');
    let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    first.len() == REQUEST_ID_FIRST_LENGTH
        && second.len() == REQUEST_ID_SECOND_LENGTH
        && is_lower_alnum(first)
        && is_lower_alnum(second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn candidate_matches_prefix_segments_and_charset() {
        for _ in 0..256 {
            let id = generate_candidate();
            assert!(id.starts_with(REQUEST_ID_PREFIX));
            assert_eq!(
                id.len(),
                REQUEST_ID_PREFIX.len() + REQUEST_ID_FIRST_LENGTH + 1 + REQUEST_ID_SECOND_LENGTH
            );
            assert!(is_valid(&id), "invalid generated id: {id}");
        }
    }

    #[test]
    fn validation_rejects_legacy_and_malformed_formats() {
        assert!(!is_valid("1bb9e83f-8f13-4fb2-bbf1-c014d4f41a66"));
        assert!(!is_valid("MF-TEST01"));
        assert!(!is_valid("MF-ABC123-d4e5f6"));
        assert!(!is_valid("mf-abc123-d4e5f6"));
        assert!(!is_valid("mf-abc1234-d4e5f"));
        assert!(!is_valid("mf-abc1234-d4e5f6x"));
        assert!(!is_valid("mf-ABC1234-d4e5f6"));
        assert!(!is_valid("mf-abc1234-D4E5F6"));
        assert!(!is_valid("mf-abc1234_d4e5f6"));
        assert!(!is_valid("mf--d4e5f6"));
        assert!(is_valid("mf-abc1234-d4e5f6"));
        assert!(is_valid("mf-0000000-000000"));
        assert!(is_valid("mf-zzzzzzz-zzzzzz"));
    }

    #[test]
    fn candidates_are_randomized() {
        let ids: HashSet<String> = (0..256).map(|_| generate_candidate()).collect();
        assert!(ids.len() > 240);
    }
}
