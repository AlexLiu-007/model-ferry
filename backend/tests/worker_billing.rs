//! REQ-038 worker 账本/钱包/明细落库集成测试：
//! strict 成功/失败/取消、soft 成功/失败 → usage/attempts/items/ledger/wallet 行、不变量、幂等重放。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL`。

#![recursion_limit = "256"]

mod worker_support;

use chrono::{DateTime, Utc};
use mf_admin::worker::event::UsageEvent;
use mf_admin::worker::persist::{persist_event, PersistOutcome};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;
use worker_support as support;

#[derive(Debug, sqlx::FromRow)]
struct RequestRow {
    model: String,
    key_prefix: String,
    key_name: String,
    key_id: Option<Uuid>,
    user_id: Option<Uuid>,
    status: String,
    error_class: Option<String>,
    http_status: Option<i32>,
    prompt_tokens: i64,
    completion_tokens: i64,
    cached_input_tokens: i64,
    cache_write_tokens: i64,
    reasoning_tokens: i64,
    total_tokens: i64,
    cost_micro: i64,
    upstream_cost_micro: i64,
    currency: String,
    estimated: bool,
    ttft_ms: Option<i32>,
    duration_ms: i32,
    attempt_count: i32,
    error_message: String,
    trace_id: String,
    upstream_model: String,
    provider_code: String,
    provider_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    channel_name: String,
    upstream_request_id: String,
    upstream_ttft_ms: Option<i32>,
    queue_ms: i32,
    gateway_node: String,
    inflight_at_start: Option<i32>,
    config_revision: Option<i64>,
    pricing_currency: Option<String>,
    fx_market_rate: Option<String>,
    fx_effective_rate: Option<String>,
    fx_markup_bp: Option<i32>,
    fx_source: Option<String>,
    fx_fetched_at: Option<DateTime<Utc>>,
    entry_protocol: String,
    protocol: String,
    client_ip: String,
    user_agent: String,
    model_version: String,
    version_id: Option<Uuid>,
}

#[derive(Debug, sqlx::FromRow)]
struct ItemRow {
    item_code: String,
    alias_name: String,
    upstream_model: String,
    provider_id: Option<Uuid>,
    provider_code: String,
    provider_name: String,
    channel_id: Option<Uuid>,
    channel_name: String,
    trace_id: String,
    upstream_request_id: String,
    error_class: Option<String>,
    http_status: Option<i32>,
    upstream_error: Value,
    stream: bool,
    attempt_count: i32,
    queue_ms: i32,
    ttft_ms: Option<i32>,
    upstream_ttft_ms: Option<i32>,
    duration_ms: i32,
    upstream_duration_ms: i32,
    gateway_node: String,
    inflight_at_start: Option<i32>,
    perf: Value,
    quantity_micro: i64,
    unit: String,
    level_key: String,
    unit_price_micro: i64,
    per_units: i64,
    time_rule_key: Option<String>,
    time_multiplier_bp: i32,
    group_multiplier_bp: i32,
    pricing_currency: String,
    amount_pricing_micro: i64,
    fx_market_rate: String,
    fx_effective_rate: String,
    fx_markup_bp: i32,
    fx_source: String,
    fx_fetched_at: Option<DateTime<Utc>>,
    amount_market_cny_micro: i64,
    amount_cny_micro: i64,
    fx_cost_cny_micro: i64,
    cost_amount_pricing_micro: i64,
    cost_fx_rate: String,
    cost_amount_cny_micro: i64,
    mapping_miss: bool,
    snapshot: Value,
    entry_protocol: String,
    protocol: String,
    model_version: String,
}

#[derive(Debug, sqlx::FromRow)]
struct AttemptRow {
    attempt_index: i32,
    tenant_id: Uuid,
    key_id: Option<Uuid>,
    key_prefix: String,
    channel_id: Option<Uuid>,
    channel_name: String,
    upstream_model: String,
    status: String,
    error_class: Option<String>,
    http_status: Option<i32>,
    ttft_ms: Option<i32>,
    duration_ms: i32,
    upstream_ttft_ms: Option<i32>,
    queue_ms: i32,
    error_message: String,
    prompt_tokens: i64,
    completion_tokens: i64,
    cached_input_tokens: i64,
    cache_write_tokens: i64,
    reasoning_tokens: i64,
    total_tokens: i64,
    cost_micro: i64,
    upstream_cost_micro: i64,
    raw_usage: Value,
    perf: Value,
}

