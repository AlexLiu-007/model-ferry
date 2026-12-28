//! REQ-036 管理端计费试算 HTTP 集成测试：`POST /api/admin/v1/billing/preview`。
//! 设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Utc};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_billing::{
    compile_price_book, price, FxRate, FxSnapshot, HolidaySet, PriceBookConfig, PriceInput,
    PriceItemConfig, Rate, UsageDoc,
};
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::collections::BTreeMap;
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

async fn setup() -> (PgPool, AppState, String, String) {
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let db_name = format!("mf_req036_prev_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&maintenance)
        .await
        .expect("connect maintenance");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create database");
    admin.close().await;
    let isolated = with_database(&maintenance, &db_name);
    let setup_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&isolated)
        .await
        .expect("connect isolated");
    let config = mf_config::Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(isolated.clone()),
        "JWT_SECRET" => Some(JWT_SECRET.to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&isolated, None, Some(4)).expect("pools");
    mf_store::run_migrations(pools.writer())
        .await
        .expect("migrations");
    let state = AppState::new(pools, config).expect("state");
    (setup_pool, state, maintenance, db_name)
}

async fn cleanup(maintenance: &str, db_name: &str) {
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

async fn issue_token(pool: &PgPool, username: &str, role: &str) -> String {
    let admin_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (username, email, password_hash, display_name, role) \
         VALUES ($1, $2, 'phc', 'Test', $3) RETURNING id",
    )
    .bind(username)
    .bind(format!("{username}@example.local"))
    .bind(role)
    .fetch_one(pool)
    .await
    .expect("admin user");
    let issuer = TokenIssuer::new(JWT_SECRET.to_owned(), 3_600);
    let issued = issuer.issue(admin_id, role).expect("issue token");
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

async fn post_preview(
    app: &axum::Router,
    token: Option<&str>,
    body: &Value,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method("POST")
        .uri("/api/admin/v1/billing/preview")
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    app.clone()
        .oneshot(
            builder
                .body(Body::from(
                    serde_json::to_vec(body).expect("serialize body"),
                ))
                .expect("build request"),
        )
        .await
        .expect("preview response")
}

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

fn find_line<'a>(charge: &'a Value, item_code: &str) -> &'a Value {
    charge["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .find(|line| line["item_code"] == item_code)
        .unwrap_or_else(|| panic!("missing line {item_code}"))
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .expect("count")
}

async fn insert_v1(pool: &PgPool, alias_id: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(pool)
    .await
    .expect("insert v1 version")
}

