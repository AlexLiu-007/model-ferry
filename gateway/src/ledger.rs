//! Redis 热账本：Lua 原子 reserve / commit / refund + PG 钱包冷启动。
//!
//! 键语义（ADR-007 §8.4 / REQ-037 D3）：
//! - `mf-bal:{tenant}`    可用额 micro = balance + credit_limit - frozen
//! - `mf-frozen:{tenant}` 冻结额 micro
//! - `mf-rsv:{request_id}` hash {tenant_id, amount, mode, expires_at, created_at}，TTL 900s（仅作记录/清理）
//!
//! 热键语义：
//! - reserve：热键缺失时从 PG `wallets` 冷启动（`SET NX`）；`bal -= R, frozen += R`；写 `mf-rsv`。
//! - commit/refund：**不依赖 `mf-rsv` 是否存在**，由调用方传入本请求持有的预留额 R 与实际额 A。
//!   热键仍存在：commit `bal += R - A, frozen -= R`；refund `bal += R, frozen -= R`（frozen clamp ≥ 0）。
//!   热键已过期（`mf-bal` 缺失）：先按冷启动值初始化，但冷启动值已扣除在途预留（`avail - R, frozen + R`），
//!   因此 run 同样的 `+R`/`-R` 公式后等价于：commit `bal = available - A, frozen = frozen`；
//!   refund `bal = available, frozen = frozen`，不会重复加回 R（BUG-058/BUG-059 修复）。
//!   无论 rsv 是否存在，结算/退款后都会尝试清理 `mf-rsv`。
//!
//! 默认 `GATEWAY_HOT_KEY_TTL_SECONDS=300`（覆盖默认上游超时 120s + 余量）；
//! 即使运维/测试把热键或 `mf-rsv` TTL 缩短为 1s，结算/退款数值仍正确。

use crate::config::GatewayConfig;
use crate::error::ApiError;
use crate::redis_client::RedisHandle;
use axum::http::StatusCode;
use chrono::Utc;
use redis::Script;
use sqlx::PgPool;

const RESERVE_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local amount = tonumber(ARGV[3])
local tenant_id = ARGV[4]
local rsv_ttl = tonumber(ARGV[5])
local hot_ttl = tonumber(ARGV[6])
local now_ms = tonumber(ARGV[7])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
if redis.call('EXISTS', rsv_key) == 1 then
  return {2, tonumber(redis.call('GET', bal_key) or '0')}
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if bal < 0 or (amount > 0 and bal < amount) then
  return {0, bal}
end
if amount > 0 then
  bal = bal - amount
  frozen = frozen + amount
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  redis.call('HSET', rsv_key, 'tenant_id', tenant_id, 'amount', amount, 'mode', 'strict', 'expires_at', now_ms + rsv_ttl * 1000, 'created_at', now_ms)
  redis.call('EXPIRE', rsv_key, rsv_ttl)
else
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
end
return {1, bal}
"#;

const PRECHECK_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local hot_ttl = tonumber(ARGV[3])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
return tonumber(redis.call('GET', bal_key) or '0')
"#;

const COMMIT_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local actual = tonumber(ARGV[4])
local hot_ttl = tonumber(ARGV[5])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
bal = bal + reserve - actual
frozen = frozen - reserve
if frozen < 0 then frozen = 0 end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
local had_rsv = 0
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
  had_rsv = 1
end
return {1, bal, frozen, had_rsv}
"#;

const REFUND_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local hot_ttl = tonumber(ARGV[4])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
bal = bal + reserve
frozen = frozen - reserve
if frozen < 0 then frozen = 0 end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
local had_rsv = 0
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
  had_rsv = 1
end
return {1, bal, frozen, had_rsv}
"#;

#[derive(Debug, Clone)]
pub struct LedgerContext {
    pub strict: bool,
    pub reserve_ttl_secs: u64,
    pub hot_ttl_secs: u64,
    pub node: String,
}

impl LedgerContext {
    pub fn from_config(config: &GatewayConfig) -> Self {
        Self {
            strict: config.strict_mode,
            reserve_ttl_secs: config.reserve_ttl_secs,
            hot_ttl_secs: config.hot_key_ttl_secs,
            node: config.node_id.clone(),
        }
    }

    pub fn mode(&self) -> &'static str {
        if self.strict {
            "strict"
        } else {
            "soft"
        }
    }
}

pub fn bal_key(tenant_id: &str) -> String {
    format!("mf-bal:{tenant_id}")
}

pub fn frozen_key(tenant_id: &str) -> String {
    format!("mf-frozen:{tenant_id}")
}