#[derive(Debug, sqlx::FromRow)]
struct LedgerRow {
    idempotency_key: String,
    kind: String,
    amount: i64,
    balance_after: i64,
    frozen_delta: i64,
    frozen_after: i64,
    ref_id: Option<String>,
    operator_type: Option<String>,
    operator_id: Option<String>,
    note: String,
}

#[allow(clippy::too_many_arguments)]
fn charge_line(
    item_code: &str,
    qty_micro: i64,
    amount_pricing: i64,
    amount_market: i64,
    amount_cny: i64,
    fx_cost: i64,
    cost_pricing: i64,
    cost_cny: i64,
) -> Value {
    json!({
        "item_code": item_code,
        "qty_micro": qty_micro,
        "unit": "token",
        "level_key": "default",
        "unit_price_micro": 600_000,
        "per_units": 1_000_000,
        "amount_pricing_micro": amount_pricing,
        "cost_amount_pricing_micro": cost_pricing,
        "time_rule_key": null,
        "time_multiplier_bp": 10000,
        "group_multiplier_bp": 10000,
        "mapping_miss": false,
        "fx_rate_id": null,
        "fx_market_rate": "7.0000000000",
        "fx_effective_rate": "7.1400000000",
        "fx_markup_bp": 200,
        "fx_source": "provider",
        "fx_fetched_at": "2026-12-27T00:00:00Z",
        "amount_market_cny_micro": amount_market,
        "amount_cny_micro": amount_cny,
        "fx_cost_cny_micro": fx_cost,
        "cost_fx_rate": "7.0000000000",
        "cost_amount_cny_micro": cost_cny,
        "snapshot": {"level": "default"}
    })
}

#[allow(clippy::too_many_arguments)]
fn build_event(
    req_id: &str,
    seed: &support::TenantSeed,
    outcome: &str,
    reserve_mode: &str,
    reserve_amount: i64,
    charge_cny: i64,
    cost_cny: i64,
    lines: Vec<Value>,
) -> Value {
    let key_id = Uuid::new_v4().to_string();
    let provider_id = Uuid::new_v4().to_string();
    let channel_id = Uuid::new_v4().to_string();
    let version_id = Uuid::new_v4().to_string();
    let trace = format!("trace-{req_id}");
    let context = json!({
        "model": "test-model",
        "upstream_model": "up-model",
        "provider_id": provider_id,
        "provider_code": "prov",
        "provider_name": "Provider One",
        "channel_id": channel_id,
        "channel_name": "channel-a",
        "trace_id": trace,
        "upstream_request_id": format!("up-req-{req_id}"),
        "error_class": Value::Null,
        "http_status": 200,
        "upstream_error": {}
    });
    let lines: Vec<Value> = lines
        .into_iter()
        .map(|mut line| {
            line["context"] = context.clone();
            line
        })
        .collect();
    let success = outcome == "success";
    let attempt_status = if success { "success" } else { "error" };
    let perf = json!({
        "chunk_count": 10,
        "max_chunk_gap_ms": 20,
        "first_chunk_ms": 90,
        "retry_count": 0,
        "bytes_in": 100,
        "bytes_out": 200,
        "client_abort": false,
        "estimated": false,
        "load_test": false,
        "attempts": [{
            "attempt_index": 1,
            "channel_id": channel_id,
            "channel_name": "channel-a",
            "upstream_model": "up-model",
            "status": attempt_status,
            "error_class": if success { Value::Null } else { json!("upstream_unavailable") },
            "http_status": if success { json!(200) } else { json!(502) },
            "error_message": if success { Value::Null } else { json!("upstream failed") },
            "ttft_ms": 90,
            "upstream_ttft_ms": 85,
            "duration_ms": 450,
            "queue_ms": 5,
            "perf": {"attempt_tokens": 10}
        }]
    });
    json!({
        "schema_version": 1,
        "request_id": req_id,
        "trace_id": trace,
        "tenant_id": seed.tenant_id,
        "key_id": key_id,
        "key_prefix": "mf-test",
        "key_name": "test-key",
        "user_id": seed.user_id,
        "alias": "test-model",
        "model": "test-model",
        "upstream_model": "up-model",
        "provider_id": provider_id,
        "provider_code": "prov",
        "provider_name": "Provider One",
        "channel_id": channel_id,
        "channel_name": "channel-a",
        "status": outcome,
        "outcome": outcome,
        "error_class": if success { Value::Null } else { json!("upstream_unavailable") },
        "http_status": if success { json!(200) } else { json!(502) },
        "upstream_request_id": format!("up-req-{req_id}"),
        "upstream_error": if success { json!({}) } else { json!({"message": "upstream failed", "type": "upstream_error"}) },
        "error": if success { Value::Null } else { json!({"message": "upstream failed"}) },
        "context": context,
        "requested_at": "2026-12-27T10:00:00Z",
        "completed_at": "2026-12-27T10:00:01Z",
        "stream": false,
        "attempt_count": 1,
        "queue_ms": 5,
        "ttft_ms": if success { json!(100) } else { Value::Null },
        "upstream_ttft_ms": 85,
        "duration_ms": 500,
        "upstream_duration_ms": 450,
        "output_tps": null,
        "gateway_node": "node-1",
        "inflight_at_start": 2,
        "perf": perf,
        "raw_usage": {
            "prompt_tokens": 1000,
            "completion_tokens": 500,
            "prompt_tokens_details": {"cached_tokens": 100, "cache_creation_tokens": 30},
            "completion_tokens_details": {"reasoning_tokens": 50},
            "total_tokens": 1500
        },
        "usage": {"prompt_tokens": 1000, "completion_tokens": 500, "total_tokens": 1500},
        "charge": {
            "alias_name": "test-model",
            "pricing_currency": "USD",
            "lines": lines,
            "total_pricing_micro": 100_000_000,
            "total_market_cny_micro": 700_000,
            "charge_cny_micro": charge_cny,
            "fx_cost_cny_micro": 140_000,
            "cost_cny_micro": cost_cny,
            "margin_cny_micro": charge_cny - cost_cny,
            "fx": {
                "market_rate": "7.0000000000",
                "effective_rate": "7.1400000000",
                "markup_bp": 200,
                "rate_id": null,
                "source": "provider",
                "fetched_at": "2026-12-27T00:00:00Z"
            },
            "flags": {"estimated": false, "incomplete": false, "mapping_miss": false},
            "level_key": "default",
            "mapping_misses": [],
            "warnings": []
        },
        "reserve_amount_micro": reserve_amount,
        "reserve_mode": reserve_mode,
        "overdraft": false,
        "config_revision": 5,
        "fx_revision": 3,
        "snapshot_hash": "hash-v1",
        "client_ip": "203.0.113.9",
        "user_agent": "codex_cli_rs/0.1",
        "entry_protocol": "openai_chat",
        "protocol": "openai_chat",
        "model_version": "v1",
        "version_id": version_id
    })
}

