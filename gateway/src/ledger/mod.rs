//! Redis 热账本：Lua 原子 reserve / commit / refund + 热键代际（generation）+ PG 钱包冷启动。
//!
//! 键语义（ADR-007 §8.4 / REQ-037 D3）：
//! - `mf-bal:{tenant}`     可用额 micro = balance + credit_limit - frozen
//! - `mf-frozen:{tenant}`  冻结额 micro
//! - `mf-rsv:{request_id}` hash {tenant_id, amount, mode, gen, expires_at, created_at}，TTL 900s（仅作记录/清理）
//! - `mf-gen:{tenant}`     当前热账本代际（字符串，TTL 与热键一致并随操作刷新）
//! - `mf-gen-seq:{tenant}` 代际序列（INCR，无 TTL）
//!
//! 结算正确性（BUG-058/059/062/063）：
//! - `reserve` 返回 `LedgerReservation { generation, amount_micro }`（请求内持有）。
//! - `commit`/`refund` 使用代际判定，不依赖 `mf-rsv` 是否存在：
//!   * 热键缺失 → 冷启动 base（新 gen）：commit `bal = base_avail - A, frozen = base_frozen`；
//!     refund `bal = base_avail, frozen = base_frozen`（绝不 +R/-R）；
//!   * 热键存在且当前 gen == 请求 gen → 该 R 仍在当前热账本中：
//!     commit `bal += R - A, frozen = max(frozen - R, 0)`；refund `bal += R, frozen = max(frozen - R, 0)`；
//!   * 热键存在但 gen 不匹配（旧预留已随旧代际丢失/被其他请求重建）：
//!     commit `bal -= A, frozen 不变`；refund 对 bal/frozen 无操作；
//!   * 统一刷新热键/gen TTL，清理 `mf-rsv`。
//! - soft 模式不做预留（`amount_micro = 0`，无 rsv），commit 仅 `bal -= A`（BUG-062）。
//!
//! 默认 `GATEWAY_HOT_KEY_TTL_SECONDS=300`（覆盖默认上游超时 120s + 余量）；
//! 即使热键或 `mf-rsv` TTL 被缩短为 1s，结算/退款数值仍正确。

use crate::api::error::ApiError;
use crate::config::GatewayConfig;
use crate::infra::redis::{redis_command_timeout, RedisHandle};
use axum::http::StatusCode;
use chrono::Utc;
use redis::Script;
use sqlx::PgPool;

/// 冷启动初始化热键的默认 TTL（秒）；后续 Lua 调用会按实际配置的
/// `LedgerContext::hot_ttl_secs` 刷新，因此这里只需要短时覆盖初始化窗口。
const DEFAULT_HOT_TTL_INIT_SECS: u64 = 300;

const RESERVE_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local amount = tonumber(ARGV[3])
local tenant_id = ARGV[4]
local rsv_ttl = tonumber(ARGV[5])
local hot_ttl = tonumber(ARGV[6])
local now_ms = tonumber(ARGV[7])

local gen
if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  gen = tostring(seq)
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
else
  if redis.call('EXISTS', frozen_key) == 0 then
    redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
  end
  local current = redis.call('GET', gen_key)
  if not current then
    local seq = redis.call('INCR', gen_seq_key)
    gen = tostring(seq)
    redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  else
    gen = current
    redis.call('EXPIRE', gen_key, hot_ttl)
  end
  redis.call('EXPIRE', bal_key, hot_ttl)
  redis.call('EXPIRE', frozen_key, hot_ttl)
end

if redis.call('EXISTS', rsv_key) == 1 then
  return {2, tonumber(redis.call('GET', bal_key) or '0'), gen}
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if bal < 0 or (amount > 0 and bal < amount) then
  return {0, bal, gen}
end
if amount > 0 then
  bal = bal - amount
  frozen = frozen + amount
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  redis.call('HSET', rsv_key, 'tenant_id', tenant_id, 'amount', amount, 'mode', 'strict', 'gen', gen, 'expires_at', now_ms + rsv_ttl * 1000, 'created_at', now_ms)
  redis.call('EXPIRE', rsv_key, rsv_ttl)
else
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
end
return {1, bal, gen}
"#;

