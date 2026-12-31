//! REQ-038 后端集成测试：管理端用量请求详情扩展（请求级链路/FX/性能字段、扣费明细 items、
//! 上游尝试扩展字段）及门户详情兼容回归。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::str::FromStr;
use tower::ServiceExt;
use uuid::Uuid;

const JWT_SECRET: &str = "test-only-jwt-secret-0123456789abcdef";
const FX_RATE_ID: &str = "11111111-1111-1111-1111-111111111111";
const CHANNEL_ID: &str = "22222222-2222-2222-2222-222222222222";
const PROVIDER_ID: &str = "33333333-3333-3333-3333-333333333333";
const VERSION_ID: &str = "44444444-4444-4444-4444-444444444444";

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
}

fn isolated_state(maintenance: &str, db_name: &str) -> AppState {
    let isolated = with_database(maintenance, db_name);
    let config = Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(isolated.clone()),
        "JWT_SECRET" => Some(JWT_SECRET.to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&isolated, None, Some(4)).expect("pools");
    AppState::new(pools, config).expect("state")
}

async fn setup() -> (PgPool, axum::Router, String, String) {
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let db_name = format!("mf_req038_detail_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&maintenance)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(&maintenance)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    (pool, app, maintenance, db_name)
}

async fn cleanup(maintenance: &str, pool: PgPool, db_name: &str) {
    pool.close().await;
    if let Ok(admin) = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance)
        .await
    {
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS \"{db_name}\" WITH (FORCE)"
        ))
        .execute(&admin)
        .await;
        admin.close().await;
    }
}

async fn issue_admin_token(pool: &PgPool, username: &str) -> String {
    let admin_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (username, email, password_hash, display_name, role) \
         VALUES ($1, $2, 'phc', 'Test', 'admin') RETURNING id",
    )
    .bind(username)
    .bind(format!("{username}@example.local"))
    .fetch_one(pool)
    .await
    .expect("admin user");
    let issuer = TokenIssuer::new(JWT_SECRET.to_owned(), 3_600);
    let issued = issuer.issue(admin_id, "admin").expect("issue token");
    sqlx::query(
        "INSERT INTO admin_sessions (id, admin_user_id, token_jti, expires_at) \
         VALUES ($1, $1, $2, $3)",
    )
    .bind(admin_id)
    .bind(&issued.claims.jti)
    .bind(issued.expires_at)
    .execute(pool)
    .await
    .expect("admin session");
    issued.token
}

async fn create_tenant(pool: &PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ($1, $2) RETURNING id")
        .bind(format!("REQ038 {slug}"))
        .bind(slug)
        .fetch_one(pool)
        .await
        .expect("tenant")
}

async fn create_portal_owner(pool: &PgPool, tenant_id: Uuid, email: &str) -> String {
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, $2, 'Portal Owner', 'owner') RETURNING id",
    )
    .bind(tenant_id)
    .bind(email)
    .fetch_one(pool)
    .await
    .expect("portal user");
    let issuer = TokenIssuer::new(JWT_SECRET.to_owned(), 3_600);
    let issued = issuer.issue(user_id, "owner").expect("issue portal token");
    sqlx::query(
        "INSERT INTO portal_sessions (id, user_id, token_jti, expires_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(&issued.claims.jti)
    .bind(issued.expires_at)
    .execute(pool)
    .await
    .expect("portal session");
    issued.token
}

