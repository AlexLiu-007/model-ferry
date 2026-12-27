//! RPM/TPM 滑动窗口限流（Redis Lua）。

use crate::api::error::ApiError;
use crate::config::GatewayConfig;
use crate::infra::redis::RedisHandle;
use crate::snapshot::VirtualKeyCfg;
use chrono::Utc;
use redis::Script;
use std::sync::Arc;

const WINDOW_MS: i64 = 60_000;

const SLIDING_WINDOW_LUA: &str = r#"
local now = tonumber(ARGV[1])
local window = tonumber(ARGV[2])
local limit = tonumber(ARGV[3])
local amount = tonumber(ARGV[4])
local member = ARGV[5]
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', now - window)
local entries = redis.call('ZRANGE', KEYS[1], 0, -1)
local total = 0
for _, entry in ipairs(entries) do
  local amt = string.match(entry, '^(%d+):')
  if amt then
    total = total + tonumber(amt)
  end
end
if total + amount > limit then
  return {0, total}
end
redis.call('ZADD', KEYS[1], now, member)
redis.call('PEXPIRE', KEYS[1], window)
return {1, total + amount}
"#;

pub struct RateLimitLimits {
    pub rpm: Option<i64>,
    pub tpm: Option<i64>,
}

impl RateLimitLimits {
    pub fn from_key(key: &VirtualKeyCfg) -> Self {
        Self {
            rpm: key.rpm_limit,
            tpm: key.tpm_limit,
        }
    }
}

/// 检查 RPM 与 TPM；返回 `Ok(())` 或 429/503 ApiError。
pub async fn check_rate_limits(
    redis: &Arc<RedisHandle>,
    config: &GatewayConfig,
    key: &VirtualKeyCfg,
    request_id: &str,
    estimated_tokens: i64,
) -> Result<(), ApiError> {
    let limits = RateLimitLimits::from_key(key);
    if limits.rpm.is_none() && limits.tpm.is_none() {
        return Ok(());
    }
    let now_ms = Utc::now().timestamp_millis();
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            tracing::warn!(error = %err, "redis unavailable for rate limit");
            if config.strict_mode {
                return Err(ApiError::unavailable(
                    "billing_unavailable",
                    "Rate limiter backend is unavailable.",
                ));
            }
            return Ok(());
        }
    };
    let script = Script::new(SLIDING_WINDOW_LUA);
    if let Some(limit) = limits.rpm {
        let key_name = format!("mf-rl:{}:rpm", key.id);
        let member = format!("1:{request_id}");
        match script
            .key(&key_name)
            .arg(now_ms)
            .arg(WINDOW_MS)
            .arg(limit)
            .arg(1)
            .arg(&member)
            .invoke_async::<Vec<i64>>(&mut conn)
            .await
        {
            Ok(result) if result.first().copied() == Some(1) => {}
            Ok(_) => {
                return Err(ApiError::rate_limit(
                    "rate_limit_exceeded",
                    "You exceeded your current requests-per-minute limit.",
                ))
            }
            Err(err) => {
                tracing::warn!(error = %err, "redis error during rpm check");
                redis.invalidate().await;
                if config.strict_mode {
                    return Err(ApiError::unavailable(
                        "billing_unavailable",
                        "Rate limiter backend is unavailable.",
                    ));
                }
            }
        }
    }
    if let Some(limit) = limits.tpm {
        let key_name = format!("mf-rl:{}:tpm", key.id);
        let member = format!("{estimated_tokens}:{request_id}");
        match script
            .key(&key_name)
            .arg(now_ms)
            .arg(WINDOW_MS)
            .arg(limit)
            .arg(estimated_tokens)
            .arg(&member)
            .invoke_async::<Vec<i64>>(&mut conn)
            .await
        {
            Ok(result) if result.first().copied() == Some(1) => {}
            Ok(_) => {
                return Err(ApiError::rate_limit(
                    "rate_limit_exceeded",
                    "You exceeded your current tokens-per-minute limit.",
                ))
            }
            Err(err) => {
                tracing::warn!(error = %err, "redis error during tpm check");
                redis.invalidate().await;
                if config.strict_mode {
                    return Err(ApiError::unavailable(
                        "billing_unavailable",
                        "Rate limiter backend is unavailable.",
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 纯逻辑复现 Lua 滑动窗口（单元测试，不依赖 Redis）。
    fn evaluate(entries: &mut Vec<(i64, i64)>, now: i64, limit: i64, amount: i64) -> bool {
        entries.retain(|(ts, _)| *ts > now - WINDOW_MS);
        let total: i64 = entries.iter().map(|(_, amt)| *amt).sum();
        if total + amount > limit {
            return false;
        }
        entries.push((now, amount));
        true
    }

    #[test]
    fn sliding_window_expires_old_entries() {
        let mut entries = vec![(0, 100)];
        assert!(
            !evaluate(&mut entries, 30_000, 150, 60),
            "old entry still counted"
        );
        assert!(evaluate(&mut entries, 60_001, 150, 60), "window passed");
        assert_eq!(entries.iter().map(|(_, amt)| *amt).sum::<i64>(), 60);
    }

    #[test]
    fn sliding_window_enforces_limit() {
        let mut entries = Vec::new();
        assert!(evaluate(&mut entries, 1_000, 2, 1));
        assert!(evaluate(&mut entries, 1_001, 2, 1));
        assert!(!evaluate(&mut entries, 1_002, 2, 1));
    }

    #[test]
    fn lua_script_mentions_expected_window_key_ops() {
        assert!(SLIDING_WINDOW_LUA.contains("ZREMRANGEBYSCORE"));
        assert!(SLIDING_WINDOW_LUA.contains("ZADD"));
        assert!(SLIDING_WINDOW_LUA.contains("PEXPIRE"));
    }
}