const PRECHECK_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local gen_key = KEYS[3]
local gen_seq_key = KEYS[4]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local hot_ttl = tonumber(ARGV[3])
if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  redis.call('SET', gen_key, tostring(seq), 'EX', hot_ttl)
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
else
  redis.call('EXPIRE', bal_key, hot_ttl)
  if redis.call('EXISTS', gen_key) == 0 then
    local seq = redis.call('INCR', gen_seq_key)
    redis.call('SET', gen_key, tostring(seq), 'EX', hot_ttl)
  else
    redis.call('EXPIRE', gen_key, hot_ttl)
  end
end
if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
else
  redis.call('EXPIRE', frozen_key, hot_ttl)
end
return tonumber(redis.call('GET', bal_key) or '0')
"#;

const COMMIT_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local actual = tonumber(ARGV[4])
local receipt_gen = ARGV[5]
local hot_ttl = tonumber(ARGV[6])

if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  local gen = tostring(seq)
  local bal = init_avail - actual
  local frozen = init_frozen
  if frozen < 0 then frozen = 0 end
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  if redis.call('EXISTS', rsv_key) == 1 then
    redis.call('DEL', rsv_key)
  end
  return {bal, frozen, gen}
end

if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, 0, 'EX', hot_ttl)
end
local current_gen = redis.call('GET', gen_key)
if not current_gen then
  local seq = redis.call('INCR', gen_seq_key)
  current_gen = tostring(seq)
  redis.call('SET', gen_key, current_gen, 'EX', hot_ttl)
else
  redis.call('EXPIRE', gen_key, hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if current_gen == receipt_gen then
  bal = bal + reserve - actual
  frozen = frozen - reserve
  if frozen < 0 then frozen = 0 end
else
  bal = bal - actual
end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
end
return {bal, frozen, current_gen}
"#;

const REFUND_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local receipt_gen = ARGV[4]
local hot_ttl = tonumber(ARGV[5])

if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  local gen = tostring(seq)
  local bal = init_avail
  local frozen = init_frozen
  if frozen < 0 then frozen = 0 end
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  if redis.call('EXISTS', rsv_key) == 1 then
    redis.call('DEL', rsv_key)
  end
  return {bal, frozen, gen}
end

if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, 0, 'EX', hot_ttl)
end
local current_gen = redis.call('GET', gen_key)
if not current_gen then
  local seq = redis.call('INCR', gen_seq_key)
  current_gen = tostring(seq)
  redis.call('SET', gen_key, current_gen, 'EX', hot_ttl)