async fn seed_detail_data(pool: &PgPool, tenant_id: Uuid) {
    let tenant = tenant_id.to_string();
    sqlx::query(&format!(
        "INSERT INTO fx_rates \
             (id, base_currency, quote_currency, market_rate, markup_bp, effective_rate, \
              source, fetched_at) \
         VALUES ('{FX_RATE_ID}', 'USD', 'CNY', 7.1, 200, 7.242, 'provider', \
              '2026-12-27T00:59:00Z')"
    ))
    .execute(pool)
    .await
    .expect("seed fx rate");

    sqlx::query(&format!(
        "INSERT INTO usage_requests \
             (request_id, tenant_id, key_id, key_prefix, key_name, model, channel_id, \
              channel_name, status, error_class, http_status, prompt_tokens, \
              completion_tokens, cached_input_tokens, cache_write_tokens, reasoning_tokens, \
              total_tokens, cost_micro, upstream_cost_micro, currency, price_snapshot, \
              raw_usage, estimated, ttft_ms, duration_ms, attempt_count, error_message, \
              trace_id, upstream_model, provider_id, provider_code, upstream_request_id, \
              upstream_ttft_ms, queue_ms, gateway_node, inflight_at_start, perf, \
              config_revision, pricing_currency, fx_market_rate, fx_effective_rate, \
              fx_markup_bp, fx_source, fx_fetched_at, entry_protocol, protocol, \
              client_ip, user_agent, model_version, version_id, created_at) \
         VALUES ('req-038-detail', '{tenant}', NULL, 'sk-mf-Deta', 'detail-key', 'gpt-4o', \
              '{CHANNEL_ID}', 'openai-main', 'error', 'upstream_unavailable', 502, 450, 0, 0, \
              0, 0, 450, 7242000, 3550000, 'CNY', '{{\"revision\":42}}'::jsonb, \
              '{{\"prompt_tokens\":450}}'::jsonb, false, 110, 900, 1, 'upstream failed', \
              'trace-038', 'gpt-4o-upstream-main', '{PROVIDER_ID}', 'openai', 'up-req-038', \
              90, 15, 'gw-node-1', 3, '{{\"attempts\":1,\"retries\":0,\"dropped_fields\":[\"stop\",\"top_k\",\"stop\"]}}'::jsonb, 42, 'USD', \
              7.1, 7.242, 200, 'provider', '2026-12-27T00:59:00Z', 'openai_chat', \
              'openai_responses', '203.0.113.9', 'req038-agent/1.0', 'v2', \
              '{VERSION_ID}', '2026-12-27T01:00:00Z')"
    ))
    .execute(pool)
    .await
    .expect("seed usage request");

    sqlx::query(&format!(
        "INSERT INTO usage_attempts \
             (request_id, attempt_index, tenant_id, channel_id, channel_name, upstream_model, \
              status, error_class, http_status, prompt_tokens, completion_tokens, total_tokens, \
              cost_micro, upstream_cost_micro, ttft_ms, duration_ms, error_message, raw_usage, \
              upstream_ttft_ms, queue_ms, perf, created_at) \
         VALUES ('req-038-detail', 1, '{tenant}', '{CHANNEL_ID}', 'openai-main', \
              'gpt-4o-upstream', 'error', 'upstream_unavailable', 502, 450, 0, 450, 0, 0, 110, \
              900, 'upstream timeout', '{{}}'::jsonb, 90, 15, '{{\"connect_ms\":20}}'::jsonb, \
              '2026-12-27T01:00:01Z')"
    ))
    .execute(pool)
    .await
    .expect("seed usage attempt");

    sqlx::query(&format!(
        "INSERT INTO usage_request_items \
             (request_id, tenant_id, item_code, alias_name, upstream_model, model_version, \
              entry_protocol, protocol, provider_id, provider_code, provider_name, channel_id, \
              channel_name, trace_id, upstream_request_id, error_class, http_status, \
              upstream_error, requested_at, completed_at, stream, attempt_count, queue_ms, \
              ttft_ms, upstream_ttft_ms, duration_ms, upstream_duration_ms, output_tps, \
              gateway_node, inflight_at_start, perf, quantity_micro, unit, level_key, \
              unit_price_micro, per_units, time_rule_key, time_multiplier_bp, \
              group_multiplier_bp, pricing_currency, amount_pricing_micro, fx_rate_id, \
              fx_market_rate, fx_effective_rate, fx_markup_bp, fx_source, fx_fetched_at, \
              amount_market_cny_micro, amount_cny_micro, fx_cost_cny_micro, \
              cost_amount_pricing_micro, cost_fx_rate, cost_amount_cny_micro, mapping_miss, \
              snapshot, created_at, channel_discount_bp, sale_discount_source) \
         VALUES ('req-038-detail', '{tenant}', 'text_input', 'gpt-4o', 'gpt-4o-upstream', 'v2', \
              'openai_chat', 'openai_responses', '{PROVIDER_ID}', 'openai', 'OpenAI', \
              '{CHANNEL_ID}', 'openai-main', 'trace-038', 'up-req-038', NULL, 200, '{{}}'::jsonb, \
              '2026-12-27T01:00:00Z', '2026-12-27T01:00:01Z', true, 1, 15, 110, 90, 900, 850, \
              88.5, 'gw-node-1', 3, '{{\"attempts\":1}}'::jsonb, 400000000, 'token', 'default', \
              2500000, 1000000, 'night', 8000, 8500, 'USD', 1000000, '{FX_RATE_ID}', 7.1, \
              7.242, 200, 'provider', '2026-12-27T00:59:00Z', 7100000, 7242000, 7100000, \
              500000, 7.1, 3550000, false, '{{\"level\":\"default\"}}'::jsonb, \
              '2026-12-27T01:00:01Z', 5000, 'tenant_discount')"
    ))
    .execute(pool)
    .await
    .expect("seed text_input usage item");

    sqlx::query(&format!(
        "INSERT INTO usage_request_items \
             (request_id, tenant_id, item_code, alias_name, upstream_model, model_version, \
              entry_protocol, protocol, provider_id, provider_code, provider_name, channel_id, \
              channel_name, trace_id, upstream_request_id, error_class, http_status, \
              upstream_error, requested_at, completed_at, stream, attempt_count, queue_ms, \
              ttft_ms, upstream_ttft_ms, duration_ms, upstream_duration_ms, output_tps, \
              gateway_node, inflight_at_start, perf, quantity_micro, unit, level_key, \
              unit_price_micro, per_units, time_rule_key, time_multiplier_bp, \
              group_multiplier_bp, pricing_currency, amount_pricing_micro, fx_rate_id, \
              fx_market_rate, fx_effective_rate, fx_markup_bp, fx_source, fx_fetched_at, \
              amount_market_cny_micro, amount_cny_micro, fx_cost_cny_micro, \
              cost_amount_pricing_micro, cost_fx_rate, cost_amount_cny_micro, mapping_miss, \
              snapshot, created_at) \
         VALUES ('req-038-detail', '{tenant}', 'text_output', 'gpt-4o', 'gpt-4o-upstream', 'v2', \
              'openai_chat', 'openai_responses', '{PROVIDER_ID}', 'openai', 'OpenAI', \
              '{CHANNEL_ID}', 'openai-main', 'trace-038', 'up-req-038', \
              'upstream_unavailable', 502, '{{\"raw_excerpt\":\"upstream boom\"}}'::jsonb, \
              '2026-12-27T01:00:00Z', NULL, false, 1, 5, NULL, NULL, 100, 0, NULL, \
              'gw-node-1', 3, '{{}}'::jsonb, 0, 'token', 'default', 0, 1000000, NULL, 10000, \
              10000, 'CNY', 0, NULL, 1, 1, 0, '', NULL, 0, 0, 0, 0, 1, 0, true, \
              '{{\"fallback\":true}}'::jsonb, '2026-12-27T01:00:02Z')"
    ))
    .execute(pool)
    .await
    .expect("seed text_output usage item");
}