async fn request_row(pool: &PgPool, request_id: &str) -> RequestRow {
    sqlx::query_as(
        "SELECT model, key_prefix, key_name, key_id, user_id, status, error_class, http_status, \
                prompt_tokens, completion_tokens, cached_input_tokens, cache_write_tokens, \
                reasoning_tokens, total_tokens, cost_micro, upstream_cost_micro, currency, \
                estimated, ttft_ms, duration_ms, attempt_count, error_message, trace_id, \
                upstream_model, provider_code, provider_id, channel_id, channel_name, \
                upstream_request_id, upstream_ttft_ms, queue_ms, gateway_node, inflight_at_start, \
                config_revision, pricing_currency, fx_market_rate::text AS fx_market_rate, \
                fx_effective_rate::text AS fx_effective_rate, fx_markup_bp, fx_source, \
                fx_fetched_at, entry_protocol, protocol, client_ip, user_agent, model_version, version_id \
         FROM usage_requests WHERE request_id = $1",
    )
    .bind(request_id)
    .fetch_one(pool)
    .await
    .expect("usage_requests row")
}

async fn items(pool: &PgPool, request_id: &str) -> Vec<ItemRow> {
    sqlx::query_as(
        "SELECT item_code, alias_name, upstream_model, provider_id, provider_code, provider_name, \
                channel_id, channel_name, trace_id, upstream_request_id, error_class, http_status, \
                upstream_error, stream, attempt_count, queue_ms, ttft_ms, upstream_ttft_ms, \
                duration_ms, upstream_duration_ms, gateway_node, inflight_at_start, perf, \
                quantity_micro, unit, level_key, unit_price_micro, per_units, time_rule_key, \
                time_multiplier_bp, group_multiplier_bp, pricing_currency, amount_pricing_micro, \
                fx_market_rate::text AS fx_market_rate, fx_effective_rate::text AS fx_effective_rate, \
                fx_markup_bp, fx_source, fx_fetched_at, amount_market_cny_micro, amount_cny_micro, \
                fx_cost_cny_micro, cost_amount_pricing_micro, cost_fx_rate::text AS cost_fx_rate, \
                cost_amount_cny_micro, mapping_miss, snapshot, entry_protocol, protocol, model_version \
         FROM usage_request_items WHERE request_id = $1 ORDER BY item_code ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
    .expect("usage_request_items rows")
}

async fn attempts(pool: &PgPool, request_id: &str) -> Vec<AttemptRow> {
    sqlx::query_as(
        "SELECT attempt_index, tenant_id, key_id, key_prefix, channel_id, channel_name, \
                upstream_model, status, error_class, http_status, ttft_ms, duration_ms, \
                upstream_ttft_ms, queue_ms, error_message, prompt_tokens, completion_tokens, \
                cached_input_tokens, cache_write_tokens, reasoning_tokens, total_tokens, \
                cost_micro, upstream_cost_micro, raw_usage, perf \
         FROM usage_attempts WHERE request_id = $1 ORDER BY attempt_index ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
    .expect("usage_attempts rows")
}

async fn ledger_rows(pool: &PgPool, ref_id: &str) -> Vec<LedgerRow> {
    sqlx::query_as(
        "SELECT idempotency_key, kind, amount, balance_after, frozen_delta, frozen_after, \
                ref_id, operator_type, operator_id, note \
         FROM quota_ledger WHERE ref_id = $1 ORDER BY idempotency_key ASC",
    )
    .bind(ref_id)
    .fetch_all(pool)
    .await
    .expect("quota_ledger rows")
}

async fn assert_wallet_invariants(
    pool: &PgPool,
    wallet_id: Uuid,
    expected_balance: i64,
    expected_frozen: i64,
    expected_version: i64,
) {
    let (balance, frozen, version) = support::wallet_state(pool, wallet_id).await;
    assert_eq!(balance, expected_balance, "wallet balance");
    assert_eq!(frozen, expected_frozen, "wallet frozen");
    assert_eq!(version, expected_version, "wallet version");
    let (sum_amount, sum_frozen): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount), 0)::bigint, COALESCE(SUM(frozen_delta), 0)::bigint \
         FROM quota_ledger WHERE wallet_id = $1",
    )
    .bind(wallet_id)
    .fetch_one(pool)
    .await
    .expect("ledger sums");
    assert_eq!(balance, sum_amount, "balance == SUM(quota_ledger.amount)");
    assert_eq!(
        frozen, sum_frozen,
        "frozen == SUM(quota_ledger.frozen_delta)"
    );
}