else
  redis.call('EXPIRE', gen_key, hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if current_gen == receipt_gen then
  bal = bal + reserve
  frozen = frozen - reserve
  if frozen < 0 then frozen = 0 end
end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
end
return {bal, frozen, current_gen}
"#;

#[derive(Debug, Clone)]
pub struct LedgerContext {
    pub strict: bool,
    pub reserve_ttl_secs: u64,
    pub hot_ttl_secs: u64,
    pub redis_timeout_ms: u64,
    pub node: String,
}

impl LedgerContext {
    pub fn from_config(config: &GatewayConfig) -> Self {
        Self {
            strict: config.strict_mode,
            reserve_ttl_secs: config.reserve_ttl_secs,
            hot_ttl_secs: config.hot_key_ttl_secs,
            redis_timeout_ms: config.redis_timeout_ms,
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

/// 请求级预留回执：请求内持有（generation 用于判定该预留是否仍在当前热账本代际中）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LedgerReservation {
    pub generation: String,
    pub amount_micro: i64,
}

/// 结算/退款实际使用的预留额：soft 模式从未预扣，按 0 处理（BUG-062）。
fn settlement_reserve(ledger: &LedgerContext, reserve_micro: i64) -> i64 {
    if ledger.strict {
        reserve_micro.max(0)
    } else {
        0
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

pub fn gen_key(tenant_id: &str) -> String {
    format!("mf-gen:{tenant_id}")
}

pub fn gen_seq_key(tenant_id: &str) -> String {
    format!("mf-gen-seq:{tenant_id}")
}

fn internal_unavailable(message: &str) -> ApiError {
    ApiError::unavailable("billing_unavailable", message)
}

/// 热键缺失时从 PG wallets 冷启动并初始化热键；热键已存在时直接返回。
///
/// 高并发下同一租户只允许一个请求进入 PG 查询（租户级单飞锁），查询完成后通过
/// PRECHECK_LUA 原子写入热键；后续请求在锁内二次检查 EXISTS 后快速返回，避免
/// 热键过期瞬间出现大量重复 DB 查询。初始化后调用方的 RESERVE/COMMIT/REFUND
/// Lua 会走“热键存在”分支，数值与原先冷启动分支一致。
async fn cold_start_values(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    tenant_id: &str,
    timeout_ms: u64,
) -> Result<(i64, i64), String> {
    let _singleflight = redis.tenant_lock(tenant_id).await;
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    let exists: i64 = match redis_command_timeout(
        timeout_ms,
        redis::cmd("EXISTS")
            .arg(bal_key(tenant_id))
            .query_async(&mut conn),
    )
    .await
    {
        Ok(exists) => exists,
        Err(err) => {
            redis.invalidate().await;
            return Err(err);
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
    let frozen = frozen.max(0);
    // 原子初始化热键；若期间被并行操作重建，Lua 仍保持既有键不变。
    let initialized = redis_command_timeout(
        timeout_ms,
        Script::new(PRECHECK_LUA)
            .key(bal_key(tenant_id))
            .key(frozen_key(tenant_id))
            .key(gen_key(tenant_id))
            .key(gen_seq_key(tenant_id))
            .arg(available)
            .arg(frozen)
            .arg(DEFAULT_HOT_TTL_INIT_SECS)
            .invoke_async::<i64>(&mut conn),
    )
    .await;
    if let Err(err) = initialized {
        redis.invalidate().await;
        return Err(err);
    }
    Ok((available, frozen))
}

/// 确保热键存在（用于 soft 预检），返回当前可用额。
pub async fn ensure_hot_keys(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
) -> Result<i64, ApiError> {
    let (base_avail, base_frozen) =
        cold_start_values(redis, db, tenant_id, ledger.redis_timeout_ms)
            .await
            .map_err(|err| {
                tracing::warn!(error = %err, "redis ledger cold start failed");
                internal_unavailable("Billing ledger is unavailable.")
            })?;
    let mut conn = redis.connection().await.map_err(|err| {
        tracing::warn!(error = %err, "redis connection failed");
        internal_unavailable("Billing ledger is unavailable.")
    })?;
    match redis_command_timeout(
        ledger.redis_timeout_ms,
        Script::new(PRECHECK_LUA)
            .key(bal_key(tenant_id))
            .key(frozen_key(tenant_id))
            .key(gen_key(tenant_id))
            .key(gen_seq_key(tenant_id))
            .arg(base_avail)
            .arg(base_frozen)
            .arg(ledger.hot_ttl_secs)
            .invoke_async::<i64>(&mut conn),
    )
    .await
    {
        Ok(available) => Ok(available),
        Err(err) => {
            redis.invalidate().await;
            tracing::warn!(error = %err, "redis ledger precheck failed");
            Err(internal_unavailable("Billing ledger is unavailable."))
        }
    }
}

pub fn quota_exhausted() -> ApiError {
    ApiError::new(
        StatusCode::PAYMENT_REQUIRED,
        "quota_exhausted",
        "Insufficient quota.",
    )
    .with_type("insufficient_quota")
}

/// 预留：strict 模式冻结 R 并返回 `LedgerReservation { generation, amount_micro }`；
/// soft 模式仅预检 available > 0，不扣款、不建 rsv，返回 amount_micro=0 / generation=""。
/// 余额不足 402 quota_exhausted；Redis/PG 不可用 strict → 503。
pub async fn reserve(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    amount: i64,
) -> Result<LedgerReservation, ApiError> {
    let amount = amount.max(0);
    if !ledger.strict {
        match ensure_hot_keys(redis, db, ledger, tenant_id).await {
            Ok(available) => {
                if available <= 0 {
                    return Err(quota_exhausted());
                }
                return Ok(LedgerReservation::default());
            }
            Err(err) => {
                tracing::warn!(error = %err, "soft mode ledger unavailable; continuing");
                return Ok(LedgerReservation::default());
            }
        }
    }
    let (base_avail, base_frozen) =
        match cold_start_values(redis, db, tenant_id, ledger.redis_timeout_ms).await {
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
    let result: (i64, i64, String) = match redis_command_timeout(
        ledger.redis_timeout_ms,
        Script::new(RESERVE_LUA)
            .key(bal_key(tenant_id))
            .key(frozen_key(tenant_id))
            .key(rsv_key(request_id))
            .key(gen_key(tenant_id))
            .key(gen_seq_key(tenant_id))
            .arg(base_avail)
            .arg(base_frozen)
            .arg(amount)
            .arg(tenant_id)
            .arg(ledger.reserve_ttl_secs)
            .arg(ledger.hot_ttl_secs)
            .arg(now_ms)
            .invoke_async(&mut conn),
    )
    .await
    {
        Ok(result) => result,
        Err(err) => {
            redis.invalidate().await;
            tracing::warn!(error = %err, "redis reserve failed");
            return Err(internal_unavailable("Billing ledger is unavailable."));
        }
    };
    match result.0 {
        1 | 2 => Ok(LedgerReservation {
            generation: result.2,
            amount_micro: amount,
        }),
        0 => Err(quota_exhausted()),
        _ => Err(internal_unavailable("Billing ledger is unavailable.")),
    }
}

#[derive(Debug, Clone)]
pub struct CommitResult {
    pub balance_after: i64,
    pub frozen_after: i64,
    pub overdraft: bool,
}

/// 提交：按代际判定结算（见模块注释）。不依赖 `mf-rsv` 存在；失败返回 Err 由调用方决定响应。
#[allow(clippy::too_many_arguments)]
pub async fn commit(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    reservation: &LedgerReservation,
    actual_micro: i64,
) -> Result<CommitResult, String> {
    let reserve = settlement_reserve(ledger, reservation.amount_micro);
    let actual = actual_micro.max(0);
    let receipt_gen = if ledger.strict {
        reservation.generation.as_str()
    } else {
        ""
    };
    let (base_avail, base_frozen) =
        cold_start_values(redis, db, tenant_id, ledger.redis_timeout_ms).await?;
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    let result: (i64, i64, String) = match redis_command_timeout(
        ledger.redis_timeout_ms,
        Script::new(COMMIT_LUA)
            .key(bal_key(tenant_id))
            .key(frozen_key(tenant_id))
            .key(rsv_key(request_id))
            .key(gen_key(tenant_id))
            .key(gen_seq_key(tenant_id))
            .arg(base_avail)
            .arg(base_frozen)
            .arg(reserve)
            .arg(actual)
            .arg(receipt_gen)
            .arg(ledger.hot_ttl_secs)
            .invoke_async(&mut conn),
    )
    .await
    {
        Ok(result) => result,
        Err(err) => {
            redis.invalidate().await;
            return Err(err);
        }
    };
    Ok(CommitResult {
        balance_after: result.0,
        frozen_after: result.1,
        overdraft: result.0 < 0,
    })
}

/// 退款：按代际判定释放预留（见模块注释）；不依赖 `mf-rsv` 存在。
pub async fn refund(
    redis: &RedisHandle,
    db: Option<&PgPool>,
    ledger: &LedgerContext,
    tenant_id: &str,
    request_id: &str,
    reservation: &LedgerReservation,
) -> Result<(), String> {
    let reserve = settlement_reserve(ledger, reservation.amount_micro);
    let receipt_gen = if ledger.strict {
        reservation.generation.as_str()
    } else {
        ""
    };
    let (base_avail, base_frozen) =
        cold_start_values(redis, db, tenant_id, ledger.redis_timeout_ms).await?;
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            redis.invalidate().await;
            return Err(err.to_string());
        }
    };
    match redis_command_timeout(
        ledger.redis_timeout_ms,
        Script::new(REFUND_LUA)
            .key(bal_key(tenant_id))
            .key(frozen_key(tenant_id))
            .key(rsv_key(request_id))
            .key(gen_key(tenant_id))
            .key(gen_seq_key(tenant_id))
            .arg(base_avail)
            .arg(base_frozen)
            .arg(reserve)
            .arg(receipt_gen)
            .arg(ledger.hot_ttl_secs)
            .invoke_async::<(i64, i64, String)>(&mut conn),
    )
    .await
    {
        Ok(_) => Ok(()),
        Err(err) => {
            redis.invalidate().await;
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settlement_reserve_is_zero_in_soft_mode() {
        let mut ledger = LedgerContext {
            strict: true,
            reserve_ttl_secs: 900,
            hot_ttl_secs: 300,
            redis_timeout_ms: 2000,
            node: "test".to_owned(),
        };
        assert_eq!(settlement_reserve(&ledger, 204), 204);
        assert_eq!(settlement_reserve(&ledger, -5), 0);
        ledger.strict = false;
        assert_eq!(
            settlement_reserve(&ledger, 204),
            0,
            "soft mode never reserved R"
        );
    }
}
