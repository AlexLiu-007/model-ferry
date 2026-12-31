//! REQ-038 worker FX 集成测试：迁移 0043 fx_state、mock HTTP 抓取、手动覆盖、加价重算、
//! revision 递增、Redis mf-fx:current、失败保留旧值、stale 告警、空态。
//! 需要 PostgreSQL（`MF_TEST_DATABASE_URL`）与 Redis（`MF_TEST_REDIS_URL`/`REDIS_URL`，默认 6380）。

#![recursion_limit = "256"]

mod worker_support;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use mf_admin::worker::fx::{FxRunner, FX_CURRENT_KEY};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use uuid::Uuid;
use worker_support as support;

#[derive(Clone)]
enum MockMode {
    Json(Value),
    Status(u16),
    Slow(u64, Value),
}

#[derive(Clone)]
struct MockState {
    mode: Arc<Mutex<MockMode>>,
}

struct MockServer {
    state: MockState,
    url: String,
}

impl MockServer {
    fn set(&self, mode: MockMode) {
        *self.state.mode.lock().expect("mock lock") = mode;
    }
}

async fn mock_handler(State(state): State<MockState>) -> Response {
    let mode = state.mode.lock().expect("mock lock").clone();
    match mode {
        MockMode::Json(value) => (StatusCode::OK, Json(value)).into_response(),
        MockMode::Status(code) => (
            StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            "mock failure",
        )
            .into_response(),
        MockMode::Slow(millis, value) => {
            tokio::time::sleep(Duration::from_millis(millis)).await;
            (StatusCode::OK, Json(value)).into_response()
        }
    }
}

