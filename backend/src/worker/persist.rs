//! 单事务幂等落库：`usage_requests` / `usage_attempts` / `usage_request_items` /
//! `quota_ledger` / `wallets`。

use crate::worker::event::{TokenCounts, UsageEvent};
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistOutcome {
    Inserted {
        attempts: usize,
        items: usize,
        ledger_rows: usize,
    },
    Duplicate,
}

#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("invalid billing state: {0}")]
    Invalid(String),
}

struct LedgerStep {
    kind: &'static str,
    amount: i64,
    frozen_delta: i64,
    idempotency_key: String,
    note: &'static str,
}

/// 根据事件 `reserve_amount_micro` / `reserve_mode` / `outcome` / `charge.charge_cny_micro`
/// 推导账本步骤：
/// - strict 且 R>0：reserve(+R) → success: commit(-A,-R)；否则 refund(0,-R)；
/// - soft 或 R=0：success 且 A>0：commit(-A,0)；否则无账本。
pub fn plan_ledger_steps(
    event: &UsageEvent,
) -> Vec<(&'static str, i64, i64, String, &'static str)> {
    let reserve = event.reserve_amount_micro.max(0);
    let actual = event.charge_cny_micro.max(0);
    let success = event.outcome == "success";
    let strict = event.reserve_mode == "strict" && reserve > 0;
    let mut steps = Vec::new();
    if strict {
        steps.push((
            "reserve",
            0,
            reserve,
            format!("usage:{}:reserve", event.request_id),
            "usage reserve",
        ));
        if success {
            steps.push((
                "commit",
                -actual,
                -reserve,
                format!("usage:{}:commit", event.request_id),
                "usage commit",
            ));
        } else {
            steps.push((
                "refund",
                0,
                -reserve,
                format!("usage:{}:refund", event.request_id),
                "usage refund",
            ));
        }
    } else if success && actual > 0 {
        steps.push((
            "commit",
            -actual,
            0,
            format!("usage:{}:commit", event.request_id),
            "usage commit",
        ));
    }
    steps
}

