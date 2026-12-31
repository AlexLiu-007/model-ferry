//! 对账任务（REQ-038 §2.4）：Redis ↔ PG 热键修复、钱包账本不变量检查、孤儿预留回收、
//! 最近 24h 用量请求与明细金额一致性告警。

use anyhow::{anyhow, Result};
use chrono::Utc;
use redis::aio::MultiplexedConnection;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

use crate::worker::redis_util;

/// gateway 热键默认 TTL（与 `gateway/src/config/mod.rs::DEFAULT_HOT_KEY_TTL_SECS` 对齐）。
const DEFAULT_HOT_KEY_TTL_SECS: u64 = 300;

/// 修复 Redis 热键时保留原 TTL；原键缺失或无过期时间（TTL <= 0）时回退到
/// gateway 默认热键 TTL（可用 `GATEWAY_HOT_KEY_TTL_SECONDS` 覆盖）。
fn hot_key_ttl_seconds() -> u64 {
    std::env::var("GATEWAY_HOT_KEY_TTL_SECONDS")
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .filter(|ttl| *ttl > 0)
        .unwrap_or(DEFAULT_HOT_KEY_TTL_SECS)
}

#[derive(Debug, Clone, Default)]
pub struct ReconcileReport {
    pub wallets_scanned: usize,
    pub redis_repaired: usize,
    pub redis_skipped: usize,
    pub invariant_mismatches: usize,
    pub orphans_reclaimed: usize,
    pub orphan_skips: usize,
    pub usage_mismatches: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct WalletRow {
    id: Uuid,
    tenant_id: Uuid,
    balance: i64,
    frozen: i64,
    credit_limit: i64,
}

pub async fn reconcile_once(pool: &PgPool, redis: &redis::Client) -> Result<ReconcileReport> {
    let mut conn = redis_util::connect(redis).await?;
    let mut report = ReconcileReport::default();
    reconcile_wallets(pool, &mut conn, &mut report).await?;
    reclaim_orphan_reservations(pool, &mut conn, &mut report).await?;
    check_recent_usage_consistency(pool, &mut report).await?;
    tracing::info!(
        wallets_scanned = report.wallets_scanned,
        redis_repaired = report.redis_repaired,
        redis_skipped = report.redis_skipped,
        invariant_mismatches = report.invariant_mismatches,
        orphans_reclaimed = report.orphans_reclaimed,
        orphan_skips = report.orphan_skips,
        usage_mismatches = report.usage_mismatches,
        "reconcile pass completed"
    );
    Ok(report)
}

async fn reconcile_wallets(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    report: &mut ReconcileReport,
) -> Result<()> {
    // 安全门每轮钱包扫描只评估一次；Lua 脚本内再次校验热键是否活跃，避免与 gateway 交错。
    let block_reason = hot_repair_block_reason(conn).await?;
    let mut last_id: Option<Uuid> = None;
    loop {
        let wallets: Vec<WalletRow> = sqlx::query_as(
            "SELECT id, tenant_id, balance, frozen, credit_limit FROM wallets \
             WHERE ($1::uuid IS NULL OR id > $1) ORDER BY id ASC LIMIT 500",
        )
        .bind(last_id)
        .fetch_all(pool)
        .await?;
        if wallets.is_empty() {
            break;
        }
        last_id = wallets.last().map(|wallet| wallet.id);

        let ids: Vec<Uuid> = wallets.iter().map(|wallet| wallet.id).collect();
        let ledger_sums: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT wallet_id, COALESCE(SUM(amount), 0)::bigint, \
                    COALESCE(SUM(frozen_delta), 0)::bigint \
             FROM quota_ledger WHERE wallet_id = ANY($1) GROUP BY wallet_id",
        )
        .bind(&ids)
        .fetch_all(pool)
        .await?;
        let sums: HashMap<Uuid, (i64, i64)> = ledger_sums
            .into_iter()
            .map(|(wallet_id, amount, frozen)| (wallet_id, (amount, frozen)))
            .collect();

        for wallet in wallets {
            report.wallets_scanned += 1;
            let tenant = wallet.tenant_id.to_string();
            let available = wallet
                .balance
                .saturating_add(wallet.credit_limit)
                .saturating_sub(wallet.frozen);
            repair_redis_pair(
                conn,
                &tenant,
                available,
                wallet.frozen,
                report,
                "wallet",
                block_reason.as_deref(),
            )
            .await?;
            let (ledger_amount, ledger_frozen) = sums.get(&wallet.id).copied().unwrap_or((0, 0));
            if wallet.balance != ledger_amount || wallet.frozen != ledger_frozen {
                report.invariant_mismatches += 1;
                let message = format!(
                    "wallet invariant mismatch tenant={tenant} wallet={} balance={} ledger_amount_sum={ledger_amount} frozen={} ledger_frozen_sum={ledger_frozen}",
                    wallet.id, wallet.balance, wallet.frozen
                );
                tracing::warn!("{message}");
                report.warnings.push(message);
            }
        }
    }
    Ok(())
}