#[tokio::test]
async fn req036_preview_http_success_errors_and_no_side_effects() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-036 preview test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, state, maintenance, db_name) = setup().await;
    let app = build_app(state.clone());

    let super_token = issue_token(&pool, "super036", "super_admin").await;
    let admin_token = issue_token(&pool, "admin036", "admin").await;

    // ---------- 种子数据 ----------
    let provider1: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name) VALUES ('openai', 'OpenAI') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("provider1");
    let channel: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) \
         VALUES ('main', 'https://api.example.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel");
    let alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('gpt-4o', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider1)
    .fetch_one(&pool)
    .await
    .expect("alias");
    let alias_version = insert_v1(&pool, alias).await;
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
         VALUES ($1, $2, $3, 'gpt-4o-2026')",
    )
    .bind(alias)
    .bind(alias_version)
    .bind(channel)
    .execute(&pool)
    .await
    .expect("route target");

    let schedule_id: Uuid = sqlx::query_scalar(
        "INSERT INTO billing_schedules (name, timezone, holiday_calendar, rules) \
         VALUES ('REQ-036 分时规则', 'Asia/Shanghai', 'CN', $1::jsonb) RETURNING id",
    )
    .bind(json!([
        {"key": "peak", "when": {"days": "mon-fri", "time": "09:00-12:00", "holiday": "exclude"}, "multiplier_bp": 10000},
        {"key": "offpeak", "when": {}, "multiplier_bp": 5000}
    ]).to_string())
    .fetch_one(&pool)
    .await
    .expect("billing schedule");
    let price_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme, schedule_id) \
         VALUES ($1, $2, 'USD', $3::jsonb, $4) RETURNING id",
    )
    .bind(alias)
    .bind(alias_version)
    .bind(
        json!({
            "levels": [
                {"key": "base", "when": {"context": "<=1000"}},
                {"key": "long", "when": {}}
            ]
        })
        .to_string(),
    )
    .bind(schedule_id)
    .fetch_one(&pool)
    .await
    .expect("model price");

    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) VALUES \
         ($1, 'text_input', 1000000, $2::jsonb, $3::jsonb), \
         ($1, 'text_output', 1000000, $4::jsonb, $5::jsonb), \
         ($1, 'request', 1, $6::jsonb, $7::jsonb)",
    )
    .bind(price_id)
    .bind(json!({"base": 1000000, "long": 2000000}).to_string())
    .bind(json!({"default": 500000}).to_string())
    .bind(json!({"default": 3000000}).to_string())
    .bind(json!({"default": 1000000}).to_string())
    .bind(json!({"default": 1000}).to_string())
    .bind(json!({"default": 0}).to_string())
    .execute(&pool)
    .await
    .expect("price items");

    // 协议模板（迁移 0031 已种子 openai_chat 的 text_input/text_output）补充 request 项 + alias 覆盖
    sqlx::query(
        "INSERT INTO usage_mappings (protocol_code, item_code, config) VALUES \
         ('openai_chat', 'request', '{\"constant\": 1}'::jsonb) \
         ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL \
         DO UPDATE SET config = EXCLUDED.config",
    )
    .execute(&pool)
    .await
    .expect("protocol request mapping");
    sqlx::query(
        "INSERT INTO usage_mappings (alias_id, item_code, config) \
         VALUES ($1, 'text_output', '\"usage.completion_tokens\"'::jsonb)",
    )
    .bind(alias)
    .execute(&pool)
    .await
    .expect("alias mapping");

    // 汇率：DB 行 markup_bp 999 被 settings 覆盖（by_currency USD=250）
    let fetched_at: DateTime<Utc> = "2026-12-26T02:00:00Z".parse().expect("fetched_at");
    let fx_id: Uuid = sqlx::query_scalar(
        "INSERT INTO fx_rates (base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at) \
         VALUES ('USD', 'CNY', 7.1000000000, 999, 7.2000000000, 'provider', $1) RETURNING id",
    )
    .bind(fetched_at)
    .fetch_one(&pool)
    .await
    .expect("fx rate");
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES ('fx_markup', '{\"default_bp\":200,\"by_currency\":{\"USD\":250}}'::jsonb)",
    )
    .execute(&pool)
    .await
    .expect("fx_markup setting");

    let group_id: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, multiplier_bp) VALUES ('vip', 20000) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("group");
    sqlx::query(
        "INSERT INTO holiday_calendar (date, name, timezone) VALUES ('2026-01-05', '测试假日', 'Asia/Shanghai')",
    )
    .execute(&pool)
    .await
    .expect("holiday");

    // 其他 alias（用于错误场景）
    let alias_no_price: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('no-price') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("alias_no_price");
    insert_v1(&pool, alias_no_price).await;
    let alias_no_fx: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('no-fx-model') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("alias_no_fx");
    let no_fx_version = insert_v1(&pool, alias_no_fx).await;
    let no_fx_price: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'USD') RETURNING id",
    )
    .bind(alias_no_fx)
    .bind(no_fx_version)
    .fetch_one(&pool)
    .await
    .expect("no fx price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, prices) VALUES ($1, 'text_input', '{\"default\": 1000000}'::jsonb)",
    )
    .bind(no_fx_price)
    .execute(&pool)
    .await
    .expect("no fx item");
    sqlx::query(
        "INSERT INTO usage_mappings (alias_id, item_code, config) VALUES ($1, 'text_input', '\"usage.prompt_tokens\"'::jsonb)",
    )
    .bind(alias_no_fx)
    .execute(&pool)
    .await
    .expect("no fx mapping");

    let alias_bad_book: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('bad-book') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("alias_bad_book");
    let bad_book_version = insert_v1(&pool, alias_bad_book).await;
    sqlx::query(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme) \
         VALUES ($1, $2, 'USD', '{\"levels\":[{\"key\":\"only\",\"when\":{\"context\":\"<=1\"}}]}'::jsonb)",
    )
    .bind(alias_bad_book)
    .bind(bad_book_version)
    .execute(&pool)
    .await
    .expect("bad book price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, prices) \
         SELECT p.id, 'text_input', '{\"only\": 1000000}'::jsonb FROM model_prices p WHERE p.alias_id = $1",
    )
    .bind(alias_bad_book)
    .execute(&pool)
    .await
    .expect("bad book item");

    // 同一 alias 多协议路由：首条路由 protocol=anthropic_messages，次条=openai_chat。
    let alias_multi: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('multi-proto', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider1)
    .fetch_one(&pool)
    .await
    .expect("alias_multi");
    let multi_version = insert_v1(&pool, alias_multi).await;
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model, priority, protocols) VALUES \
         ($1, $3, $2, 'claude-3-sonnet', 10, ARRAY['anthropic_messages']::text[]), \
         ($1, $3, $2, 'gpt-4o-proxy', 20, ARRAY['openai_chat']::text[])",
    )
    .bind(alias_multi)
    .bind(channel)
    .bind(multi_version)
    .execute(&pool)
    .await
    .expect("multi protocol targets");
    let multi_price: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'USD') RETURNING id",
    )
    .bind(alias_multi)
    .bind(multi_version)
    .fetch_one(&pool)
    .await
    .expect("multi price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) VALUES \
         ($1, 'text_input', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb), \
         ($1, 'text_output', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb)",
    )
    .bind(multi_price)
    .execute(&pool)
    .await
    .expect("multi price items");

    // 无路由目标的 alias：默认协议 openai_chat。
    let alias_no_route: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('no-route', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider1)
    .fetch_one(&pool)
    .await
    .expect("alias_no_route");
    let no_route_version = insert_v1(&pool, alias_no_route).await;
    let no_route_price: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'USD') RETURNING id",
    )
    .bind(alias_no_route)
    .bind(no_route_version)
    .fetch_one(&pool)
    .await
    .expect("no route price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) VALUES \
         ($1, 'text_input', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb), \
         ($1, 'text_output', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb)",
    )
    .bind(no_route_price)
    .execute(&pool)
    .await
    .expect("no route price items");

    // ---------- 成功试算（任意 admin；默认取 alias 首条路由协议，无路由回退 openai_chat） ----------
    let before = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    let body = json!({
        "alias_id": alias,
        "usage": {
            "prompt_tokens": 500,
            "completion_tokens": 200,
            "prompt_tokens_details": {
                "text_tokens": 500,
                "cached_tokens": 0,
                "image_tokens": 0,
                "audio_tokens": 0
            },
            "completion_tokens_details": {
                "text_tokens": 200,
                "reasoning_tokens": 0,
                "audio_tokens": 0
            }
        },
        "requested_at": "2026-01-05T10:00:00+08:00",
        "group_id": group_id
    });
    let response = post_preview(&app, Some(&admin_token), &body).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(payload["level_key"], "base");
    assert_eq!(payload["schedule_rule_key"], "offpeak");
    assert_eq!(payload["mapping_misses"], json!([]));
    let charge = &payload["charge"];
    assert_eq!(charge["pricing_currency"], "USD");
    assert_eq!(charge["level_key"], "base");
    assert_eq!(charge["schedule_rule_key"], "offpeak");
    assert_eq!(charge["flags"]["mapping_miss"], false);
    assert_eq!(charge["fx"]["market_rate"], "7.1000000000");
    assert_eq!(charge["fx"]["effective_rate"], "7.2775000000");
    assert_eq!(charge["fx"]["markup_bp"], 250);
    assert_eq!(charge["fx_cost_cny_micro"], 374);
    assert_eq!(charge["total_pricing_micro"], 2100);
    assert_eq!(charge["total_market_cny_micro"], 14910);
    assert_eq!(charge["charge_cny_micro"], 15284);
    assert_eq!(charge["cost_cny_micro"], 1598);
    assert_eq!(charge["margin_cny_micro"], 13686);
    let lines = charge["lines"].as_array().expect("lines");
    assert_eq!(lines.len(), 3);
    let text_input = find_line(charge, "text_input");
    assert_eq!(text_input["qty_micro"], 500_000_000i64);
    assert_eq!(text_input["time_multiplier_bp"], 5000);
    assert_eq!(text_input["group_multiplier_bp"], 20000);
    assert_eq!(text_input["amount_pricing_micro"], 500);
    assert_eq!(text_input["amount_market_cny_micro"], 3550);
    assert_eq!(text_input["amount_cny_micro"], 3639);
    assert_eq!(text_input["fx_cost_cny_micro"], 89);
    assert_eq!(text_input["cost_amount_pricing_micro"], 125);
    assert_eq!(text_input["cost_amount_cny_micro"], 888);
    assert_eq!(text_input["fx_rate_id"], fx_id.to_string());
    assert_eq!(text_input["fx_market_rate"], "7.1000000000");
    assert_eq!(text_input["fx_effective_rate"], "7.2775000000");
    assert_eq!(text_input["fx_markup_bp"], 250);
    assert_eq!(text_input["fx_source"], "provider");
    let text_output = find_line(charge, "text_output");
    assert_eq!(text_output["qty_micro"], 200_000_000i64);
    assert_eq!(text_output["amount_pricing_micro"], 600);
    assert_eq!(text_output["amount_cny_micro"], 4367);
    assert_eq!(text_output["fx_cost_cny_micro"], 107);
    assert_eq!(text_output["cost_amount_cny_micro"], 710);
    let request_line = find_line(charge, "request");
    assert_eq!(request_line["qty_micro"], 1_000_000i64);
    assert_eq!(request_line["amount_pricing_micro"], 1000);
    assert_eq!(request_line["amount_cny_micro"], 7278);

    // 无副作用：不写 usage/audit/config_revisions/fx_rates
    let after = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    assert_eq!(before, after, "preview must not write any rows");

    // 与直接调用 mf-billing 结果一致
    let direct_book = compile_price_book(&PriceBookConfig {
        alias_id: Some(alias.to_string()),
        alias_name: "gpt-4o".into(),
        currency: "USD".into(),
        tier_scheme: json!({
            "levels": [
                {"key": "base", "when": {"context": "<=1000"}},
                {"key": "long", "when": {}}
            ]
        }),
        schedule: json!({
            "timezone": "Asia/Shanghai",
            "holiday_calendar": "CN",
            "rules": [
                {"key": "peak", "when": {"days": "mon-fri", "time": "09:00-12:00", "holiday": "exclude"}, "multiplier_bp": 10000},
                {"key": "offpeak", "when": {}, "multiplier_bp": 5000}
            ]
        }),
        items: vec![
            PriceItemConfig {
                item_code: "request".into(),
                unit: "request".into(),
                category: "fixed".into(),
                per_units: 1,
                prices: BTreeMap::from([("default".to_owned(), 1000)]),
                cost_prices: BTreeMap::from([("default".to_owned(), 0)]),
                cost_mode: "computed".into(),
                cost_mapping: None,
                status: "active".into(),
            },
            PriceItemConfig {
                item_code: "text_input".into(),
                unit: "token".into(),
                category: "input".into(),
                per_units: 1_000_000,
                prices: BTreeMap::from([("base".to_owned(), 1_000_000), ("long".to_owned(), 2_000_000)]),
                cost_prices: BTreeMap::from([("default".to_owned(), 500_000)]),
                cost_mode: "computed".into(),
                cost_mapping: None,
                status: "active".into(),
            },
            PriceItemConfig {
                item_code: "text_output".into(),
                unit: "token".into(),
                category: "output".into(),
                per_units: 1_000_000,
                prices: BTreeMap::from([("default".to_owned(), 3_000_000)]),
                cost_prices: BTreeMap::from([("default".to_owned(), 1_000_000)]),
                cost_mode: "computed".into(),
                cost_mapping: None,
                status: "active".into(),
            },
        ],
        mappings: BTreeMap::from([
            ("text_input".to_owned(), json!("usage.prompt_tokens")),
            ("text_output".to_owned(), json!("usage.completion_tokens")),
            ("request".to_owned(), json!({"constant": 1})),
        ]),
        config_revision: None,
    })
    .expect("direct book compile");
    let mut fx = FxSnapshot::empty();
    fx.insert(
        "USD",
        FxRate::new(Rate::parse_decimal("7.1000000000").unwrap(), 250)
            .unwrap()
            .with_metadata(
                Some(fx_id.to_string()),
                "provider".to_owned(),
                Some(fetched_at.fixed_offset()),
            ),
    );
    let direct_doc = UsageDoc::new(json!({"prompt_tokens": 500, "completion_tokens": 200}));
    let direct = price(&PriceInput {
        doc: &direct_doc,
        book: &direct_book,
        fx: &fx,
        group_bp: 20_000,
        channel_discount_bp: 10_000,
        sale_discount_source: "none",
        requested_at: DateTime::parse_from_rfc3339("2026-01-05T10:00:00+08:00").unwrap(),
        holidays: &HolidaySet::from_dates(["2026-01-05".parse().unwrap()]),
    })
    .expect("direct price");
    let response_charge: mf_billing::Charge =
        serde_json::from_value(charge.clone()).expect("deserialize charge");
    assert_eq!(
        response_charge, direct,
        "preview must match direct mf-billing"
    );

    // 同一 alias 多协议路由：不传 protocol 取首条路由协议（anthropic_messages）。
    let multi_usage = json!({
        "input_tokens": 1000,
        "output_tokens": 500,
        "output_tokens_details": {"thinking_tokens": 0},
        "prompt_tokens": 800,
        "completion_tokens": 300,
        "prompt_tokens_details": {
            "text_tokens": 800,
            "cached_tokens": 0,
            "image_tokens": 0,
            "audio_tokens": 0
        },
        "completion_tokens_details": {
            "text_tokens": 300,
            "reasoning_tokens": 0,
            "audio_tokens": 0
        }
    });
    let response = post_preview(
        &app,
        Some(&super_token),
        &json!({"alias_id": alias_multi, "usage": multi_usage}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "anthropic_messages");
    assert_eq!(payload["mapping_misses"], json!([]));
    assert_eq!(
        find_line(&payload["charge"], "text_input")["qty_micro"],
        1_000_000_000i64
    );
    assert_eq!(
        find_line(&payload["charge"], "text_output")["qty_micro"],
        500_000_000i64
    );

    // 显式指定 protocol=openai_chat 改用对应协议模板。
    let response = post_preview(
        &app,
        Some(&super_token),
        &json!({
            "alias_id": alias_multi,
            "protocol": "openai_chat",
            "usage": multi_usage
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(payload["mapping_misses"], json!([]));
    assert_eq!(
        find_line(&payload["charge"], "text_input")["qty_micro"],
        800_000_000i64
    );
    assert_eq!(
        find_line(&payload["charge"], "text_output")["qty_micro"],
        300_000_000i64
    );

    // alias 覆盖优先于协议模板（默认协议与显式协议均生效）。
    sqlx::query(
        "INSERT INTO usage_mappings (alias_id, item_code, config) \
         VALUES ($1, 'text_output', '{\"constant\": 7}'::jsonb)",
    )
    .bind(alias_multi)
    .execute(&pool)
    .await
    .expect("alias multi override");
    let before = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    let response = post_preview(
        &app,
        Some(&super_token),
        &json!({
            "alias_id": alias_multi,
            "protocol": "openai_chat",
            "usage": multi_usage
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(
        find_line(&payload["charge"], "text_output")["qty_micro"],
        7_000_000i64
    );
    let response = post_preview(
        &app,
        Some(&super_token),
        &json!({"alias_id": alias_multi, "usage": multi_usage}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "anthropic_messages");
    assert_eq!(
        find_line(&payload["charge"], "text_output")["qty_micro"],
        7_000_000i64
    );

    // 无路由目标默认 openai_chat。
    let response = post_preview(
        &app,
        Some(&super_token),
        &json!({
            "alias_id": alias_no_route,
            "usage": {"prompt_tokens": 400, "completion_tokens": 100}
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(
        find_line(&payload["charge"], "text_input")["qty_micro"],
        400_000_000i64
    );
    assert_eq!(
        find_line(&payload["charge"], "text_output")["qty_micro"],
        100_000_000i64
    );

    // fx_override 覆盖 DB 汇率与设置加价
    let body_override = json!({
        "alias_id": alias,
        "usage": {"prompt_tokens": 500, "completion_tokens": 200},
        "requested_at": "2026-01-05T10:00:00+08:00",
        "fx_override": {"currency": "USD", "market_rate": "7.0", "markup_bp": 100}
    });
    let response = post_preview(&app, Some(&admin_token), &body_override).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload = body_json(response).await;
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(payload["schedule_rule_key"], "offpeak");
    assert_eq!(payload["charge"]["fx"]["market_rate"], "7.0000000000");
    assert_eq!(payload["charge"]["fx"]["effective_rate"], "7.0700000000");
    assert_eq!(payload["charge"]["fx"]["markup_bp"], 100);
    assert_eq!(
        find_line(&payload["charge"], "text_input")["cost_amount_cny_micro"],
        875
    );

    // ---------- 错误场景 ----------
    // 未认证 401
    let response = post_preview(&app, None, &body).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // alias 不存在
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": Uuid::new_v4(), "usage": {}}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "alias_not_found"
    );

    // 无价格表
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias_no_price, "usage": {}}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "price_book_not_found"
    );

    // 缺汇率：临时移除 USD->CNY 汇率行触发 fx_missing，随后原样恢复（不影响无副作用计数断言）
    sqlx::query("DELETE FROM fx_rates")
        .execute(&pool)
        .await
        .expect("temporarily remove fx rate");
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias_no_fx, "usage": {"prompt_tokens": 1}}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(response).await["error"]["code"], "fx_missing");
    sqlx::query(
        "INSERT INTO fx_rates (base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at) \
         VALUES ('USD', 'CNY', 7.1000000000, 999, 7.2000000000, 'provider', $1)",
    )
    .bind(fetched_at)
    .execute(&pool)
    .await
    .expect("restore fx rate");

    // 无默认档（编译校验失败）
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias_bad_book, "usage": {"prompt_tokens": 1}}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_price_book"
    );

    // group 不存在
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias, "usage": {}, "group_id": Uuid::new_v4()}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "group_not_found"
    );

    // usage 非对象
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias, "usage": "oops"}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // 非法 JSON
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/v1/billing/preview")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from("{not-json"))
                .expect("build request"),
        )
        .await
        .expect("invalid json response");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // 未知字段
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias, "usage": {}, "extra": true}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // provider_id 参数已移除，传入即 400。
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias, "usage": {}, "provider_id": provider1}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // 非法 protocol。
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({"alias_id": alias, "usage": {}, "protocol": "unknown_protocol"}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // 非法 fx_override
    let response = post_preview(
        &app,
        Some(&admin_token),
        &json!({
            "alias_id": alias,
            "usage": {},
            "fx_override": {"currency": "usd", "market_rate": "7.0"}
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    // 错误请求同样无副作用
    let final_counts = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    assert_eq!(
        before, final_counts,
        "error preview paths must not write any rows"
    );

    cleanup(&maintenance, &db_name).await;
}