pub async fn persist_event(
    pool: &PgPool,
    event: &UsageEvent,
) -> Result<PersistOutcome, PersistError> {
    for warning in &event.warnings {
        tracing::warn!(request_id = %event.request_id, "{warning}");
    }
    let mut tx = pool.begin().await?;
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO usage_requests (\
            request_id, tenant_id, key_id, key_prefix, key_name, user_id, model, \
            channel_id, channel_name, status, error_class, http_status, \
            prompt_tokens, completion_tokens, cached_input_tokens, cache_write_tokens, \
            reasoning_tokens, total_tokens, cost_micro, upstream_cost_micro, currency, \
            price_snapshot, raw_usage, estimated, ttft_ms, duration_ms, attempt_count, \
            error_message, created_at, pricing_currency, fx_market_rate, fx_effective_rate, \
            fx_markup_bp, fx_source, fx_fetched_at, config_revision, trace_id, upstream_model, \
            provider_id, provider_code, upstream_request_id, upstream_ttft_ms, queue_ms, \
            gateway_node, inflight_at_start, perf, model_version, version_id, entry_protocol, protocol, \
            client_ip, user_agent\
         ) VALUES (\
            $1, $2, $3, $4, $5, $6, $7, \
            $8, $9, $10, $11, $12, \
            $13, $14, $15, $16, \
            $17, $18, $19, $20, 'CNY', \
            $21, $22, $23, $24, $25, $26, \
            $27, $28, $29, $30::text::numeric(20,10), $31::text::numeric(20,10), \
            $32, $33, $34, $35, $36, $37, \
            $38, $39, $40, $41, $42, \
            $43, $44, $45, $46, $47, $48, $49, $50, $51\
         ) ON CONFLICT (request_id) DO NOTHING RETURNING id",
    )
    .bind(&event.request_id)
    .bind(event.tenant_id)
    .bind(event.key_id)
    .bind(&event.key_prefix)
    .bind(&event.key_name)
    .bind(event.user_id)
    .bind(&event.model)
    .bind(event.channel_id)
    .bind(&event.channel_name)
    .bind(&event.status)
    .bind(event.error_class.as_deref())
    .bind(event.http_status)
    .bind(event.tokens.prompt)
    .bind(event.tokens.completion)
    .bind(event.tokens.cached_input)
    .bind(event.tokens.cache_write)
    .bind(event.tokens.reasoning)
    .bind(event.tokens.total)
    .bind(event.charge_cny_micro)
    .bind(event.cost_cny_micro)
    .bind(event.charge.clone().unwrap_or_else(|| json!({})))
    .bind(&event.raw_usage)
    .bind(event.estimated)
    .bind(event.ttft_ms)
    .bind(event.duration_ms)
    .bind(event.attempt_count)
    .bind(&event.error_message)
    .bind(event.requested_at.unwrap_or_else(Utc::now))
    .bind(event.pricing_currency.as_deref())
    .bind(event.fx_market_rate.as_deref())
    .bind(event.fx_effective_rate.as_deref())
    .bind(event.fx_markup_bp)
    .bind(event.fx_source.as_deref())
    .bind(event.fx_fetched_at)
    .bind(event.config_revision)
    .bind(&event.trace_id)
    .bind(&event.upstream_model)
    .bind(event.provider_id)
    .bind(&event.provider_code)
    .bind(&event.upstream_request_id)
    .bind(event.upstream_ttft_ms)
    .bind(event.queue_ms)
    .bind(&event.gateway_node)
    .bind(event.inflight_at_start)
    .bind(&event.perf)
    .bind(&event.model_version)
    .bind(event.version_id)
    .bind(&event.entry_protocol)
    .bind(&event.protocol)
    .bind(&event.client_ip)
    .bind(&event.user_agent)
    .fetch_optional(&mut *tx)
    .await?;

    if inserted.is_none() {
        tx.rollback().await?;
        return Ok(PersistOutcome::Duplicate);
    }

    let attempts_inserted = insert_attempts(&mut tx, event).await?;
    let items_inserted = insert_items(&mut tx, event).await?;
    let ledger_rows = apply_ledger(&mut tx, event).await?;
    tx.commit().await?;
    Ok(PersistOutcome::Inserted {
        attempts: attempts_inserted,
        items: items_inserted,
        ledger_rows,
    })
}

async fn insert_attempts(
    tx: &mut Transaction<'_, Postgres>,
    event: &UsageEvent,
) -> Result<usize, sqlx::Error> {
    let mut inserted = 0usize;
    let created_at = event.completed_at.unwrap_or_else(Utc::now);
    let success_attempt = if event.outcome == "success" {
        event
            .attempts
            .iter()
            .rposition(|attempt| attempt.status == "success")
    } else {
        None
    };
    let zero_tokens = TokenCounts::default();
    let empty_raw_usage = json!({});
    for (index, attempt) in event.attempts.iter().enumerate() {
        let chargeable = success_attempt == Some(index);
        let tokens = if chargeable {
            &event.tokens
        } else {
            &zero_tokens
        };
        let cost_micro = if chargeable {
            event.charge_cny_micro
        } else {
            0
        };
        let upstream_cost_micro = if chargeable { event.cost_cny_micro } else { 0 };
        let raw_usage = if chargeable {
            &event.raw_usage
        } else {
            &empty_raw_usage
        };
        let result = sqlx::query(
            "INSERT INTO usage_attempts (\
                request_id, attempt_index, tenant_id, key_id, key_prefix, channel_id, channel_name, \
                upstream_model, status, error_class, http_status, \
                prompt_tokens, completion_tokens, cached_input_tokens, cache_write_tokens, \
                reasoning_tokens, total_tokens, cost_micro, upstream_cost_micro, \
                ttft_ms, duration_ms, error_message, raw_usage, \
                created_at, upstream_ttft_ms, queue_ms, perf\
             ) VALUES (\
                $1, $2, $3, $4, $5, $6, $7, \
                $8, $9, $10, $11, \
                $12, $13, $14, $15, \
                $16, $17, $18, $19, \
                $20, $21, $22, $23, \
                $24, $25, $26, $27\
             ) ON CONFLICT (request_id, attempt_index) DO NOTHING",
        )
        .bind(&event.request_id)
        .bind(attempt.attempt_index)
        .bind(event.tenant_id)
        .bind(event.key_id)
        .bind(&event.key_prefix)
        .bind(attempt.channel_id)
        .bind(&attempt.channel_name)
        .bind(&attempt.upstream_model)
        .bind(&attempt.status)
        .bind(attempt.error_class.as_deref())
        .bind(attempt.http_status)
        .bind(tokens.prompt)
        .bind(tokens.completion)
        .bind(tokens.cached_input)
        .bind(tokens.cache_write)
        .bind(tokens.reasoning)
        .bind(tokens.total)
        .bind(cost_micro)
        .bind(upstream_cost_micro)
        .bind(attempt.ttft_ms)
        .bind(attempt.duration_ms)
        .bind(&attempt.error_message)
        .bind(raw_usage)
        .bind(created_at)
        .bind(attempt.upstream_ttft_ms)
        .bind(attempt.queue_ms)
        .bind(&attempt.perf)
        .execute(&mut **tx)
        .await?;
        inserted += result.rows_affected() as usize;
    }
    Ok(inserted)
}