pub fn rsv_key(request_id: &str) -> String {
    format!("mf-rsv:{request_id}")
}

fn internal_unavailable(message: &str) -> ApiError {
    ApiError::unavailable("billing_unavailable", message)
}

/// 结算/退款冷启动时的初始值调整：把「在途预留 R」预置到冷启动值中，
/// 使 Lua 中统一执行 `bal += R - A` / `bal += R` 时等价于从 PG 可用额直接扣 A / 保持不变。
fn adjusted_settlement_init(
    base_available: i64,
    base_frozen: i64,
    reserve_micro: i64,
) -> (i64, i64) {
    let reserve = reserve_micro.max(0);
    (
        base_available.saturating_sub(reserve),
        base_frozen.max(0).saturating_add(reserve),
    )
}

/// 热键缺失时从 PG wallets 冷启动读取 `(available, frozen, hot_exists)`；
/// `hot_exists=true` 时前两项为占位 0（Lua 不会覆盖已存在的热键）。
async fn cold_start_values(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    tenant_id: &str,
) -> Result<(i64, i64, bool), String> {
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    let exists: i64 = match redis::cmd("EXISTS")
        .arg(bal_key(tenant_id))
        .query_async(&mut conn)
        .await
    {
        Ok(exists) => exists,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    if exists == 1 {
        return Ok((0, 0, true));
    }
    let Some(pool) = db else {
        return Err("wallet cold start requires DATABASE_URL".to_owned());
    };
    let row: Option<(i64, i64, i64)> = sqlx::query_as(
        "SELECT balance, frozen, credit_limit FROM wallets WHERE tenant_id = $1::uuid",
    )
    .bind(tenant_id)
    .fetch_optional(pool)
    .await
    .map_err(|err| err.to_string())?;
    let (balance, frozen, credit_limit) = row.unwrap_or((0, 0, 0));
    let available = balance.saturating_add(credit_limit).saturating_sub(frozen);
    Ok((available, frozen.max(0), false))
}

/// 确保热键存在（用于 soft 预检），返回当前可用额。
pub async fn ensure_hot_keys(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
) -> Result<i64, ApiError> {
    let (init_avail, init_frozen, _) =
        cold_start_values(redis, db, tenant_id)
            .await
            .map_err(|err| {
                tracing::warn!(error = %err, "redis ledger cold start failed");
                internal_unavailable("Billing ledger is unavailable.")
            })?;
    let mut conn = redis.connection().await.map_err(|err| {
        tracing::warn!(error = %err, "redis connection failed");
        internal_unavailable("Billing ledger is unavailable.")
    })?;
    Script::new(PRECHECK_LUA)
        .key(bal_key(tenant_id))
        .key(frozen_key(tenant_id))
        .arg(init_avail)
        .arg(init_frozen)
        .arg(ledger.hot_ttl_secs)
        .invoke_async::<i64>(&mut conn)
        .await
        .map_err(|err| {
            tracing::warn!(error = %err, "redis ledger precheck failed");
            internal_unavailable("Billing ledger is unavailable.")
        })
}

pub fn quota_exhausted() -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "quota_exhausted",
        "Insufficient quota.",
    )
    .with_type("insufficient_quota")
}

/// 预留：成功返回 Ok(())；余额不足 429 quota_exhausted；Redis/PG 不可用 strict → 503。
pub async fn reserve(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    amount: i64,
) -> Result<(), ApiError> {
    let amount = amount.max(0);
    if !ledger.strict {
        match ensure_hot_keys(redis, db, ledger, tenant_id).await {
            Ok(available) => {
                if available <= 0 {
                    return Err(quota_exhausted());
                }
                return Ok(());
            }
            Err(err) => {
                tracing::warn!(error = %err, "soft mode ledger unavailable; continuing");
                return Ok(());
            }
        }
    }
    let (init_avail, init_frozen, _) = match cold_start_values(redis, db, tenant_id).await {
        Ok(values) => values,
        Err(err) => {
            tracing::warn!(error = %err, "redis ledger cold start failed");
            return Err(internal_unavailable("Billing ledger is unavailable."));
        }
    };
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            tracing::warn!(error = %err, "redis connection failed");
            return Err(internal_unavailable("Billing ledger is unavailable."));
        }
    };
    let now_ms = Utc::now().timestamp_millis();
    let result: Vec<i64> = match Script::new(RESERVE_LUA)
        .key(bal_key(tenant_id))
        .key(frozen_key(tenant_id))
        .key(rsv_key(request_id))
        .arg(init_avail)
        .arg(init_frozen)
        .arg(amount)
        .arg(tenant_id)
        .arg(ledger.reserve_ttl_secs)
        .arg(ledger.hot_ttl_secs)
        .arg(now_ms)
        .invoke_async(&mut conn)
        .await
    {
        Ok(result) => result,
        Err(err) => {
            redis.invalidate().await;
            tracing::warn!(error = %err, "redis reserve failed");
            return Err(internal_unavailable("Billing ledger is unavailable."));
        }
    };
    match result.first().copied() {
        Some(1) | Some(2) => Ok(()),
        Some(0) => Err(quota_exhausted()),
        _ => Err(internal_unavailable("Billing ledger is unavailable.")),
    }
}

