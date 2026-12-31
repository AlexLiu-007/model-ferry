//! REQ-043 后端集成测试：overview 缓存字段聚合、默认今天（Asia/Shanghai）边界与显式范围、
//! 门户可见范围（overview/list/report/detail 与越权 404）及 admin overview 回归。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Duration, FixedOffset, SecondsFormat, TimeZone, Utc};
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
    let db_name = format!("mf_req043_{}", Uuid::new_v4().simple());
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

fn shanghai_today_bounds() -> (DateTime<Utc>, DateTime<Utc>) {
    let offset = FixedOffset::east_opt(8 * 3600).expect("UTC+8");
    let local_date = Utc::now().with_timezone(&offset).date_naive();
    let start_local = local_date.and_hms_opt(0, 0, 0).expect("midnight is valid");
    let start = offset
        .from_local_datetime(&start_local)
        .single()
        .expect("fixed offset local time")
        .with_timezone(&Utc);
    (start, start + Duration::days(1))
}

fn rfc3339(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, true)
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
        .bind(format!("REQ043 {slug}"))
        .bind(slug)
        .fetch_one(pool)
        .await
        .expect("tenant")
}

async fn create_portal_user(
    pool: &PgPool,
    tenant_id: Uuid,
    email: &str,
    role: &str,
) -> (Uuid, String) {
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, $2, 'Portal User', $3) RETURNING id",
    )
    .bind(tenant_id)
    .bind(email)
    .bind(role)
    .fetch_one(pool)
    .await
    .expect("portal user");
    let issuer = TokenIssuer::new(JWT_SECRET.to_owned(), 3_600);
    let issued = issuer.issue(user_id, role).expect("issue portal token");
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
    (user_id, issued.token)
}

async fn create_key(
    pool: &PgPool,
    tenant_id: Uuid,
    created_by: Uuid,
    assigned_user_id: Option<Uuid>,
    name: &str,
    prefix: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO virtual_keys \
             (tenant_id, created_by, assigned_user_id, name, key_hash, key_prefix) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(tenant_id)
    .bind(created_by)
    .bind(assigned_user_id)
    .bind(name)
    .bind(format!("hash-{prefix}").into_bytes())
    .bind(prefix)
    .fetch_one(pool)
    .await
    .expect("virtual key")
}

struct SeedRequest<'a> {
    request_id: &'a str,
    tenant_id: Uuid,
    key_id: Option<Uuid>,
    key_prefix: &'a str,
    key_name: &'a str,
    status: &'a str,
    prompt_tokens: i64,
    completion_tokens: i64,
    cache_write_tokens: i64,
    cached_input_tokens: i64,
    total_tokens: i64,
    cost_micro: i64,
    upstream_cost_micro: i64,
    ttft_ms: Option<i32>,
    duration_ms: i32,
    created_at: DateTime<Utc>,
}