async fn get(app: &axum::Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(Method::GET).uri(uri);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let response: Response = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("build request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("parse json")
    };
    (status, body)
}

fn assert_i64(body: &Value, field: &str, expected: i64) {
    assert_eq!(
        body[field].as_i64(),
        Some(expected),
        "field `{field}` in {body}"
    );
}

fn assert_close(body: &Value, field: &str, expected: f64) {
    let actual = body[field]
        .as_f64()
        .unwrap_or_else(|| panic!("field `{field}` is not a number in {body}"));
    assert!(
        (actual - expected).abs() < 1e-9,
        "field `{field}`: expected {expected}, got {actual}"
    );
}

#[tokio::test]
async fn req038_admin_usage_detail_returns_items_and_extended_fields() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-038 usage detail test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let tenant = create_tenant(&pool, "req038-detail").await;
    let admin_token = issue_admin_token(&pool, "admin038detail").await;
    let portal_token = create_portal_owner(&pool, tenant, "owner038@example.local").await;
    seed_detail_data(&pool, tenant).await;

    let (status, body) = get(
        &app,
        "/api/admin/v1/usage/requests/req-038-detail",
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // 请求级既有字段与扩展字段。
    assert_eq!(body["request_id"], "req-038-detail");
    assert_eq!(body["status"], "error");
    assert_eq!(body["tenant_id"], tenant.to_string());
    assert_eq!(body["trace_id"], "trace-038");
    assert_eq!(body["upstream_model"], "gpt-4o-upstream-main");
    assert_eq!(body["provider_id"], PROVIDER_ID);
    assert_eq!(body["provider_code"], "openai");
    assert_eq!(body["upstream_request_id"], "up-req-038");
    assert_i64(&body, "upstream_ttft_ms", 90);
    assert_i64(&body, "queue_ms", 15);
    assert_eq!(body["gateway_node"], "gw-node-1");
    assert_i64(&body, "inflight_at_start", 3);
    assert_eq!(body["perf"]["attempts"], 1);
    assert_eq!(body["perf"]["retries"], 0);
    assert_eq!(body["dropped_fields"], serde_json::json!(["stop", "top_k"]));
    assert_i64(&body, "config_revision", 42);
    assert_eq!(body["pricing_currency"], "USD");
    assert_close(&body, "fx_market_rate", 7.1);
    assert_close(&body, "fx_effective_rate", 7.242);
    assert_i64(&body, "fx_markup_bp", 200);
    assert_eq!(body["fx_source"], "provider");
    assert!(body["fx_fetched_at"].is_string());
    assert_eq!(body["entry_protocol"], "openai_chat");
    assert_eq!(body["protocol"], "openai_responses");
    assert_eq!(body["client_ip"], "203.0.113.9");
    assert_eq!(body["user_agent"], "req038-agent/1.0");
    assert_eq!(body["model_version"], "v2");
    assert_eq!(body["version_id"], VERSION_ID);
    assert_eq!(body["price_snapshot"]["revision"], 42);
    assert_eq!(body["raw_usage"]["prompt_tokens"], 450);
    assert_i64(&body, "sale_discount_bp", 8500);
    assert_eq!(body["sale_discount_source"], "tenant_discount");
    assert_i64(&body, "channel_discount_bp", 5000);

    // 扣费明细：按 item_code, id 排序，全字段返回。
    let items = body["items"].as_array().expect("items array");
    assert_eq!(items.len(), 2, "{body}");
    let first = &items[0];
    assert_eq!(first["item_code"], "text_input");
    assert_eq!(first["alias_name"], "gpt-4o");
    assert_eq!(first["upstream_model"], "gpt-4o-upstream");
    assert_eq!(first["model_version"], "v2");
    assert_eq!(first["entry_protocol"], "openai_chat");
    assert_eq!(first["protocol"], "openai_responses");
    assert_eq!(first["provider_id"], PROVIDER_ID);
    assert_eq!(first["provider_code"], "openai");
    assert_eq!(first["provider_name"], "OpenAI");
    assert_eq!(first["channel_id"], CHANNEL_ID);
    assert_eq!(first["channel_name"], "openai-main");
    assert_eq!(first["trace_id"], "trace-038");
    assert_eq!(first["upstream_request_id"], "up-req-038");
    assert!(first["error_class"].is_null());
    assert_i64(first, "http_status", 200);
    assert_eq!(first["upstream_error"], serde_json::json!({}));
    assert!(first["requested_at"].is_string());
    assert!(first["completed_at"].is_string());
    assert_eq!(first["stream"].as_bool(), Some(true));
    assert_i64(first, "attempt_count", 1);
    assert_i64(first, "queue_ms", 15);
    assert_i64(first, "ttft_ms", 110);
    assert_i64(first, "upstream_ttft_ms", 90);
    assert_i64(first, "duration_ms", 900);
    assert_i64(first, "upstream_duration_ms", 850);
    assert_close(first, "output_tps", 88.5);
    assert_eq!(first["gateway_node"], "gw-node-1");
    assert_i64(first, "inflight_at_start", 3);
    assert_eq!(first["perf"]["attempts"], 1);
    assert_i64(first, "quantity_micro", 400_000_000);
    assert_eq!(first["unit"], "token");
    assert_eq!(first["level_key"], "default");
    assert_i64(first, "unit_price_micro", 2_500_000);
    assert_i64(first, "per_units", 1_000_000);
    assert_eq!(first["time_rule_key"], "night");
    assert_i64(first, "time_multiplier_bp", 8000);
    assert_i64(first, "group_multiplier_bp", 8500);
    assert_i64(first, "channel_discount_bp", 5000);
    assert_eq!(first["sale_discount_source"], "tenant_discount");
    assert_eq!(first["pricing_currency"], "USD");
    assert_i64(first, "amount_pricing_micro", 1_000_000);
    assert_eq!(first["fx_rate_id"], FX_RATE_ID);
    assert_close(first, "fx_market_rate", 7.1);
    assert_close(first, "fx_effective_rate", 7.242);
    assert_i64(first, "fx_markup_bp", 200);
    assert_eq!(first["fx_source"], "provider");
    assert!(first["fx_fetched_at"].is_string());
    assert_i64(first, "amount_market_cny_micro", 7_100_000);
    assert_i64(first, "amount_cny_micro", 7_242_000);
    assert_i64(first, "fx_cost_cny_micro", 7_100_000);
    assert_i64(first, "cost_amount_pricing_micro", 500_000);
    assert_close(first, "cost_fx_rate", 7.1);
    assert_i64(first, "cost_amount_cny_micro", 3_550_000);
    assert_eq!(first["mapping_miss"].as_bool(), Some(false));
    assert_eq!(first["snapshot"], serde_json::json!({"level": "default"}));
    assert!(first["created_at"].is_string());

    let second = &items[1];
    assert_eq!(second["item_code"], "text_output");
    assert_eq!(second["error_class"], "upstream_unavailable");
    assert_i64(second, "http_status", 502);
    assert_eq!(
        second["upstream_error"],
        serde_json::json!({"raw_excerpt": "upstream boom"})
    );
    assert!(second["completed_at"].is_null());
    assert_eq!(second["stream"].as_bool(), Some(false));
    assert!(second["ttft_ms"].is_null());
    assert!(second["upstream_ttft_ms"].is_null());
    assert!(second["output_tps"].is_null());
    assert!(second["time_rule_key"].is_null());
    assert!(second["fx_rate_id"].is_null());
    assert_close(second, "fx_market_rate", 1.0);
    assert_eq!(second["fx_source"], "");
    assert_eq!(second["mapping_miss"].as_bool(), Some(true));
    assert_eq!(second["snapshot"], serde_json::json!({"fallback": true}));

    // 上游尝试：既有字段 + upstream_ttft_ms/queue_ms/perf。
    let attempts = body["attempts"].as_array().expect("attempts array");
    assert_eq!(attempts.len(), 1);
    let attempt = &attempts[0];
    assert_i64(attempt, "attempt_index", 1);
    assert_eq!(attempt["status"], "error");
    assert_eq!(attempt["error_class"], "upstream_unavailable");
    assert_eq!(attempt["error_message"], "upstream timeout");
    assert_i64(attempt, "upstream_ttft_ms", 90);
    assert_i64(attempt, "queue_ms", 15);
    assert_eq!(attempt["perf"]["connect_ms"], 20);

    // 门户详情脱敏：返回请求信息 + items，但不返回 attempts/price_snapshot 与内部成本/折扣/FX 字段。
    let (status, portal_body) = get(
        &app,
        "/api/portal/v1/usage/requests/req-038-detail",
        Some(&portal_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{portal_body}");
    assert_eq!(portal_body["request_id"], "req-038-detail");
    assert_eq!(portal_body["trace_id"], "trace-038");
    assert_eq!(portal_body["client_ip"], "203.0.113.9");
    assert_eq!(portal_body["user_agent"], "req038-agent/1.0");
    assert_eq!(
        portal_body["dropped_fields"],
        serde_json::json!(["stop", "top_k"])
    );
    assert!(portal_body.get("attempts").is_none(), "{portal_body}");
    assert!(portal_body.get("price_snapshot").is_none(), "{portal_body}");
    for field in [
        "upstream_cost_micro",
        "profit_micro",
        "channel_discount_bp",
        "sale_discount_bp",
        "sale_discount_source",
        "fx_markup_bp",
        "fx_market_rate",
        "fx_source",
        "fx_fetched_at",
        "channel_id",
        "channel_name",
        "upstream_model",
        "provider_id",
        "provider_code",
        "upstream_request_id",
        "inflight_at_start",
        "gateway_node",
        "perf",
        "raw_usage",
        "version_id",
        "protocol",
    ] {
        assert!(
            portal_body.get(field).is_none(),
            "portal detail leaked `{field}`: {portal_body}"
        );
    }
    assert_eq!(portal_body["cost_micro"], 7_242_000);
    assert_eq!(portal_body["fx_effective_rate"], 7.242);
    let portal_items = portal_body["items"].as_array().expect("portal items");
    assert_eq!(portal_items.len(), 2);
    for item in portal_items {
        for field in [
            "fx_markup_bp",
            "fx_market_rate",
            "fx_source",
            "sale_discount_source",
            "group_multiplier_bp",
            "channel_discount_bp",
            "fx_fetched_at",
            "alias_name",
            "upstream_model",
            "model_version",
            "entry_protocol",
            "protocol",
            "provider_id",
            "provider_code",
            "provider_name",
            "channel_id",
            "channel_name",
            "channel_key_id",
            "channel_key_label",
            "trace_id",
            "upstream_request_id",
            "error_class",
            "http_status",
            "upstream_error",
            "requested_at",
            "completed_at",
            "attempt_count",
            "queue_ms",
            "ttft_ms",
            "upstream_ttft_ms",
            "duration_ms",
            "upstream_duration_ms",
            "gateway_node",
            "inflight_at_start",
            "perf",
            "level_key",
            "amount_pricing_micro",
            "fx_rate_id",
            "amount_market_cny_micro",
            "amount_cny_micro",
            "fx_cost_cny_micro",
            "cost_amount_pricing_micro",
            "cost_fx_rate",
            "cost_amount_cny_micro",
            "mapping_miss",
            "snapshot",
            "created_at",
        ] {
            assert!(
                item.get(field).is_none(),
                "portal item leaked `{field}`: {item}"
            );
        }
        let mut keys: Vec<&str> = item
            .as_object()
            .expect("portal item object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "fx_effective_rate",
                "item_code",
                "output_tps",
                "per_units",
                "pricing_currency",
                "quantity_micro",
                "stream",
                "time_multiplier_bp",
                "time_rule_key",
                "unit",
                "unit_price_micro",
            ],
            "portal item must only expose whitelisted fields: {item}"
        );
    }

    // 不存在的请求保持 404。
    let (status, body) = get(
        &app,
        "/api/admin/v1/usage/requests/no-such-request",
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");

    // 请求列表与账单报表都返回请求级生效折扣。
    let (status, list_body) = get(
        &app,
        "/api/admin/v1/usage/requests?keyword=req-038-detail",
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list_body}");
    let list_item = &list_body["items"][0];
    assert_eq!(list_item["request_id"], "req-038-detail");
    assert_i64(list_item, "sale_discount_bp", 8500);
    assert_eq!(list_item["sale_discount_source"], "tenant_discount");
    assert_i64(list_item, "channel_discount_bp", 5000);

    let (status, report_body) = get(
        &app,
        "/api/admin/v1/usage/report?group_by=model",
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report_body}");
    let report_item = &report_body["items"][0];
    assert_eq!(report_item["model"], "gpt-4o");
    assert_i64(report_item, "sale_discount_bp_min", 8500);
    assert_i64(report_item, "sale_discount_bp_max", 8500);
    assert_eq!(report_item["sale_discount_source"], "tenant_discount");

    cleanup(&maintenance, pool, &db_name).await;
}