#[derive(Debug, Clone)]
pub struct CommitResult {
    pub balance_after: i64,
    pub frozen_after: i64,
    pub overdraft: bool,
}

/// 提交：按实际金额扣费并释放冻结。调用方必须传入本请求持有的预留额 `reserve_micro`（R），
/// 不依赖 `mf-rsv` 是否存在（BUG-058/BUG-059）。失败返回 Err 由调用方决定是否影响响应。
#[allow(clippy::too_many_arguments)]
pub async fn commit(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    reserve_micro: i64,
    actual_micro: i64,
) -> Result<CommitResult, String> {
    let reserve = reserve_micro.max(0);
    let actual = actual_micro.max(0);
    let (base_avail, base_frozen, hot_exists) = cold_start_values(redis, db, tenant_id).await?;
    let (init_avail, init_frozen) = if hot_exists {
        (0, 0)
    } else {
        adjusted_settlement_init(base_avail, base_frozen, reserve)
    };
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    let result: Vec<i64> = match Script::new(COMMIT_LUA)
        .key(bal_key(tenant_id))
        .key(frozen_key(tenant_id))
        .key(rsv_key(request_id))
        .arg(init_avail)
        .arg(init_frozen)
        .arg(reserve)
        .arg(actual)
        .arg(ledger.hot_ttl_secs)
        .invoke_async(&mut conn)
        .await
    {
        Ok(result) => result,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    let balance_after = result.get(1).copied().unwrap_or(0);
    let frozen_after = result.get(2).copied().unwrap_or(0);
    Ok(CommitResult {
        balance_after,
        frozen_after,
        overdraft: balance_after < 0,
    })
}

/// 退款：释放冻结，不扣费。调用方必须传入预留额 `reserve_micro`（R）；不依赖 `mf-rsv` 存在。
pub async fn refund(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    reserve_micro: i64,
) -> Result<(), String> {
    let reserve = reserve_micro.max(0);
    let (base_avail, base_frozen, hot_exists) = cold_start_values(redis, db, tenant_id).await?;
    let (init_avail, init_frozen) = if hot_exists {
        (0, 0)
    } else {
        adjusted_settlement_init(base_avail, base_frozen, reserve)
    };
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    match Script::new(REFUND_LUA)
        .key(bal_key(tenant_id))
        .key(frozen_key(tenant_id))
        .key(rsv_key(request_id))
        .arg(init_avail)
        .arg(init_frozen)
        .arg(reserve)
        .arg(ledger.hot_ttl_secs)
        .invoke_async::<Vec<i64>>(&mut conn)
        .await
    {
        Ok(_) => Ok(()),
        Err(err) => {
            redis.invalidate().await;
            Err(err.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settlement_init_offsets_inflight_reservation_on_cold_start() {
        // commit: hot keys expired → init = (avail - R, frozen + R)，再 +R-A / -R 后 = (avail - A, frozen)
        let (init_avail, init_frozen) = adjusted_settlement_init(100_000_000, 0, 4_682);
        assert_eq!(init_avail, 99_995_318);
        assert_eq!(init_frozen, 4_682);
        assert_eq!(init_avail + 4_682 - 45_900, 99_954_100);
        assert_eq!(init_frozen - 4_682, 0);
        // refund: init +R / -R 后 = (avail, frozen)，不会凭空多记 R
        let (init_avail, init_frozen) = adjusted_settlement_init(10_000_000, 0, 2_050);
        assert_eq!(init_avail + 2_050, 10_000_000);
        assert_eq!(init_frozen - 2_050, 0);
    }

    #[test]
    fn settlement_init_preserves_base_frozen() {
        let (init_avail, init_frozen) = adjusted_settlement_init(500, 300, 100);
        assert_eq!(init_avail, 400);
        assert_eq!(init_frozen, 400);
        assert_eq!((init_avail + 100, init_frozen - 100), (500, 300));
    }
}