async fn seed_request(pool: &PgPool, seed: SeedRequest<'_>) {
    sqlx::query(
        "INSERT INTO usage_requests \
             (request_id, tenant_id, key_id, key_prefix, key_name, model, status, \
              prompt_tokens, completion_tokens, cache_write_tokens, cached_input_tokens, \
              total_tokens, cost_micro, upstream_cost_micro, ttft_ms, duration_ms, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'test-model', $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(seed.request_id)
    .bind(seed.tenant_id)
    .bind(seed.key_id)
    .bind(seed.key_prefix)
    .bind(seed.key_name)
    .bind(seed.status)
    .bind(seed.prompt_tokens)
    .bind(seed.completion_tokens)
    .bind(seed.cache_write_tokens)
    .bind(seed.cached_input_tokens)
    .bind(seed.total_tokens)
    .bind(seed.cost_micro)
    .bind(seed.upstream_cost_micro)
    .bind(seed.ttft_ms)
    .bind(seed.duration_ms)
    .bind(seed.created_at)
    .execute(pool)
    .await
    .expect("seed usage request");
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

fn assert_field(body: &Value, field: &str, expected: i64) {
    assert_eq!(
        body[field].as_i64(),
        Some(expected),
        "field `{field}` in {body}"
    );
}

fn assert_portal_forbidden_absent(body: &Value) {
    for key in [
        "upstream_cost_micro",
        "profit_micro",
        "channel_discount_bp",
        "sale_discount_bp",
        "sale_discount_bp_min",
        "sale_discount_bp_max",
        "sale_discount_source",
        "fx_markup_bp",
        "fx_market_rate",
        "fx_source",
        "fx_fetched_at",
        "group_multiplier_bp",
        "price_snapshot",
        "attempts",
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
        "alias_name",
        "provider_name",
        "channel_key_id",
        "channel_key_label",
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
    ] {
        assert!(
            body.get(key).is_none(),
            "portal body leaked `{key}`: {body}"
        );
    }
}

fn item_names(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .expect("items array")
        .iter()
        .map(|item| item["key_name"].as_str().expect("key_name").to_owned())
        .collect()
}

fn request_ids(body: &Value) -> Vec<String> {
    let mut ids: Vec<String> = body["items"]
        .as_array()
        .expect("items array")
        .iter()
        .map(|item| item["request_id"].as_str().expect("request_id").to_owned())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn req043_overview_cache_fields_default_today_and_explicit_range() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-043 overview test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let tenant = create_tenant(&pool, "req043-overview").await;
    let (_owner_id, owner_token) =
        create_portal_user(&pool, tenant, "overview-owner@example.local", "owner").await;
    let admin_token = issue_admin_token(&pool, "admin043").await;

    let (start, next_start) = shanghai_today_bounds();
    // 昨天 23:59:59
    seed_request(
        &pool,
        SeedRequest {
            request_id: "req-prev",
            tenant_id: tenant,
            key_id: None,
            key_prefix: "",
            key_name: "",
            status: "success",
            prompt_tokens: 200,
            completion_tokens: 20,
            cache_write_tokens: 9,
            cached_input_tokens: 10,
            total_tokens: 229,
            cost_micro: 1000,
            upstream_cost_micro: 400,
            ttft_ms: Some(500),
            duration_ms: 600,
            created_at: start - Duration::seconds(1),
        },
    )
    .await;
    // 今天 00:00:00
    seed_request(
        &pool,
        SeedRequest {
            request_id: "req-start",
            tenant_id: tenant,
            key_id: None,
            key_prefix: "",
            key_name: "",
            status: "success",
            prompt_tokens: 10,
            completion_tokens: 1,
            cache_write_tokens: 2,
            cached_input_tokens: 3,
            total_tokens: 16,
            cost_micro: 100,
            upstream_cost_micro: 40,
            ttft_ms: Some(100),
            duration_ms: 200,
            created_at: start,
        },
    )
    .await;
    // 今天 23:59:59
    seed_request(
        &pool,
        SeedRequest {
            request_id: "req-end",
            tenant_id: tenant,
            key_id: None,
            key_prefix: "",
            key_name: "",
            status: "error",
            prompt_tokens: 20,
            completion_tokens: 2,
            cache_write_tokens: 4,
            cached_input_tokens: 5,
            total_tokens: 31,
            cost_micro: 50,
            upstream_cost_micro: 10,
            ttft_ms: None,
            duration_ms: 300,
            created_at: start + Duration::seconds(86_399),
        },
    )
    .await;
    // 次日 00:00:00
    seed_request(
        &pool,
        SeedRequest {
            request_id: "req-next",
            tenant_id: tenant,
            key_id: None,
            key_prefix: "",
            key_name: "",
            status: "success",
            prompt_tokens: 100,
            completion_tokens: 10,
            cache_write_tokens: 7,
            cached_input_tokens: 8,
            total_tokens: 125,
            cost_micro: 30,
            upstream_cost_micro: 5,
            ttft_ms: Some(300),
            duration_ms: 400,
            created_at: next_start,
        },
    )
    .await;
    // 明天
    seed_request(
        &pool,
        SeedRequest {
            request_id: "req-tomorrow",
            tenant_id: tenant,
            key_id: None,
            key_prefix: "",
            key_name: "",
            status: "success",
            prompt_tokens: 400,
            completion_tokens: 40,
            cache_write_tokens: 0,
            cached_input_tokens: 0,
            total_tokens: 440,
            cost_micro: 60,
            upstream_cost_micro: 6,
            ttft_ms: Some(100),
            duration_ms: 100,
            created_at: next_start + Duration::hours(1),
        },
    )
    .await;

    let primary_channel_id = Uuid::new_v4();
    sqlx::query(
        "UPDATE usage_requests SET channel_id = $1, channel_name = $2 WHERE request_id = $3",
    )
    .bind(primary_channel_id)
    .bind("deepseek-primary")
    .bind("req-start")
    .execute(&pool)
    .await
    .expect("assign channel");

    // 覆盖两类上游 usage 语义：
    // - openai_responses: prompt_tokens 已包含 cache_write_tokens，命中率分母需扣除写入缓存；
    // - anthropic_messages: prompt_tokens 不含缓存读/写，命中率分母只补回缓存命中。
    sqlx::query(
        "UPDATE usage_requests SET protocol = 'openai_responses' WHERE request_id = 'req-start'",
    )
    .execute(&pool)
    .await
    .expect("mark openai protocol");
    sqlx::query(
        "UPDATE usage_requests SET protocol = 'anthropic_messages' WHERE request_id = 'req-end'",
    )
    .execute(&pool)
    .await
    .expect("mark anthropic protocol");

    // 默认（未传 from/to）= Asia/Shanghai 今天：00:00:00 与 23:59:59 计入，次日 00:00:00 排除。
    let (status, body) = get(&app, "/api/portal/v1/usage/overview", Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 2);
    assert_field(&body, "success_count", 1);
    assert_field(&body, "error_count", 1);
    assert_field(&body, "canceled_count", 0);
    assert_field(&body, "prompt_tokens", 30);
    assert_field(&body, "completion_tokens", 3);
    assert_field(&body, "cache_write_tokens", 6);
    assert_field(&body, "cached_input_tokens", 8);
    assert_field(&body, "total_tokens", 47);
    assert_field(&body, "cost_micro", 150);
    assert_portal_forbidden_absent(&body);
    assert!(body.get("channels").is_none(), "{body}");
    assert_field(&body, "avg_ttft_ms", 100);
    assert_field(&body, "avg_duration_ms", 250);
    assert!((body["success_rate"].as_f64().expect("success_rate") - 0.5).abs() < 1e-9);
    assert!(
        (body["cache_hit_rate"].as_f64().expect("cache_hit_rate") - 8.0 / 33.0).abs() < 1e-9,
        "{body}"
    );
    let today_hours = body["hours"].as_array().expect("hours");
    assert_eq!(today_hours.len(), 2, "{today_hours:?}");
    assert!(today_hours[0]["hour"]
        .as_str()
        .expect("hour")
        .ends_with("T00:00:00+08:00"));
    assert_eq!(today_hours[0]["requests"], 1);
    assert_eq!(today_hours[0]["tokens"], 16);
    assert_eq!(today_hours[0]["avg_ttft_ms"], 100);
    assert!(today_hours[1]["hour"]
        .as_str()
        .expect("hour")
        .ends_with("T23:00:00+08:00"));
    assert_eq!(today_hours[1]["requests"], 1);
    assert_eq!(today_hours[1]["tokens"], 31);
    assert!(today_hours[1]["avg_ttft_ms"].is_null());

    // 显式 [昨天 23:59:59, 次日 00:00:00]：含 prev/start/end/next（闭区间），不含 tomorrow。
    let explicit_uri = format!(
        "/api/portal/v1/usage/overview?from={}&to={}",
        rfc3339(start - Duration::seconds(1)),
        rfc3339(next_start)
    );
    let (status, body) = get(&app, &explicit_uri, Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 4);
    assert_field(&body, "success_count", 3);
    assert_field(&body, "error_count", 1);
    assert_field(&body, "prompt_tokens", 330);
    assert_field(&body, "completion_tokens", 33);
    assert_field(&body, "cache_write_tokens", 22);
    assert_field(&body, "cached_input_tokens", 26);
    assert_field(&body, "total_tokens", 401);
    assert_field(&body, "cost_micro", 1180);
    assert_portal_forbidden_absent(&body);
    assert!(body.get("channels").is_none(), "{body}");
    assert_field(&body, "avg_ttft_ms", 300);
    assert_field(&body, "avg_duration_ms", 375);
    assert!(
        (body["cache_hit_rate"].as_f64().expect("cache_hit_rate") - 26.0 / 317.0).abs() < 1e-9,
        "{body}"
    );
    let explicit_hours = body["hours"].as_array().expect("hours");
    assert_eq!(explicit_hours.len(), 4, "{explicit_hours:?}");
    assert_eq!(explicit_hours[0]["requests"], 1);
    assert_eq!(explicit_hours[0]["avg_ttft_ms"], 500);
    assert_eq!(explicit_hours[1]["requests"], 1);
    assert_eq!(explicit_hours[1]["tokens"], 16);
    assert_eq!(explicit_hours[1]["avg_ttft_ms"], 100);
    assert_eq!(explicit_hours[2]["requests"], 1);
    assert_eq!(explicit_hours[2]["tokens"], 31);
    assert!(explicit_hours[2]["avg_ttft_ms"].is_null());
    assert_eq!(explicit_hours[3]["requests"], 1);
    assert_eq!(explicit_hours[3]["tokens"], 125);
    assert_eq!(explicit_hours[3]["avg_ttft_ms"], 300);
    let days = body["days"].as_array().expect("days");
    assert!(!days.is_empty());
    for day in days {
        assert_portal_forbidden_absent(day);
        assert!(day.get("cost_micro").is_some(), "{day}");
    }

    // admin overview 保留 cost/upstream/profit 与 channels。
    let (status, body) = get(&app, "/api/admin/v1/usage/overview", Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 2);
    assert_field(&body, "prompt_tokens", 30);
    assert_field(&body, "cache_write_tokens", 6);
    assert_field(&body, "cached_input_tokens", 8);
    assert_field(&body, "total_tokens", 47);
    assert_field(&body, "cost_micro", 150);
    assert_field(&body, "upstream_cost_micro", 50);
    assert_field(&body, "profit_micro", 100);
    assert!(
        (body["cache_hit_rate"].as_f64().expect("cache_hit_rate") - 8.0 / 33.0).abs() < 1e-9,
        "{body}"
    );
    let channels = body["channels"].as_array().expect("channels");
    assert_eq!(channels.len(), 1, "{channels:?}");
    let primary = channels
        .iter()
        .find(|channel| channel["channel_name"] == "deepseek-primary")
        .expect("deepseek-primary channel");
    assert_eq!(primary["requests"], 1);
    assert_eq!(primary["success_count"], 1);
    assert_eq!(primary["error_count"], 0);
    assert_eq!(primary["avg_ttft_ms"], 100);
    assert_eq!(primary["avg_duration_ms"], 200);
    assert_eq!(primary["total_tokens"], 16);
    assert_eq!(primary["cost_micro"], 100);
    assert_eq!(primary["upstream_cost_micro"], 40);
    assert_eq!(primary["profit_micro"], 60);
    assert!(channels
        .iter()
        .all(|channel| channel["channel_name"] != "未知渠道"));
    let admin_days = body["days"].as_array().expect("days");
    assert!(admin_days
        .iter()
        .all(|day| day["upstream_cost_micro"].is_i64() && day["profit_micro"].is_i64()));

    let admin_explicit_uri = format!(
        "/api/admin/v1/usage/overview?from={}&to={}",
        rfc3339(start - Duration::seconds(1)),
        rfc3339(next_start)
    );
    let (status, body) = get(&app, &admin_explicit_uri, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 4);
    assert_field(&body, "cache_write_tokens", 22);
    assert_field(&body, "cached_input_tokens", 26);
    assert_field(&body, "cost_micro", 1180);
    assert_field(&body, "upstream_cost_micro", 455);
    assert_field(&body, "profit_micro", 725);

    cleanup(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req043_portal_scope_overview_list_report_and_detail() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-043 scope test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;

    let tenant = create_tenant(&pool, "req043-scope-a").await;
    let (owner_id, owner_token) =
        create_portal_user(&pool, tenant, "owner-a@example.local", "owner").await;
    let (a_id, a_token) =
        create_portal_user(&pool, tenant, "member-a@example.local", "member").await;
    let (b_id, b_token) =
        create_portal_user(&pool, tenant, "member-b@example.local", "member").await;

    // 其他租户，用于验证跨租户不可见。
    let tenant2 = create_tenant(&pool, "req043-scope-b").await;
    let (_owner2_id, owner2_token) =
        create_portal_user(&pool, tenant2, "owner-b@example.local", "owner").await;

    // K1：成员 A 自建；K2：owner 创建并分配给 A；K3：成员 B 自建。
    let k1 = create_key(&pool, tenant, a_id, None, "K1", "sk-mf-k1").await;
    let k2 = create_key(&pool, tenant, owner_id, Some(a_id), "K2", "sk-mf-k2").await;
    let k3 = create_key(&pool, tenant, b_id, None, "K3", "sk-mf-k3").await;

    let (start, next_start) = shanghai_today_bounds();
    let created_at = start + Duration::hours(1);
    let seed_for_key = |request_id: &'static str,
                        tenant_id: Uuid,
                        key_id: Option<Uuid>,
                        key_prefix: &'static str,
                        key_name: &'static str,
                        prompt: i64,
                        cost: i64,
                        upstream: i64| SeedRequest {
        request_id,
        tenant_id,
        key_id,
        key_prefix,
        key_name,
        status: "success",
        prompt_tokens: prompt,
        completion_tokens: 0,
        cache_write_tokens: prompt,
        cached_input_tokens: prompt,
        total_tokens: prompt,
        cost_micro: cost,
        upstream_cost_micro: upstream,
        ttft_ms: Some(10),
        duration_ms: 10,
        created_at,
    };
    seed_request(
        &pool,
        seed_for_key("req-k1", tenant, Some(k1), "sk-mf-k1", "K1", 1, 10, 2),
    )
    .await;
    seed_request(
        &pool,
        seed_for_key("req-k2", tenant, Some(k2), "sk-mf-k2", "K2", 2, 20, 4),
    )
    .await;
    seed_request(
        &pool,
        seed_for_key("req-k3", tenant, Some(k3), "sk-mf-k3", "K3", 4, 40, 8),
    )
    .await;
    seed_request(
        &pool,
        seed_for_key("req-t2", tenant2, None, "", "", 8, 80, 16),
    )
    .await;

    let report_uri = format!(
        "/api/portal/v1/usage/report?group_by=key&from={}&to={}",
        rfc3339(start),
        rfc3339(next_start)
    );
    let list_uri = "/api/portal/v1/usage/requests?page=1&page_size=20";

    // 成员 A：仅 K1 + K2。
    let (status, body) = get(&app, "/api/portal/v1/usage/overview", Some(&a_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 2);
    assert_field(&body, "prompt_tokens", 3);
    assert_field(&body, "cache_write_tokens", 3);
    assert_field(&body, "cached_input_tokens", 3);
    assert_field(&body, "total_tokens", 3);
    assert_field(&body, "cost_micro", 30);
    assert_portal_forbidden_absent(&body);
    assert!(body.get("channels").is_none(), "{body}");

    let (status, body) = get(&app, list_uri, Some(&a_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 2);
    assert_eq!(request_ids(&body), vec!["req-k1", "req-k2"]);

    let (status, body) = get(&app, &report_uri, Some(&a_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut names = item_names(&body);
    names.sort();
    assert_eq!(names, vec!["K1", "K2"]);
    assert_field(&body, "total", 2);

    let (status, body) = get(
        &app,
        &format!("{report_uri}&model=test-model"),
        Some(&a_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 2);
    let (status, body) = get(
        &app,
        &format!("{report_uri}&model=missing-model"),
        Some(&a_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 0);
    assert!(body["items"].as_array().expect("items").is_empty());

    let (status, body) = get(&app, "/api/portal/v1/usage/requests/req-k1", Some(&a_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request_id"], "req-k1");

    // 越权 / 跨租户详情一律 404，不泄露存在性。
    let (status, body) = get(&app, "/api/portal/v1/usage/requests/req-k3", Some(&a_token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, body) = get(&app, "/api/portal/v1/usage/requests/req-t2", Some(&a_token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");

    // 成员 B：仅 K3。
    let (status, body) = get(&app, "/api/portal/v1/usage/overview", Some(&b_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 1);
    assert_field(&body, "prompt_tokens", 4);
    assert_field(&body, "cost_micro", 40);

    let (status, body) = get(&app, list_uri, Some(&b_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 1);
    assert_eq!(request_ids(&body), vec!["req-k3"]);

    let (status, body) = get(&app, "/api/portal/v1/usage/requests/req-k1", Some(&b_token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = get(&app, "/api/portal/v1/usage/requests/req-k3", Some(&b_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request_id"], "req-k3");

    // owner：本租户全部 K1 + K2 + K3；跨租户不可见。
    let (status, body) = get(&app, "/api/portal/v1/usage/overview", Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 3);
    assert_field(&body, "prompt_tokens", 7);
    assert_field(&body, "cache_write_tokens", 7);
    assert_field(&body, "cached_input_tokens", 7);
    assert_field(&body, "total_tokens", 7);
    assert_field(&body, "cost_micro", 70);
    assert_portal_forbidden_absent(&body);
    assert!(body.get("channels").is_none(), "{body}");

    let (status, body) = get(&app, list_uri, Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 3);
    assert_eq!(request_ids(&body), vec!["req-k1", "req-k2", "req-k3"]);

    let (status, body) = get(&app, &report_uri, Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut names = item_names(&body);
    names.sort();
    assert_eq!(names, vec!["K1", "K2", "K3"]);
    assert_field(&body, "total", 3);

    let (status, body) = get(
        &app,
        "/api/portal/v1/usage/requests/req-k3",
        Some(&owner_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["request_id"], "req-k3");
    let (status, body) = get(
        &app,
        "/api/portal/v1/usage/requests/req-t2",
        Some(&owner_token),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");

    // 另一租户 owner：仅本租户数据，访问其它租户详情 404。
    let (status, body) = get(&app, "/api/portal/v1/usage/overview", Some(&owner2_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "requests", 1);
    assert_field(&body, "prompt_tokens", 8);
    assert_field(&body, "cost_micro", 80);

    let (status, body) = get(&app, list_uri, Some(&owner2_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 1);
    assert_eq!(request_ids(&body), vec!["req-t2"]);

    let (status, body) = get(
        &app,
        "/api/portal/v1/usage/requests/req-k1",
        Some(&owner2_token),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");

    sqlx::query("DELETE FROM virtual_keys WHERE id = $1")
        .bind(k3)
        .execute(&pool)
        .await
        .expect("delete key k3");

    let (status, body) = get(&app, list_uri, Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 3);
    let rows = body["items"].as_array().expect("items");
    let k3_row = rows
        .iter()
        .find(|row| row["request_id"] == "req-k3")
        .expect("deleted key request remains visible");
    assert_eq!(k3_row["key_name"], "K3");
    assert_eq!(k3_row["key_deleted"], true);
    for row in rows {
        assert_portal_forbidden_absent(row);
        assert!(row.get("cost_micro").is_some(), "{row}");
    }
    let k1_row = rows
        .iter()
        .find(|row| row["request_id"] == "req-k1")
        .expect("active key request");
    assert_eq!(k1_row["key_deleted"], false);

    let (status, body) = get(
        &app,
        "/api/portal/v1/usage/requests/req-k3",
        Some(&owner_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["key_deleted"], true);

    let (status, body) = get(&app, &report_uri, Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_field(&body, "total", 3);
    let report_rows = body["items"].as_array().expect("items");
    let k3_report = report_rows
        .iter()
        .find(|row| row["key_name"] == "K3")
        .expect("deleted key report row");
    assert_eq!(k3_report["key_deleted"], true);
    let k1_report = report_rows
        .iter()
        .find(|row| row["key_name"] == "K1")
        .expect("active key report row");
    assert_eq!(k1_report["key_deleted"], false);
    for row in report_rows {
        assert_portal_forbidden_absent(row);
        assert!(row.get("upstream_cost_micro").is_none());
        assert!(row.get("cost_micro").is_some(), "{row}");
    }

    cleanup(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req043_usage_model_options_scope_distinct_and_sorted() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-043 model options test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let tenant = create_tenant(&pool, "req043-models").await;
    let other_tenant = create_tenant(&pool, "req043-models-other").await;
    let (owner_id, owner_token) =
        create_portal_user(&pool, tenant, "models-owner@example.local", "owner").await;
    let (a_id, a_token) =
        create_portal_user(&pool, tenant, "models-a@example.local", "member").await;
    let (b_id, b_token) =
        create_portal_user(&pool, tenant, "models-b@example.local", "member").await;
    let (other_owner_id, _other_owner_token) =
        create_portal_user(&pool, other_tenant, "models-other@example.local", "owner").await;
    let admin_token = issue_admin_token(&pool, "admin043models").await;

    let k1 = create_key(&pool, tenant, a_id, None, "K1", "sk-m1").await;
    let k2 = create_key(&pool, tenant, owner_id, Some(b_id), "K2", "sk-m2").await;
    let other_key = create_key(&pool, other_tenant, other_owner_id, None, "K3", "sk-m3").await;

    let now = Utc::now();
    let seed = |request_id: &'static str, tenant_id: Uuid, key_id: Option<Uuid>| SeedRequest {
        request_id,
        tenant_id,
        key_id,
        key_prefix: "",
        key_name: "",
        status: "success",
        prompt_tokens: 1,
        completion_tokens: 0,
        cache_write_tokens: 0,
        cached_input_tokens: 0,
        total_tokens: 1,
        cost_micro: 1,
        upstream_cost_micro: 0,
        ttft_ms: None,
        duration_ms: 1,
        created_at: now,
    };
    for (request_id, tenant_id, key_id, model) in [
        ("req-m1", tenant, Some(k1), "zeta-model"),
        ("req-m2", tenant, Some(k2), "alpha-model"),
        ("req-m3", tenant, Some(k2), "alpha-model"),
        ("req-m4", tenant, None, ""),
        ("req-m5", other_tenant, Some(other_key), "beta-model"),
    ] {
        seed_request(&pool, seed(request_id, tenant_id, key_id)).await;
        sqlx::query("UPDATE usage_requests SET model = $1 WHERE request_id = $2")
            .bind(model)
            .bind(request_id)
            .execute(&pool)
            .await
            .expect("update model");
    }

    let (status, body) = get(&app, "/api/portal/v1/usage/models", Some(&a_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, serde_json::json!({"items": ["zeta-model"]}));

    let (status, body) = get(&app, "/api/portal/v1/usage/models", Some(&b_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, serde_json::json!({"items": ["alpha-model"]}));

    let (status, body) = get(&app, "/api/portal/v1/usage/models", Some(&owner_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        serde_json::json!({"items": ["alpha-model", "zeta-model"]})
    );

    let (status, body) = get(&app, "/api/portal/v1/usage/models", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    let (status, body) = get(&app, "/api/admin/v1/usage/models", Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        serde_json::json!({"items": ["alpha-model", "beta-model", "zeta-model"]})
    );

    let (status, body) = get(&app, "/api/admin/v1/usage/models", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    cleanup(&maintenance, pool, &db_name).await;
}