async fn assert_request_item_invariants(pool: &PgPool, request_id: &str) {
    let (cost_micro, items_cost, upstream_cost_micro, items_upstream): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT r.cost_micro, COALESCE(SUM(i.amount_cny_micro), 0)::bigint, \
                    r.upstream_cost_micro, COALESCE(SUM(i.cost_amount_cny_micro), 0)::bigint \
             FROM usage_requests r \
             LEFT JOIN usage_request_items i ON i.request_id = r.request_id \
             WHERE r.request_id = $1 \
             GROUP BY r.request_id, r.cost_micro, r.upstream_cost_micro",
        )
        .bind(request_id)
        .fetch_one(pool)
        .await
        .expect("request invariants");
    assert_eq!(
        cost_micro, items_cost,
        "cost_micro == SUM(items.amount_cny_micro)"
    );
    assert_eq!(
        upstream_cost_micro, items_upstream,
        "upstream_cost_micro == SUM(items.cost_amount_cny_micro)"
    );
}

#[tokio::test]
async fn strict_success_persists_all_rows_and_replay_is_idempotent() {
    let Some(fixture) = support::setup_pg("billing_strict").await else {
        eprintln!("skipping worker_billing strict success test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let pool = &fixture.pool;
    let seed = support::seed_tenant(pool, "strict-success", 1_000_000, 0, 0).await;
    let request_id = "req-strict-success";
    let event_json = build_event(
        request_id,
        &seed,
        "success",
        "strict",
        1_000_000,
        840_000,
        720_000,
        vec![
            charge_line(
                "text_input",
                1_000_000,
                60_000_000,
                520_000,
                640_000,
                120_000,
                30_000_000,
                520_000,
            ),
            charge_line(
                "text_output",
                500_000,
                40_000_000,
                180_000,
                200_000,
                20_000,
                20_000_000,
                200_000,
            ),
        ],
    );
    let parsed = UsageEvent::parse(&event_json.to_string()).expect("parse event");
    assert!(parsed.warnings.is_empty(), "warnings={:?}", parsed.warnings);
    let outcome = persist_event(pool, &parsed).await.expect("persist");
    assert_eq!(
        outcome,
        PersistOutcome::Inserted {
            attempts: 1,
            items: 2,
            ledger_rows: 2
        }
    );

    let request = request_row(pool, request_id).await;
    assert_eq!(request.model, "test-model");
    assert_eq!(request.key_prefix, "mf-test");
    assert_eq!(request.key_name, "test-key");
    assert_eq!(request.status, "success");
    assert_eq!(request.error_class, None);
    assert_eq!(request.http_status, Some(200));
    assert_eq!(request.prompt_tokens, 1000);
    assert_eq!(request.completion_tokens, 500);
    assert_eq!(request.cached_input_tokens, 100);
    assert_eq!(request.cache_write_tokens, 30);
    assert_eq!(request.reasoning_tokens, 50);
    assert_eq!(request.total_tokens, 1500);
    assert_eq!(request.cost_micro, 840_000);
    assert_eq!(request.upstream_cost_micro, 720_000);
    assert_eq!(request.currency, "CNY");
    assert!(!request.estimated);
    assert_eq!(request.ttft_ms, Some(100));
    assert_eq!(request.upstream_ttft_ms, Some(85));
    assert_eq!(request.duration_ms, 500);
    assert_eq!(request.attempt_count, 1);
    assert_eq!(request.queue_ms, 5);
    assert_eq!(request.trace_id, format!("trace-{request_id}"));
    assert_eq!(request.upstream_model, "up-model");
    assert_eq!(request.provider_code, "prov");
    assert_eq!(request.channel_name, "channel-a");
    assert_eq!(
        request.channel_id,
        Some(parsed.channel_id.expect("channel id"))
    );
    assert_eq!(request.provider_id, parsed.provider_id);
    assert!(request.channel_id.is_some());
    assert!(request.provider_id.is_some());
    assert_eq!(request.upstream_request_id, format!("up-req-{request_id}"));
    assert_eq!(request.gateway_node, "node-1");
    assert_eq!(request.inflight_at_start, Some(2));
    assert_eq!(request.config_revision, Some(5));
    assert_eq!(request.pricing_currency.as_deref(), Some("USD"));
    assert_eq!(request.fx_market_rate.as_deref(), Some("7.0000000000"));
    assert_eq!(request.fx_effective_rate.as_deref(), Some("7.1400000000"));
    assert_eq!(request.fx_markup_bp, Some(200));
    assert_eq!(request.fx_source.as_deref(), Some("provider"));
    assert!(request.fx_fetched_at.is_some());
    assert_eq!(request.entry_protocol, "openai_chat");
    assert_eq!(request.protocol, "openai_chat");
    assert_eq!(request.client_ip, "203.0.113.9");
    assert_eq!(request.user_agent, "codex_cli_rs/0.1");
    assert_eq!(request.model_version, "v1");
    assert!(request.version_id.is_some());
    assert_eq!(request.user_id, Some(seed.user_id));
    assert_eq!(request.key_id, parsed.key_id);
    assert_eq!(request.error_message, "");

    let attempt_rows = attempts(pool, request_id).await;
    assert_eq!(attempt_rows.len(), 1);
    let attempt = &attempt_rows[0];
    assert_eq!(attempt.attempt_index, 1);
    assert_eq!(attempt.tenant_id, seed.tenant_id);
    assert_eq!(attempt.key_id, parsed.key_id);
    assert_eq!(attempt.key_prefix, "mf-test");
    assert_eq!(attempt.channel_id, parsed.channel_id);
    assert_eq!(attempt.channel_name, "channel-a");
    assert_eq!(attempt.upstream_model, "up-model");
    assert_eq!(attempt.status, "success");
    assert_eq!(attempt.error_class, None);
    assert_eq!(attempt.http_status, Some(200));
    assert_eq!(attempt.ttft_ms, Some(90));
    assert_eq!(attempt.upstream_ttft_ms, Some(85));
    assert_eq!(attempt.duration_ms, 450);
    assert_eq!(attempt.queue_ms, 5);
    assert_eq!(attempt.error_message, "");
    assert_eq!(attempt.prompt_tokens, 1000);
    assert_eq!(attempt.completion_tokens, 500);
    assert_eq!(attempt.cached_input_tokens, 100);
    assert_eq!(attempt.cache_write_tokens, 30);
    assert_eq!(attempt.reasoning_tokens, 50);
    assert_eq!(attempt.total_tokens, 1500);
    assert_eq!(attempt.cost_micro, 840_000);
    assert_eq!(attempt.upstream_cost_micro, 720_000);
    assert_eq!(attempt.raw_usage, parsed.raw_usage);
    assert_eq!(attempt.perf, json!({"attempt_tokens": 10}));

    let item_rows = items(pool, request_id).await;
    assert_eq!(item_rows.len(), 2);
    assert_eq!(item_rows[0].item_code, "text_input");
    assert_eq!(item_rows[1].item_code, "text_output");
    let input = &item_rows[0];
    assert_eq!(input.alias_name, "test-model");
    assert_eq!(input.upstream_model, "up-model");
    assert_eq!(input.provider_code, "prov");
    assert_eq!(input.provider_name, "Provider One");
    assert_eq!(input.channel_name, "channel-a");
    assert_eq!(input.trace_id, format!("trace-{request_id}"));
    assert_eq!(input.upstream_request_id, format!("up-req-{request_id}"));
    assert_eq!(input.channel_id, parsed.channel_id);
    assert_eq!(input.provider_id, parsed.provider_id);
    assert_eq!(input.error_class, None);
    assert_eq!(input.http_status, Some(200));
    assert_eq!(input.upstream_error, json!({}));
    assert!(!input.stream);
    assert_eq!(input.attempt_count, 1);
    assert_eq!(input.queue_ms, 5);
    assert_eq!(input.ttft_ms, Some(100));
    assert_eq!(input.upstream_ttft_ms, Some(85));
    assert_eq!(input.duration_ms, 500);
    assert_eq!(input.upstream_duration_ms, 450);
    assert_eq!(input.gateway_node, "node-1");
    assert_eq!(input.inflight_at_start, Some(2));
    assert_eq!(input.perf["attempts"][0]["status"], "success");
    assert_eq!(input.quantity_micro, 1_000_000);
    assert_eq!(input.unit, "token");
    assert_eq!(input.level_key, "default");
    assert_eq!(input.unit_price_micro, 600_000);
    assert_eq!(input.per_units, 1_000_000);
    assert_eq!(input.time_rule_key, None);
    assert_eq!(input.time_multiplier_bp, 10_000);
    assert_eq!(input.group_multiplier_bp, 10_000);
    assert_eq!(input.pricing_currency, "USD");
    assert_eq!(input.amount_pricing_micro, 60_000_000);
    assert_eq!(input.fx_market_rate, "7.0000000000");
    assert_eq!(input.fx_effective_rate, "7.1400000000");
    assert_eq!(input.fx_markup_bp, 200);
    assert_eq!(input.fx_source, "provider");
    assert!(input.fx_fetched_at.is_some());
    assert_eq!(input.amount_market_cny_micro, 520_000);
    assert_eq!(input.amount_cny_micro, 640_000);
    assert_eq!(input.fx_cost_cny_micro, 120_000);
    assert_eq!(input.cost_amount_pricing_micro, 30_000_000);
    assert_eq!(input.cost_fx_rate, "7.0000000000");
    assert_eq!(input.cost_amount_cny_micro, 520_000);
    assert!(!input.mapping_miss);
    assert_eq!(input.snapshot, json!({"level": "default"}));
    assert_eq!(input.entry_protocol, "openai_chat");
    assert_eq!(input.protocol, "openai_chat");
    assert_eq!(input.model_version, "v1");

    let ledger = ledger_rows(pool, request_id).await;
    assert_eq!(ledger.len(), 2);
    let reserve = ledger
        .iter()
        .find(|row| row.kind == "reserve")
        .expect("reserve row");
    assert_eq!(
        reserve.idempotency_key,
        format!("usage:{request_id}:reserve")
    );
    assert_eq!(reserve.amount, 0);
    assert_eq!(reserve.balance_after, 1_000_000);
    assert_eq!(reserve.frozen_delta, 1_000_000);
    assert_eq!(reserve.frozen_after, 1_000_000);
    assert_eq!(reserve.ref_id.as_deref(), Some(request_id));
    assert_eq!(reserve.operator_type.as_deref(), Some("system"));
    assert_eq!(reserve.operator_id.as_deref(), Some("mf-worker"));
    assert_eq!(reserve.note, "usage reserve");
    let commit = ledger
        .iter()
        .find(|row| row.kind == "commit")
        .expect("commit row");
    assert_eq!(commit.idempotency_key, format!("usage:{request_id}:commit"));
    assert_eq!(commit.amount, -840_000);
    assert_eq!(commit.balance_after, 160_000);
    assert_eq!(commit.frozen_delta, -1_000_000);
    assert_eq!(commit.frozen_after, 0);
    assert_eq!(commit.note, "usage commit");

    assert_wallet_invariants(pool, seed.wallet_id, 160_000, 0, 1).await;
    assert_request_item_invariants(pool, request_id).await;

    // 重复事件：直接 Duplicate，各表行数与钱包不变。
    let replay = persist_event(pool, &parsed).await.expect("replay");
    assert_eq!(replay, PersistOutcome::Duplicate);
    let (requests, attempts_count, items_count, ledger_count): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM usage_requests WHERE request_id = $1), \
                (SELECT count(*) FROM usage_attempts WHERE request_id = $1), \
                (SELECT count(*) FROM usage_request_items WHERE request_id = $1), \
                (SELECT count(*) FROM quota_ledger WHERE ref_id = $1)",
        )
        .bind(request_id)
        .fetch_one(pool)
        .await
        .expect("counts after replay");
    assert_eq!(
        (requests, attempts_count, items_count, ledger_count),
        (1, 1, 2, 2)
    );
    assert_wallet_invariants(pool, seed.wallet_id, 160_000, 0, 1).await;

    fixture.cleanup().await;
}

