//! Redis 热账本：Lua 原子 reserve / commit / refund + PG 钱包冷启动。
//!
//! 键语义（ADR-007 §8.4 / REQ-037 D3）：
//! - `mf-bal:{tenant}`    可用额 micro = balance + credit_limit - frozen
//! - `mf-frozen:{tenant}` 冻结额 micro
//! - `mf-rsv:{request_id}` hash {tenant_id, amount, mode, expires_at, created_at}，TTL 900s
//!
//! reserve: bal -= R, frozen += R；commit: bal += R - A, frozen -= R；refund: bal += R, frozen -= R。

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
local actual = tonumber(ARGV[3])
local hot_ttl = tonumber(ARGV[4])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
local rsv_amount = 0
local had_rsv = 0
if redis.call('EXISTS', rsv_key) == 1 then
  rsv_amount = tonumber(redis.call('HGET', rsv_key, 'amount') or '0')
  redis.call('DEL', rsv_key)
  had_rsv = 1
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
bal = bal + rsv_amount - actual
frozen = frozen - rsv_amount
if frozen < 0 then frozen = 0 end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
return {1, bal, frozen, rsv_amount, had_rsv}
"#;

const REFUND_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local hot_ttl = tonumber(ARGV[3])
if redis.call('EXISTS', bal_key) == 0 then
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
end
local rsv_amount = 0
local had_rsv = 0
if redis.call('EXISTS', rsv_key) == 1 then
  rsv_amount = tonumber(redis.call('HGET', rsv_key, 'amount') or '0')
  redis.call('DEL', rsv_key)
  had_rsv = 1
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
bal = bal + rsv_amount
frozen = frozen - rsv_amount
if frozen < 0 then frozen = 0 end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
return {1, bal, frozen, rsv_amount, had_rsv}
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

/// 热键缺失时从 PG wallets 冷启动读取 (available, frozen)。
async fn cold_start_values(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    tenant_id: &str,
) -> Result<(i64, i64), String> {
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
        return Ok((0, 0));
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
    Ok((available, frozen.max(0)))
}

/// 确保热键存在（用于 soft 预检）。
pub async fn ensure_hot_keys(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
) -> Result<i64, ApiError> {
    let (init_avail, init_frozen) =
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
    let (init_avail, init_frozen) = match cold_start_values(redis, db, tenant_id).await {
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

/// 提交：按实际金额扣费并释放冻结。失败在 strict 下返回 Err（调用方决定是否影响响应）。
pub async fn commit(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    actual_micro: i64,
) -> Result<CommitResult, String> {
    let actual = actual_micro.max(0);
    let (init_avail, init_frozen) = cold_start_values(redis, db, tenant_id).await?;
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

/// 退款：释放冻结，不扣费。
pub async fn refund(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
) -> Result<(), String> {
    let (init_avail, init_frozen) = cold_start_values(redis, db, tenant_id).await?;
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