async fn insert_items(
    tx: &mut Transaction<'_, Postgres>,
    event: &UsageEvent,
) -> Result<usize, sqlx::Error> {
    let mut inserted = 0usize;
    for line in &event.lines {
        let result = sqlx::query(
            "INSERT INTO usage_request_items (\
                request_id, tenant_id, item_code, alias_name, upstream_model, \
                provider_id, provider_code, provider_name, channel_id, channel_name, \
                trace_id, upstream_request_id, error_class, http_status, upstream_error, \
                requested_at, completed_at, stream, attempt_count, queue_ms, \
                ttft_ms, upstream_ttft_ms, duration_ms, upstream_duration_ms, output_tps, \
                gateway_node, inflight_at_start, perf, \
                quantity_micro, unit, level_key, unit_price_micro, per_units, \
                time_rule_key, time_multiplier_bp, group_multiplier_bp, pricing_currency, \
                amount_pricing_micro, fx_rate_id, fx_market_rate, fx_effective_rate, \
                fx_markup_bp, fx_source, fx_fetched_at, amount_market_cny_micro, \
                amount_cny_micro, fx_cost_cny_micro, cost_amount_pricing_micro, \
                cost_fx_rate, cost_amount_cny_micro, mapping_miss, snapshot, \
                entry_protocol, protocol, model_version, \
                channel_discount_bp, sale_discount_source, channel_key_id, channel_key_label\
             ) VALUES (\
                $1, $2, $3, $4, $5, \
                $6, $7, $8, $9, $10, \
                $11, $12, $13, $14, $15, \
                $16, $17, $18, $19, $20, \
                $21, $22, $23, $24, $25::float8::numeric(12,2), \
                $26, $27, $28, \
                $29, $30, $31, $32, $33, \
                $34, $35, $36, $37, \
                $38, $39, $40::text::numeric(20,10), $41::text::numeric(20,10), \
                $42, $43, $44, $45, \
                $46, $47, $48, \
                $49::text::numeric(20,10), $50, $51, $52, \
                $53, $54, $55, $56, $57, $58, $59\
             )",
        )
        .bind(&event.request_id)
        .bind(event.tenant_id)
        .bind(&line.item_code)
        .bind(&line.alias_name)
        .bind(&line.upstream_model)
        .bind(line.provider_id)
        .bind(&line.provider_code)
        .bind(&line.provider_name)
        .bind(line.channel_id)
        .bind(&line.channel_name)
        .bind(&line.trace_id)
        .bind(&line.upstream_request_id)
        .bind(line.error_class.as_deref())
        .bind(line.http_status)
        .bind(&line.upstream_error)
        .bind(event.requested_at)
        .bind(event.completed_at)
        .bind(line.stream)
        .bind(line.attempt_count)
        .bind(line.queue_ms)
        .bind(line.ttft_ms)
        .bind(line.upstream_ttft_ms)
        .bind(line.duration_ms)
        .bind(line.upstream_duration_ms)
        .bind(line.output_tps)
        .bind(&line.gateway_node)
        .bind(line.inflight_at_start)
        .bind(&line.perf)
        .bind(line.qty_micro)
        .bind(&line.unit)
        .bind(&line.level_key)
        .bind(line.unit_price_micro)
        .bind(line.per_units)
        .bind(line.time_rule_key.as_deref())
        .bind(line.time_multiplier_bp)
        .bind(line.group_multiplier_bp)
        .bind(&line.pricing_currency)
        .bind(line.amount_pricing_micro)
        .bind(line.fx_rate_id)
        .bind(&line.fx_market_rate)
        .bind(&line.fx_effective_rate)
        .bind(line.fx_markup_bp)
        .bind(&line.fx_source)
        .bind(line.fx_fetched_at)
        .bind(line.amount_market_cny_micro)
        .bind(line.amount_cny_micro)
        .bind(line.fx_cost_cny_micro)
        .bind(line.cost_amount_pricing_micro)
        .bind(&line.cost_fx_rate)
        .bind(line.cost_amount_cny_micro)
        .bind(line.mapping_miss)
        .bind(&line.snapshot)
        .bind(&event.entry_protocol)
        .bind(&event.protocol)
        .bind(&event.model_version)
        .bind(line.channel_discount_bp)
        .bind(&line.sale_discount_source)
        .bind(line.channel_key_id)
        .bind(&line.channel_key_label)
        .execute(&mut **tx)
        .await?;
        inserted += result.rows_affected() as usize;
    }
    Ok(inserted)
}