async fn spawn_mock() -> MockServer {
    let state = MockState {
        mode: Arc::new(Mutex::new(MockMode::Json(json!({})))),
    };
    let app = Router::new()
        .route("/v6/latest/USD", get(mock_handler))
        .with_state(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
    let addr = listener.local_addr().expect("mock addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    MockServer {
        state,
        url: format!("http://{addr}/v6/latest/USD"),
    }
}

async fn set_fx_settings(
    pool: &PgPool,
    provider_url: &str,
    markup: Value,
    manual: Value,
    refresh_seconds: i64,
    stale_seconds: i64,
) {
    support::upsert_setting(pool, "fx_provider_url", json!(provider_url)).await;
    support::upsert_setting(pool, "fx_markup", markup).await;
    support::upsert_setting(pool, "fx_manual_rates", manual).await;
    support::upsert_setting(pool, "fx_refresh_seconds", json!(refresh_seconds)).await;
    support::upsert_setting(pool, "fx_stale_seconds", json!(stale_seconds)).await;
}

#[derive(Debug, sqlx::FromRow)]
struct FxRow {
    id: Uuid,
    base_currency: String,
    quote_currency: String,
    market_rate: String,
    markup_bp: i32,
    effective_rate: String,
    source: String,
    fetched_at: DateTime<Utc>,
}

async fn latest_rate(pool: &PgPool, currency: &str) -> FxRow {
    sqlx::query_as(
        "SELECT id, base_currency, quote_currency, market_rate::text AS market_rate, markup_bp, \
                effective_rate::text AS effective_rate, source, fetched_at \
         FROM fx_rates WHERE base_currency = $1 AND quote_currency = 'CNY' \
         ORDER BY fetched_at DESC, created_at DESC, id DESC LIMIT 1",
    )
    .bind(currency)
    .fetch_one(pool)
    .await
    .expect("latest fx row")
}

async fn count_rates(pool: &PgPool, currency: Option<&str>) -> i64 {
    match currency {
        Some(currency) => {
            sqlx::query_scalar("SELECT count(*) FROM fx_rates WHERE base_currency = $1")
                .bind(currency)
                .fetch_one(pool)
                .await
                .expect("count fx_rates by currency")
        }
        None => sqlx::query_scalar("SELECT count(*) FROM fx_rates")
            .fetch_one(pool)
            .await
            .expect("count fx_rates"),
    }
}

async fn fx_state_revision(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT revision FROM fx_state WHERE id = 1")
        .fetch_one(pool)
        .await
        .expect("fx_state revision")
}

async fn hget(client: &redis::Client, key: &str, field: &str) -> Option<String> {
    let mut conn = client
        .get_multiplexed_async_connection()
        .await
        .expect("redis conn");
    redis::cmd("HGET")
        .arg(key)
        .arg(field)
        .query_async::<Option<String>>(&mut conn)
        .await
        .expect("HGET")
}

async fn current_hash_json(client: &redis::Client, currency: &str) -> Option<Value> {
    let raw = hget(client, FX_CURRENT_KEY, currency).await?;
    Some(serde_json::from_str(&raw).expect("mf-fx:current json"))
}

fn valid_provider_rates() -> Value {
    json!({
        "result": "success",
        "base_code": "USD",
        "rates": {"USD": 1, "CNY": 7.1, "EUR": 0.9, "JPY": 150}
    })
}

#[tokio::test]
async fn fx_fetch_markup_recalc_manual_override_failure_and_stale() {
    let Some(fixture) = support::setup_pg("fx_main").await else {
        eprintln!("skipping worker_fx main test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_fx main test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mock = spawn_mock().await;
    mock.set(MockMode::Json(valid_provider_rates()));
    set_fx_settings(
        pool,
        &mock.url,
        json!({"default_bp": 200, "by_currency": {}}),
        json!({}),
        600,
        3600,
    )
    .await;

    let mut runner = FxRunner::new(2).expect("runner");

    // 1) 抓取：fx_rates 新增各币种行 + revision 1 + Redis mf-fx:current。
    let first = runner.run_once(pool, redis).await.expect("first run");
    assert!(first.fetched);
    assert!(!first.fetch_failed);
    assert!(!first.recalculated);
    assert_eq!(first.rows_written, 3);
    assert_eq!(first.revision, Some(1));
    assert_eq!(fx_state_revision(pool).await, 1);
    assert_eq!(count_rates(pool, None).await, 3);
    assert_eq!(count_rates(pool, Some("CNY")).await, 0);

    let usd = latest_rate(pool, "USD").await;
    assert_eq!(usd.base_currency, "USD");
    assert!(usd.fetched_at <= Utc::now());
    assert_eq!(usd.quote_currency, "CNY");
    assert_eq!(usd.market_rate, "7.1000000000");
    assert_eq!(usd.markup_bp, 200);
    assert_eq!(usd.effective_rate, "7.2420000000");
    assert_eq!(usd.source, "provider");
    let eur = latest_rate(pool, "EUR").await;
    assert_eq!(eur.market_rate, "7.8888888889");
    assert_eq!(eur.source, "provider");
    let jpy = latest_rate(pool, "JPY").await;
    assert_eq!(jpy.market_rate, "0.0473333333");
    assert_eq!(jpy.source, "provider");

    let cached_usd = current_hash_json(redis, "USD")
        .await
        .expect("redis USD hash");
    assert_eq!(cached_usd["market_rate"], "7.1000000000");
    assert_eq!(cached_usd["markup_bp"], 200);
    assert_eq!(cached_usd["effective_rate"], "7.2420000000");
    assert_eq!(cached_usd["source"], "provider");
    assert_eq!(cached_usd["rate_id"], usd.id.to_string());
    assert!(cached_usd["fetched_at"].as_str().is_some());
    assert!(current_hash_json(redis, "EUR").await.is_some());

    // 2) 修改 fx_markup → 不重抓，追加 settings-recalc 行，revision 2。
    support::upsert_setting(
        pool,
        "fx_markup",
        json!({"default_bp": 300, "by_currency": {}}),
    )
    .await;
    let second = runner.run_once(pool, redis).await.expect("second run");
    assert!(!second.fetched);
    assert!(!second.fetch_failed);
    assert!(second.recalculated);
    assert_eq!(second.revision, Some(2));
    assert_eq!(second.rows_written, 3);
    assert_eq!(fx_state_revision(pool).await, 2);
    assert_eq!(count_rates(pool, Some("USD")).await, 2);
    assert_eq!(count_rates(pool, None).await, 6);
    let usd = latest_rate(pool, "USD").await;
    assert_eq!(usd.market_rate, "7.1000000000");
    assert_eq!(usd.markup_bp, 300);
    assert_eq!(usd.effective_rate, "7.3130000000");
    assert_eq!(usd.source, "settings-recalc");
    let cached_usd = current_hash_json(redis, "USD")
        .await
        .expect("redis USD hash");
    assert_eq!(cached_usd["markup_bp"], 300);
    assert_eq!(cached_usd["effective_rate"], "7.3130000000");
    assert_eq!(cached_usd["source"], "settings-recalc");

    // 3) 手动覆盖 fx_manual_rates USD=7.0 → market 7.0、source manual、revision 3。
    support::upsert_setting(pool, "fx_manual_rates", json!({"USD": 7.0})).await;
    let third = runner.run_once(pool, redis).await.expect("third run");
    assert!(!third.fetched);
    assert!(third.recalculated);
    assert_eq!(third.revision, Some(3));
    assert_eq!(fx_state_revision(pool).await, 3);
    let usd = latest_rate(pool, "USD").await;
    assert_eq!(usd.market_rate, "7.0000000000");
    assert_eq!(usd.source, "manual");
    assert_eq!(usd.markup_bp, 300);
    assert_eq!(usd.effective_rate, "7.2100000000");
    assert_eq!(count_rates(pool, Some("USD")).await, 3);
    let cached_usd = current_hash_json(redis, "USD")
        .await
        .expect("redis USD hash");
    assert_eq!(cached_usd["market_rate"], "7.0000000000");
    assert_eq!(cached_usd["source"], "manual");
    assert_eq!(cached_usd["effective_rate"], "7.2100000000");
    assert_eq!(cached_usd["rate_id"], usd.id.to_string());

    // 4) 源失败 + stale：保留旧行、revision 不变、告警。
    mock.set(MockMode::Status(500));
    support::upsert_setting(pool, "fx_stale_seconds", json!(60)).await;
    sqlx::query(
        "UPDATE fx_rates SET fetched_at = now() - interval '2 hours' WHERE source = 'provider'",
    )
    .execute(pool)
    .await
    .expect("age provider rows");
    let rows_before = count_rates(pool, None).await;
    let failure = runner.run_once(pool, redis).await.expect("failure run");
    assert!(!failure.fetched);
    assert!(failure.fetch_failed);
    assert!(!failure.recalculated);
    assert_eq!(failure.rows_written, 0);
    assert_eq!(failure.revision, None);
    assert!(failure.stale);
    assert!(failure.stale_warned);
    assert!(!failure.warnings.is_empty());
    assert_eq!(count_rates(pool, None).await, rows_before);
    assert_eq!(fx_state_revision(pool).await, 3);
    let usd_after_failure = latest_rate(pool, "USD").await;
    assert_eq!(usd_after_failure.market_rate, "7.0000000000");
    assert_eq!(usd_after_failure.source, "manual");
    assert_eq!(usd_after_failure.markup_bp, 300);

    // 5) stale 告警按周期节流：紧接着再跑一次，仍然 stale 但不再重复告警。
    let repeated = runner.run_once(pool, redis).await.expect("throttle run");
    assert!(repeated.fetch_failed);
    assert!(repeated.stale);
    assert!(!repeated.stale_warned);
    assert_eq!(fx_state_revision(pool).await, 3);
    assert_eq!(count_rates(pool, None).await, rows_before);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn fx_empty_state_invalid_payloads_and_manual_only_without_url() {
    let Some(fixture) = support::setup_pg("fx_edge").await else {
        eprintln!("skipping worker_fx edge test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_fx edge test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mock = spawn_mock().await;

    // 无 URL 且无手动 → 空态不写。
    set_fx_settings(pool, "", json!({"default_bp": 200}), json!({}), 600, 3600).await;
    let mut runner = FxRunner::new(2).expect("runner");
    let empty = runner.run_once(pool, redis).await.expect("empty run");
    assert!(!empty.fetched);
    assert!(!empty.fetch_failed);
    assert!(!empty.recalculated);
    assert_eq!(empty.rows_written, 0);
    assert_eq!(empty.revision, None);
    assert_eq!(count_rates(pool, None).await, 0);
    assert_eq!(fx_state_revision(pool).await, 0);
    assert!(hget(redis, FX_CURRENT_KEY, "USD").await.is_none());

    // 配置 URL 但响应非法：result!="success" / base 非 USD / 缺 rates.CNY。
    set_fx_settings(
        pool,
        &mock.url,
        json!({"default_bp": 200}),
        json!({}),
        600,
        3600,
    )
    .await;
    for invalid in [
        json!({"result": "error", "base_code": "USD", "rates": {"CNY": 7.1}}),
        json!({"result": "success", "base_code": "EUR", "rates": {"CNY": 7.1}}),
        json!({"result": "success", "base_code": "USD", "rates": {"USD": 1}}),
        json!({"result": "success", "base": "JPY", "rates": {"CNY": 7.1}}),
    ] {
        mock.set(MockMode::Json(invalid.clone()));
        let outcome = runner.run_once(pool, redis).await.expect("invalid run");
        assert!(
            outcome.fetch_failed,
            "payload should be rejected: {invalid}"
        );
        assert!(!outcome.fetched);
        assert_eq!(outcome.rows_written, 0);
        assert_eq!(count_rates(pool, None).await, 0);
        assert_eq!(fx_state_revision(pool).await, 0);
    }

    // 无 URL 但配置手动汇率 → 重算写入手动汇率行（source=manual）。
    support::upsert_setting(pool, "fx_provider_url", json!("")).await;
    support::upsert_setting(pool, "fx_manual_rates", json!({"USD": 7.0})).await;
    let manual = runner.run_once(pool, redis).await.expect("manual run");
    assert!(manual.recalculated);
    assert_eq!(manual.revision, Some(1));
    assert_eq!(manual.rows_written, 1);
    let usd = latest_rate(pool, "USD").await;
    assert_eq!(usd.market_rate, "7.0000000000");
    assert_eq!(usd.markup_bp, 200);
    assert_eq!(usd.effective_rate, "7.1400000000");
    assert_eq!(usd.source, "manual");
    assert_eq!(fx_state_revision(pool).await, 1);
    let cached = current_hash_json(redis, "USD")
        .await
        .expect("redis USD hash");
    assert_eq!(cached["market_rate"], "7.0000000000");
    assert_eq!(cached["source"], "manual");

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn fx_http_timeout_preserves_existing_rates() {
    let Some(fixture) = support::setup_pg("fx_timeout").await else {
        eprintln!("skipping worker_fx timeout test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_fx timeout test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mock = spawn_mock().await;
    mock.set(MockMode::Slow(1500, valid_provider_rates()));

    // 预置旧汇率与 revision。
    sqlx::query(
        "INSERT INTO fx_rates (base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at, created_at) \
         VALUES ('USD', 'CNY', 7.1000000000, 200, 7.2420000000, 'provider', now() - interval '2 hours', now() - interval '2 hours')",
    )
    .execute(pool)
    .await
    .expect("seed old fx rate");
    sqlx::query("UPDATE fx_state SET revision = 5 WHERE id = 1")
        .execute(pool)
        .await
        .expect("seed fx revision");
    set_fx_settings(
        pool,
        &mock.url,
        json!({"default_bp": 200}),
        json!({}),
        600,
        60,
    )
    .await;

    let mut runner = FxRunner::new(1).expect("runner with 1s timeout");
    let outcome = runner.run_once(pool, redis).await.expect("timeout run");
    assert!(outcome.fetch_failed);
    assert!(!outcome.fetched);
    assert!(outcome.stale);
    assert!(outcome.stale_warned);
    assert_eq!(fx_state_revision(pool).await, 5);
    assert_eq!(count_rates(pool, None).await, 1);
    let usd = latest_rate(pool, "USD").await;
    assert_eq!(usd.effective_rate, "7.2420000000");
    assert_eq!(usd.source, "provider");

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

async fn table_comment(pool: &PgPool, table: &str) -> Option<String> {
    sqlx::query_scalar("SELECT obj_description($1::regclass, 'pg_class')")
        .bind(format!("public.{table}"))
        .fetch_one(pool)
        .await
        .expect("table comment")
}

#[tokio::test]
async fn migration_0043_fx_state_idempotent_and_gateway_fx_revision_reads_it() {
    let Some(fixture) = support::setup_pg("fx_migration").await else {
        eprintln!("skipping worker_fx migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let pool = &fixture.pool;

    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(pool)
            .await
            .expect("migration versions");
    assert_eq!(versions, (1..=57).collect::<Vec<i64>>());

    let state_rows: Vec<(i32, i64)> =
        sqlx::query_as("SELECT id, revision FROM fx_state ORDER BY id")
            .fetch_all(pool)
            .await
            .expect("fx_state rows");
    assert_eq!(state_rows, vec![(1, 0)]);
    let comment = table_comment(pool, "fx_state").await.unwrap_or_default();
    assert!(comment.contains("汇率"), "comment={comment}");
    for column in ["id", "revision", "updated_at"] {
        let column_comment: Option<String> = sqlx::query_scalar(
            "SELECT col_description('public.fx_state'::regclass, attnum) \
             FROM pg_attribute WHERE attrelid = 'public.fx_state'::regclass AND attname = $1",
        )
        .bind(column)
        .fetch_one(pool)
        .await
        .expect("column comment");
        assert!(
            column_comment.is_some_and(|text| !text.trim().is_empty()),
            "missing comment on fx_state.{column}"
        );
    }
    // CHECK (id = 1) 拒绝第二行。
    assert!(
        sqlx::query("INSERT INTO fx_state (id, revision) VALUES (2, 0)")
            .execute(pool)
            .await
            .is_err()
    );

    // 网关快照 fx_revision 读取 fx_state.revision（无行时 0）。
    sqlx::query("UPDATE fx_state SET revision = 7 WHERE id = 1")
        .execute(pool)
        .await
        .expect("bump revision");
    let revision = mf_admin::modules::gateway::repository::fx_revision(pool)
        .await
        .expect("gateway fx_revision");
    assert_eq!(revision, 7);
    sqlx::query("DELETE FROM fx_state WHERE id = 1")
        .execute(pool)
        .await
        .expect("delete fx_state row");
    let revision = mf_admin::modules::gateway::repository::fx_revision(pool)
        .await
        .expect("gateway fx_revision without row");
    assert_eq!(revision, 0);

    // 0043 原文重跑 ×2 幂等：不覆盖已有 revision、只保留单行。
    sqlx::query("INSERT INTO fx_state (id, revision) VALUES (1, 9) ON CONFLICT (id) DO NOTHING")
        .execute(pool)
        .await
        .expect("seed revision 9");
    let migration_sql = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations/0043_fx_state.sql"),
    )
    .expect("read 0043");
    for _ in 0..2 {
        sqlx::raw_sql(&migration_sql)
            .execute(pool)
            .await
            .expect("rerun 0043");
    }
    let state_rows: Vec<(i32, i64)> =
        sqlx::query_as("SELECT id, revision FROM fx_state ORDER BY id")
            .fetch_all(pool)
            .await
            .expect("fx_state rows after rerun");
    assert_eq!(state_rows, vec![(1, 9)]);

    fixture.cleanup().await;
}