async fn repair_redis_pair(
    conn: &mut MultiplexedConnection,
    tenant: &str,
    available: i64,
    frozen: i64,
    report: &mut ReconcileReport,
    context: &str,
    block_reason: Option<&str>,
) -> Result<()> {
    let bal_key = format!("mf-bal:{tenant}");
    let frozen_key = format!("mf-frozen:{tenant}");
    let gen_key = format!("mf-gen:{tenant}");

    let bal_raw: Option<String> = redis::cmd("GET")
        .arg(&bal_key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis GET {bal_key}: {err}"))?;
    let frozen_raw: Option<String> = redis::cmd("GET")
        .arg(&frozen_key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis GET {frozen_key}: {err}"))?;
    let bal_ttl: i64 = redis::cmd("TTL")
        .arg(&bal_key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis TTL {bal_key}: {err}"))?;
    let frozen_ttl: i64 = redis::cmd("TTL")
        .arg(&frozen_key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis TTL {frozen_key}: {err}"))?;

    let bal_before = bal_raw
        .as_deref()
        .and_then(|raw| raw.trim().parse::<i64>().ok());
    let frozen_before = frozen_raw
        .as_deref()
        .and_then(|raw| raw.trim().parse::<i64>().ok());
    let bal_mismatch = bal_before != Some(available);
    let frozen_mismatch = frozen_before != Some(frozen);
    if !bal_mismatch && !frozen_mismatch {
        return Ok(());
    }

    let mismatched_keys = usize::from(bal_mismatch) + usize::from(frozen_mismatch);
    let describe = || {
        let mut details = Vec::new();
        if bal_mismatch {
            details.push(format!("{bal_key}: redis={bal_before:?} pg={available}"));
        }
        if frozen_mismatch {
            details.push(format!("{frozen_key}: redis={frozen_before:?} pg={frozen}"));
        }
        details.join(", ")
    };

    // 仍活跃的热账本（任一热键带 TTL）只记录告警，绝不以 PG 覆盖。
    if bal_ttl > 0 || frozen_ttl > 0 {
        report.redis_skipped += mismatched_keys;
        let message = format!(
            "reconcile skipped active redis hot key mismatch ({context}) tenant={tenant}: {}",
            describe()
        );
        tracing::warn!("{message}");
        report.warnings.push(message);
        return Ok(());
    }

    // 存在在途预留或未消费 stream 事件时禁止修复缺失/过期热键，避免回退刚扣费用。
    if let Some(reason) = block_reason {
        report.redis_skipped += mismatched_keys;
        let message = format!(
            "reconcile skipped redis hot key repair ({context}) tenant={tenant}: {}; reason={reason}",
            describe()
        );
        tracing::warn!("{message}");
        report.warnings.push(message);
        return Ok(());
    }

    // 保留仍在生效的热键 TTL；缺失/无过期（<=0）时用 gateway 默认热键 TTL，
    // 避免修复后 mf-bal/mf-frozen 变成 TTL=-1（永不过期）。
    let ttl_seconds = match bal_ttl.max(frozen_ttl) {
        ttl if ttl > 0 => ttl as u64,
        _ => hot_key_ttl_seconds(),
    }
    .max(1);

    // 原子脚本再次确认两个热键均已缺失/非活跃，防止与 gateway 新建立的活跃账本交错；
    // 仅重建缺失/过期热键并轮换 mf-gen（旧代际回执按 generation mismatch 结算）。
    const REPAIR_SCRIPT: &str = r#"
if redis.call('TTL', KEYS[1]) > 0 or redis.call('TTL', KEYS[2]) > 0 then
  return 0
end
redis.call('SET', KEYS[1], ARGV[1], 'EX', tonumber(ARGV[3]))
redis.call('SET', KEYS[2], ARGV[2], 'EX', tonumber(ARGV[3]))
redis.call('DEL', KEYS[3])
return 1
"#;
    let repaired: i64 = redis::cmd("EVAL")
        .arg(REPAIR_SCRIPT)
        .arg(3)
        .arg(&bal_key)
        .arg(&frozen_key)
        .arg(&gen_key)
        .arg(available)
        .arg(frozen)
        .arg(ttl_seconds)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("repair redis hot keys ({context}) tenant={tenant}: {err}"))?;
    if repaired == 0 {
        report.redis_skipped += mismatched_keys;
        let message = format!(
            "reconcile skipped redis hot key repair ({context}) tenant={tenant}: active hot key appeared concurrently: {}",
            describe()
        );
        tracing::warn!("{message}");
        report.warnings.push(message);
        return Ok(());
    }

    report.redis_repaired += mismatched_keys;
    let message = format!(
        "reconcile repaired redis hot keys ({context}) tenant={tenant}: {}; ttl={ttl_seconds}s; mf-gen rotated",
        describe()
    );
    tracing::warn!("{message}");
    report.warnings.push(message);
    Ok(())
}

/// 热键修复前置安全门：存在在途 `mf-rsv:*` 预留，或 usage stream 有 pending/lag 时禁止修复。
async fn hot_repair_block_reason(conn: &mut MultiplexedConnection) -> Result<Option<String>> {
    if inflight_reservation_exists(conn).await? {
        return Ok(Some("in-flight mf-rsv:* reservation exists".to_owned()));
    }
    stream_inflight_reason(conn).await
}

async fn inflight_reservation_exists(conn: &mut MultiplexedConnection) -> Result<bool> {
    let mut cursor: u64 = 0;
    loop {
        let reply: redis::Value = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg("mf-rsv:*")
            .arg("COUNT")
            .arg(200)
            .query_async(conn)
            .await
            .map_err(|err| anyhow!("redis SCAN mf-rsv:*: {err}"))?;
        let parts = redis_util::value_as_array(&reply);
        let next_cursor = parts
            .first()
            .and_then(redis_util::value_to_u64)
            .unwrap_or(0);
        let keys = parts.get(1).map(redis_util::value_as_array).unwrap_or(&[]);
        if keys
            .iter()
            .any(|key| redis_util::value_to_string(key).is_some())
        {
            return Ok(true);
        }
        cursor = next_cursor;
        if cursor == 0 {
            return Ok(false);
        }
    }
}

fn stream_id_before(left: &str, right: &str) -> bool {
    let parse = |raw: &str| {
        raw.split_once('-')
            .and_then(|(millis, seq)| Some((millis.parse::<u64>().ok()?, seq.parse::<u64>().ok()?)))
    };
    match (parse(left), parse(right)) {
        (Some(left), Some(right)) => left < right,
        _ => left < right,
    }
}

async fn stream_last_generated_id(
    conn: &mut MultiplexedConnection,
    stream: &str,
) -> Result<Option<String>> {
    let reply: redis::RedisResult<redis::Value> = redis::cmd("XINFO")
        .arg("STREAM")
        .arg(stream)
        .query_async(conn)
        .await;
    match reply {
        Ok(value) => Ok(parse_hash(&value).remove("last-generated-id")),
        Err(err) if err.to_string().to_lowercase().contains("no such key") => Ok(None),
        Err(err) => Err(anyhow!("redis XINFO STREAM {stream}: {err}")),
    }
}

async fn stream_inflight_reason(conn: &mut MultiplexedConnection) -> Result<Option<String>> {
    let stream = crate::worker::consumer::USAGE_STREAM;
    let groups_reply: redis::RedisResult<redis::Value> = redis::cmd("XINFO")
        .arg("GROUPS")
        .arg(stream)
        .query_async(conn)
        .await;
    let groups = match groups_reply {
        Ok(value) => value,
        Err(err) if err.to_string().to_lowercase().contains("no such key") => return Ok(None),
        Err(err) => return Err(anyhow!("redis XINFO GROUPS {stream}: {err}")),
    };
    let groups = redis_util::value_as_array(&groups);
    if groups.is_empty() {
        let len: i64 = redis::cmd("XLEN")
            .arg(stream)
            .query_async(conn)
            .await
            .map_err(|err| anyhow!("redis XLEN {stream}: {err}"))?;
        return Ok((len > 0)
            .then(|| format!("usage stream {stream} has {len} entries without consumer group")));
    }
    let last_generated = stream_last_generated_id(conn, stream).await?;
    let mut details = Vec::new();
    for group_value in groups {
        let fields = parse_hash(group_value);
        let name = fields.get("name").cloned().unwrap_or_default();
        let pending = fields
            .get("pending")
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let lag = fields
            .get("lag")
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .or_else(|| {
                let delivered = fields.get("last-delivered-id")?;
                let generated = last_generated.as_deref()?;
                Some(i64::from(stream_id_before(delivered, generated)))
            })
            .unwrap_or(0);
        if pending > 0 {
            details.push(format!("{name}:pending={pending}"));
        }
        if lag > 0 {
            details.push(format!("{name}:lag={lag}"));
        }
    }
    if details.is_empty() {
        Ok(None)
    } else {
        Ok(Some(format!(
            "usage stream {stream} has pending/lag ({})",
            details.join(", ")
        )))
    }
}

async fn reclaim_orphan_reservations(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    report: &mut ReconcileReport,
) -> Result<()> {
    let mut cursor: u64 = 0;
    let now_ms = Utc::now().timestamp_millis();
    loop {
        let reply: redis::Value = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg("mf-rsv:*")
            .arg("COUNT")
            .arg(200)
            .query_async(conn)
            .await
            .map_err(|err| anyhow!("redis SCAN mf-rsv:*: {err}"))?;
        let parts = redis_util::value_as_array(&reply);
        let next_cursor = parts
            .first()
            .and_then(redis_util::value_to_u64)
            .unwrap_or(0);
        let keys: Vec<String> = parts
            .get(1)
            .map(redis_util::value_as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(redis_util::value_to_string)
            .collect();
        for key in keys {
            reclaim_orphan(pool, conn, &key, now_ms, report).await?;
        }
        cursor = next_cursor;
        if cursor == 0 {
            break;
        }
    }
    Ok(())
}

async fn reclaim_orphan(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    key: &str,
    now_ms: i64,
    report: &mut ReconcileReport,
) -> Result<()> {
    let ttl: i64 = redis::cmd("TTL")
        .arg(key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis TTL {key}: {err}"))?;
    if ttl == -2 {
        return Ok(());
    }
    let raw_hash: redis::Value = redis::cmd("HGETALL")
        .arg(key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis HGETALL {key}: {err}"))?;
    let fields = parse_hash(&raw_hash);
    let expires_at = fields
        .get("expires_at")
        .and_then(|raw| raw.trim().parse::<i64>().ok());
    let expired = expires_at.is_some_and(|timestamp| now_ms > timestamp) || ttl < 0;
    if !expired {
        return Ok(());
    }

    let tenant_raw = fields
        .get("tenant_id")
        .map(|value| value.trim())
        .unwrap_or("");
    let Ok(tenant_id) = Uuid::parse_str(tenant_raw) else {
        let message = format!("orphan reservation {key} has invalid tenant_id {tenant_raw:?}");
        tracing::warn!("{message}");
        report.warnings.push(message);
        report.orphan_skips += 1;
        return Ok(());
    };
    let amount = fields
        .get("amount")
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);
    let request_id = key.strip_prefix("mf-rsv:").unwrap_or(key).to_owned();

    let mut tx = pool.begin().await?;
    let wallet: Option<(Uuid, i64, i64, i64)> = sqlx::query_as(
        "SELECT id, balance, frozen, credit_limit FROM wallets WHERE tenant_id = $1 FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((wallet_id, balance, frozen, credit_limit)) = wallet else {
        tx.rollback().await?;
        let message =
            format!("orphan reservation {key} references tenant {tenant_id} without wallet");
        tracing::warn!("{message}");
        report.warnings.push(message);
        report.orphan_skips += 1;
        return Ok(());
    };

    let deduct = amount.min(frozen.max(0));
    if amount > deduct {
        let message = format!(
            "orphan reservation {key} amount {amount} exceeds wallet frozen {frozen}; clamped to {deduct}"
        );
        tracing::warn!("{message}");
        report.warnings.push(message);
    }
    let mut new_frozen = frozen;
    let mut ledger_inserted = false;
    if deduct > 0 {
        let after_frozen = frozen - deduct;
        let idempotency_key = format!("usage:{request_id}:refund");
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO quota_ledger (\
                idempotency_key, tenant_id, wallet_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note\
             ) VALUES ($1, $2, $3, 'refund', 0, $4, $5, $6, $7, 'system', 'mf-worker', 'orphan reservation') \
             ON CONFLICT (idempotency_key) DO NOTHING RETURNING id",
        )
        .bind(&idempotency_key)
        .bind(tenant_id)
        .bind(wallet_id)
        .bind(balance)
        .bind(-deduct)
        .bind(after_frozen)
        .bind(&request_id)
        .fetch_optional(&mut *tx)
        .await?;
        if inserted.is_some() {
            sqlx::query(
                "UPDATE wallets SET frozen = $1, version = version + 1, updated_at = now() \
                 WHERE id = $2",
            )
            .bind(after_frozen)
            .bind(wallet_id)
            .execute(&mut *tx)
            .await?;
            new_frozen = after_frozen;
            ledger_inserted = true;
        } else {
            tracing::warn!(
                request_id = %request_id,
                idempotency_key = %idempotency_key,
                "orphan reservation refund already recorded; skipping wallet update"
            );
        }
    }
    tx.commit().await?;

    if ledger_inserted {
        report.orphans_reclaimed += 1;
        tracing::info!(
            request_id = %request_id,
            tenant_id = %tenant_id,
            amount = deduct,
            "orphan reservation reclaimed"
        );
    } else {
        report.orphan_skips += 1;
    }

    let _: i64 = redis::cmd("DEL")
        .arg(key)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("redis DEL {key}: {err}"))?;

    let tenant = tenant_id.to_string();
    let available = balance
        .saturating_add(credit_limit)
        .saturating_sub(new_frozen);
    let block_reason = hot_repair_block_reason(conn).await?;
    repair_redis_pair(
        conn,
        &tenant,
        available,
        new_frozen,
        report,
        "orphan",
        block_reason.as_deref(),
    )
    .await?;
    Ok(())
}

fn parse_hash(value: &redis::Value) -> HashMap<String, String> {
    let items = redis_util::value_as_array(value);
    let mut map = HashMap::new();
    let mut index = 0;
    while index + 1 < items.len() {
        if let (Some(key), Some(val)) = (
            redis_util::value_to_string(&items[index]),
            redis_util::value_to_string(&items[index + 1]),
        ) {
            map.insert(key, val);
        }
        index += 2;
    }
    map
}

async fn check_recent_usage_consistency(pool: &PgPool, report: &mut ReconcileReport) -> Result<()> {
    let rows: Vec<(String, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT r.request_id, r.cost_micro, COALESCE(SUM(i.amount_cny_micro), 0)::bigint, \
                r.upstream_cost_micro, COALESCE(SUM(i.cost_amount_cny_micro), 0)::bigint \
         FROM usage_requests r \
         LEFT JOIN usage_request_items i ON i.request_id = r.request_id \
         WHERE r.created_at > now() - interval '24 hours' \
         GROUP BY r.request_id, r.created_at, r.cost_micro, r.upstream_cost_micro \
         HAVING r.cost_micro <> COALESCE(SUM(i.amount_cny_micro), 0) \
             OR r.upstream_cost_micro <> COALESCE(SUM(i.cost_amount_cny_micro), 0) \
         ORDER BY r.created_at DESC \
         LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    for (request_id, cost_micro, items_cost, upstream_cost_micro, items_upstream) in rows {
        report.usage_mismatches += 1;
        let message = format!(
            "usage request item mismatch request_id={request_id} cost_micro={cost_micro} items_amount_cny_sum={items_cost} upstream_cost_micro={upstream_cost_micro} items_cost_amount_cny_sum={items_upstream}"
        );
        tracing::warn!("{message}");
        report.warnings.push(message);
    }
    Ok(())
}