async fn apply_ledger(
    tx: &mut Transaction<'_, Postgres>,
    event: &UsageEvent,
) -> Result<usize, PersistError> {
    let planned = plan_ledger_steps(event);
    if planned.is_empty() {
        return Ok(0);
    }
    let steps: Vec<LedgerStep> = planned
        .into_iter()
        .map(
            |(kind, amount, frozen_delta, idempotency_key, note)| LedgerStep {
                kind,
                amount,
                frozen_delta,
                idempotency_key,
                note,
            },
        )
        .collect();

    let wallet: Option<(Uuid, i64, i64, i64)> = sqlx::query_as(
        "SELECT id, balance, frozen, credit_limit FROM wallets WHERE tenant_id = $1 FOR UPDATE",
    )
    .bind(event.tenant_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((wallet_id, mut balance, mut frozen, credit_limit)) = wallet else {
        return Err(PersistError::Invalid(format!(
            "wallet not found for tenant {}",
            event.tenant_id
        )));
    };

    let mut ledger_rows = 0usize;
    for step in &steps {
        let new_balance = balance.checked_add(step.amount).ok_or_else(|| {
            PersistError::Invalid("wallet balance overflow while applying ledger".to_owned())
        })?;
        let new_frozen = frozen.checked_add(step.frozen_delta).ok_or_else(|| {
            PersistError::Invalid("wallet frozen overflow while applying ledger".to_owned())
        })?;
        if new_frozen < 0 {
            return Err(PersistError::Invalid(format!(
                "wallet frozen would become negative ({new_frozen}) for tenant {} request {}",
                event.tenant_id, event.request_id
            )));
        }
        let created: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO quota_ledger (\
                idempotency_key, tenant_id, wallet_id, user_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note\
             ) VALUES (\
                $1, $2, $3, \
                CASE WHEN $4::uuid IS NOT NULL AND EXISTS (SELECT 1 FROM users WHERE id = $4::uuid) \
                     THEN $4::uuid ELSE NULL END, \
                $5, $6, $7, $8, $9, $10, 'system', 'mf-worker', $11\
             ) ON CONFLICT (idempotency_key) DO NOTHING RETURNING id",
        )
        .bind(&step.idempotency_key)
        .bind(event.tenant_id)
        .bind(wallet_id)
        .bind(event.user_id)
        .bind(step.kind)
        .bind(step.amount)
        .bind(new_balance)
        .bind(step.frozen_delta)
        .bind(new_frozen)
        .bind(&event.request_id)
        .bind(step.note)
        .fetch_optional(&mut **tx)
        .await?;
        if created.is_none() {
            tracing::warn!(
                request_id = %event.request_id,
                idempotency_key = %step.idempotency_key,
                "ledger idempotency key already exists; skipping wallet update"
            );
            continue;
        }
        balance = new_balance;
        frozen = new_frozen;
        ledger_rows += 1;
        if balance < credit_limit.saturating_neg() {
            tracing::warn!(
                request_id = %event.request_id,
                tenant_id = %event.tenant_id,
                balance_after = balance,
                credit_limit,
                "wallet overdraft detected after ledger apply"
            );
        }
    }

    if ledger_rows > 0 {
        sqlx::query(
            "UPDATE wallets SET balance = $1, frozen = $2, version = version + 1, updated_at = now() \
             WHERE id = $3",
        )
        .bind(balance)
        .bind(frozen)
        .bind(wallet_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(ledger_rows)
}

/// 便于测试直接构造空 JSON 对象（保持与持久层默认值一致）。
#[allow(dead_code)]
fn _empty_object() -> Value {
    json!({})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    fn event(outcome: &str, mode: &str, reserve: i64, actual: i64) -> UsageEvent {
        let value = json!({
            "schema_version": 1,
            "request_id": format!("req-{outcome}-{mode}-{reserve}-{actual}"),
            "tenant_id": Uuid::new_v4().to_string(),
            "alias": "test-model",
            "status": outcome,
            "reserve_mode": mode,
            "reserve_amount_micro": reserve,
            "charge": {"charge_cny_micro": actual, "cost_cny_micro": 0, "lines": []}
        });
        UsageEvent::parse(&value.to_string()).expect("parse")
    }

    fn steps(event: &UsageEvent) -> Vec<(&'static str, i64, i64)> {
        plan_ledger_steps(event)
            .into_iter()
            .map(|(kind, amount, frozen_delta, _, _)| (kind, amount, frozen_delta))
            .collect()
    }

    #[test]
    fn ledger_plan_covers_strict_soft_and_zero_cases() {
        assert_eq!(
            steps(&event("success", "strict", 100, 40)),
            vec![("reserve", 0, 100), ("commit", -40, -100)]
        );
        assert_eq!(
            steps(&event("error", "strict", 100, 0)),
            vec![("reserve", 0, 100), ("refund", 0, -100)]
        );
        assert_eq!(
            steps(&event("canceled", "strict", 100, 0)),
            vec![("reserve", 0, 100), ("refund", 0, -100)]
        );
        // strict 但 R=0：按 soft 处理，仅成功时 commit(-A, 0)。
        assert_eq!(
            steps(&event("success", "strict", 0, 40)),
            vec![("commit", -40, 0)]
        );
        assert_eq!(steps(&event("error", "strict", 0, 0)), vec![]);
        // soft：仅成功且有实扣时 commit(-A, 0)；非成功无账本。
        assert_eq!(
            steps(&event("success", "soft", 100, 40)),
            vec![("commit", -40, 0)]
        );
        assert_eq!(steps(&event("success", "soft", 100, 0)), vec![]);
        assert_eq!(steps(&event("error", "soft", 100, 0)), vec![]);
        // strict 成功但 A=0：reserve + commit(0, -R)，均满足 ledger CHECK。
        assert_eq!(
            steps(&event("success", "strict", 100, 0)),
            vec![("reserve", 0, 100), ("commit", 0, -100)]
        );
    }

    #[test]
    fn ledger_plan_idempotency_keys() {
        let parsed = event("success", "strict", 100, 40);
        let keys: Vec<(String, String)> = plan_ledger_steps(&parsed)
            .into_iter()
            .map(|(kind, _, _, key, _)| (kind.to_owned(), key))
            .collect();
        assert_eq!(
            keys,
            vec![
                (
                    "reserve".to_owned(),
                    format!("usage:{}:reserve", parsed.request_id)
                ),
                (
                    "commit".to_owned(),
                    format!("usage:{}:commit", parsed.request_id)
                ),
            ]
        );
    }
}