#[tokio::test]
async fn strict_error_and_canceled_refund_only() {
    let Some(fixture) = support::setup_pg("billing_refund").await else {
        eprintln!("skipping worker_billing refund test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let pool = &fixture.pool;
    for outcome in ["error", "canceled"] {
        let slug = format!("strict-{outcome}");
        let seed = support::seed_tenant(pool, &slug, 1_000_000, 0, 0).await;
        let request_id = format!("req-strict-{outcome}");
        let mut event_json = build_event(
            &request_id,
            &seed,
            outcome,
            "strict",
            500_000,
            0,
            0,
            vec![charge_line("text_input", 0, 0, 0, 0, 0, 0, 0)],
        );
        event_json["charge"]["lines"][0]["context"]["error_class"] = json!("upstream_unavailable");
        event_json["charge"]["lines"][0]["context"]["http_status"] = json!(502);
        event_json["charge"]["lines"][0]["context"]["upstream_error"] =
            json!({"message": "boom", "code": 502});
        let parsed = UsageEvent::parse(&event_json.to_string()).expect("parse event");
        let persisted = persist_event(pool, &parsed).await.expect("persist");
        assert_eq!(
            persisted,
            PersistOutcome::Inserted {
                attempts: 1,
                items: 1,
                ledger_rows: 2
            }
        );

        let request = request_row(pool, &request_id).await;
        assert_eq!(request.status, outcome);
        assert_eq!(request.error_class.as_deref(), Some("upstream_unavailable"));
        assert_eq!(request.http_status, Some(502));
        assert_eq!(request.error_message, "upstream failed");
        assert_eq!(request.cost_micro, 0);
        assert_eq!(request.upstream_cost_micro, 0);
        assert_eq!(request.ttft_ms, None);

        let attempt_rows = attempts(pool, &request_id).await;
        assert_eq!(attempt_rows.len(), 1);
        let attempt = &attempt_rows[0];
        assert_eq!(attempt.status, "error");
        assert_eq!(attempt.prompt_tokens, 0);
        assert_eq!(attempt.completion_tokens, 0);
        assert_eq!(attempt.total_tokens, 0);
        assert_eq!(attempt.cost_micro, 0);
        assert_eq!(attempt.upstream_cost_micro, 0);
        assert_eq!(attempt.raw_usage, json!({}));

        let item_rows = items(pool, &request_id).await;
        assert_eq!(item_rows.len(), 1);
        assert_eq!(
            item_rows[0].error_class.as_deref(),
            Some("upstream_unavailable")
        );
        assert_eq!(item_rows[0].http_status, Some(502));
        assert_eq!(
            item_rows[0].upstream_error,
            json!({"message": "boom", "code": 502})
        );

        let ledger = ledger_rows(pool, &request_id).await;
        assert_eq!(ledger.len(), 2);
        assert!(ledger.iter().all(|row| row.kind != "commit"));
        let reserve = ledger
            .iter()
            .find(|row| row.kind == "reserve")
            .expect("reserve row");
        assert_eq!(
            reserve.idempotency_key,
            format!("usage:{request_id}:reserve")
        );
        assert_eq!(
            (
                reserve.amount,
                reserve.frozen_delta,
                reserve.balance_after,
                reserve.frozen_after
            ),
            (0, 500_000, 1_000_000, 500_000)
        );
        let refund = ledger
            .iter()
            .find(|row| row.kind == "refund")
            .expect("refund row");
        assert_eq!(refund.idempotency_key, format!("usage:{request_id}:refund"));
        assert_eq!(
            (
                refund.amount,
                refund.frozen_delta,
                refund.balance_after,
                refund.frozen_after
            ),
            (0, -500_000, 1_000_000, 0)
        );

        assert_wallet_invariants(pool, seed.wallet_id, 1_000_000, 0, 1).await;
        assert_request_item_invariants(pool, &request_id).await;

        let replay = persist_event(pool, &parsed).await.expect("replay");
        assert_eq!(replay, PersistOutcome::Duplicate);
        assert_wallet_invariants(pool, seed.wallet_id, 1_000_000, 0, 1).await;
    }
    fixture.cleanup().await;
}

#[tokio::test]
async fn soft_success_commits_only_and_soft_error_has_no_ledger() {
    let Some(fixture) = support::setup_pg("billing_soft").await else {
        eprintln!("skipping worker_billing soft test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let pool = &fixture.pool;

    // soft 成功：仅 commit（frozen 0），忽略 R。
    let seed = support::seed_tenant(pool, "soft-success", 1_000_000, 0, 0).await;
    let request_id = "req-soft-success";
    let event_json = build_event(
        request_id,
        &seed,
        "success",
        "soft",
        400_000,
        300_000,
        200_000,
        vec![charge_line(
            "text_input",
            1_000_000,
            25_000_000,
            250_000,
            300_000,
            50_000,
            15_000_000,
            200_000,
        )],
    );
    let parsed = UsageEvent::parse(&event_json.to_string()).expect("parse event");
    let persisted = persist_event(pool, &parsed)
        .await
        .expect("persist soft success");
    assert_eq!(
        persisted,
        PersistOutcome::Inserted {
            attempts: 1,
            items: 1,
            ledger_rows: 1
        }
    );
    let ledger = ledger_rows(pool, request_id).await;
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0].kind, "commit");
    assert_eq!(
        ledger[0].idempotency_key,
        format!("usage:{request_id}:commit")
    );
    assert_eq!(ledger[0].amount, -300_000);
    assert_eq!(ledger[0].balance_after, 700_000);
    assert_eq!(ledger[0].frozen_delta, 0);
    assert_eq!(ledger[0].frozen_after, 0);
    assert_wallet_invariants(pool, seed.wallet_id, 700_000, 0, 1).await;
    assert_request_item_invariants(pool, request_id).await;

    // soft 失败：无账本、钱包不变。
    let error_seed = support::seed_tenant(pool, "soft-error", 1_000_000, 0, 0).await;
    let error_request_id = "req-soft-error";
    let error_json = build_event(
        error_request_id,
        &error_seed,
        "error",
        "soft",
        400_000,
        0,
        0,
        Vec::new(),
    );
    let parsed_error = UsageEvent::parse(&error_json.to_string()).expect("parse error event");
    let persisted_error = persist_event(pool, &parsed_error)
        .await
        .expect("persist soft error");
    assert_eq!(
        persisted_error,
        PersistOutcome::Inserted {
            attempts: 1,
            items: 0,
            ledger_rows: 0
        }
    );
    let error_ledger = ledger_rows(pool, error_request_id).await;
    assert!(error_ledger.is_empty());
    assert_wallet_invariants(pool, error_seed.wallet_id, 1_000_000, 0, 0).await;
    let error_request = request_row(pool, error_request_id).await;
    assert_eq!(error_request.status, "error");
    assert_eq!(error_request.cost_micro, 0);
    assert_request_item_invariants(pool, error_request_id).await;

    fixture.cleanup().await;
}
