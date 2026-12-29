//! REQ-061 角色权限矩阵：运营 / 财务 / 历史管理员 / 超管的后端权限边界与财务字段脱敏。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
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
    let db_name = format!("mf_req061_roles_{}", Uuid::new_v4().simple());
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

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let payload = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(payload).expect("build request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, body)
}

#[tokio::test]
async fn req061_role_permissions_and_financial_redaction() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-061 role permission test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let operations = issue_token(&pool, "ops061", "operations").await;
    let finance = issue_token(&pool, "fin061", "finance").await;
    let admin = issue_token(&pool, "admin061", "admin").await;

    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('RBAC Tenant', 'rbac-tenant') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant");
    sqlx::query("INSERT INTO wallets (tenant_id, balance, currency) VALUES ($1, 1000000, 'CNY')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .expect("wallet");

    // 租户限流：运营可管理；财务只读；0 值拒绝；租户编辑不再接受 RPM/TPM 字段。
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenants/{tenant_id}"),
        &operations,
        Some(json!({"rpm_limit": 60})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, created) = send(
        &app,
        Method::POST,
        "/api/admin/v1/tenant-rate-limits",
        &operations,
        Some(json!({"tenant_id": tenant_id, "rpm_limit": 60, "tpm_limit": 100000})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "operations create tenant limit: {created}"
    );
    assert_eq!(created["rpm_limit"], 60);
    assert_eq!(created["tpm_limit"], 100_000);
    let rate_limit_id = created["id"].as_str().expect("id").to_owned();

    let (status, _) = send(
        &app,
        Method::POST,
        "/api/admin/v1/tenant-rate-limits",
        &finance,
        Some(json!({"tenant_id": tenant_id, "rpm_limit": 10})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, listed) = send(
        &app,
        Method::GET,
        "/api/admin/v1/tenant-rate-limits",
        &finance,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["total"], 1);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenant-rate-limits/{rate_limit_id}"),
        &operations,
        Some(json!({"rpm_limit": 0})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, updated) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenant-rate-limits/{rate_limit_id}"),
        &operations,
        Some(json!({"rpm_limit": 30, "tpm_limit": null})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["rpm_limit"], 30);
    assert!(updated["tpm_limit"].is_null());
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/tenant-rate-limits/{rate_limit_id}"),
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let channel_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url, cost_discount_bp) \
         VALUES ('rbac-channel', 'https://rbac.example.test/v1', 10000) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel");

    let request_id = "rbac-usage-request";
    sqlx::query(
        "INSERT INTO usage_requests \
             (request_id, tenant_id, key_prefix, key_name, model, channel_id, channel_name, \
              status, prompt_tokens, completion_tokens, total_tokens, cost_micro, \
              upstream_cost_micro, duration_ms) \
         VALUES ($1, $2, 'sk-mf-Rbac', 'rbac-key', 'gpt-6-2-sol', $3, 'rbac-channel', \
              'success', 100, 50, 150, 1000000, 400000, 800)",
    )
    .bind(request_id)
    .bind(tenant_id)
    .bind(channel_id)
    .execute(&pool)
    .await
    .expect("usage request");

    // /auth/me 返回角色权限列表
    let (status, me) = send(
        &app,
        Method::GET,
        "/api/admin/v1/auth/me",
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["role"], "operations");
    let perms = me["permissions"].as_array().expect("permissions");
    assert!(perms.iter().any(|item| item == "usage:read"));
    assert!(!perms.iter().any(|item| item == "usage:financial"));

    // 运营：可见运营接口、不可见财务/系统接口
    for uri in [
        "/api/admin/v1/tenants/tree",
        "/api/admin/v1/channels",
        "/api/admin/v1/models",
        "/api/admin/v1/route-targets",
        "/api/admin/v1/usage/requests",
        "/api/admin/v1/usage/overview",
        "/api/admin/v1/tenant-rate-limits",
    ] {
        let (status, body) = send(&app, Method::GET, uri, &operations, None).await;
        assert_eq!(status, StatusCode::OK, "operations GET {uri}: {body}");
    }
    for uri in [
        "/api/admin/v1/wallets",
        "/api/admin/v1/recharge-orders",
        "/api/admin/v1/tenant-discounts",
        "/api/admin/v1/billing-schedules",
        "/api/admin/v1/billing-items",
        "/api/admin/v1/usage/report",
        "/api/admin/v1/audit-logs",
        "/api/admin/v1/admin-users",
    ] {
        let (status, body) = send(&app, Method::GET, uri, &operations, None).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "operations GET {uri}: {body}"
        );
    }

    // 运营：设置仅返回 platform_name，租户余额/用量财务字段脱敏
    let (status, settings) = send(
        &app,
        Method::GET,
        "/api/admin/v1/settings",
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let keys: Vec<&str> = settings["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["key"].as_str())
        .collect();
    assert_eq!(keys, vec!["platform_name"]);

    let (status, tree) = send(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=20",
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tree}");
    assert_eq!(tree["items"][0]["balance"], 0);
    let (_, finance_tree) = send(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=20",
        &finance,
        None,
    )
    .await;
    assert_eq!(finance_tree["items"][0]["balance"], 1_000_000);

    let (status, overview) = send(
        &app,
        Method::GET,
        "/api/admin/v1/usage/overview",
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["cost_micro"], 0);
    assert_eq!(overview["upstream_cost_micro"], 0);
    assert_eq!(overview["profit_micro"], 0);
    assert_eq!(overview["channels"][0]["cost_micro"], 0);
    assert_eq!(overview["channels"][0]["profit_micro"], 0);

    let (_, list) = send(
        &app,
        Method::GET,
        "/api/admin/v1/usage/requests?page=1&page_size=20",
        &operations,
        None,
    )
    .await;
    assert_eq!(list["items"][0]["cost_micro"], 0);
    assert_eq!(list["items"][0]["upstream_cost_micro"], 0);

    let (status, detail) = send(
        &app,
        Method::GET,
        &format!("/api/admin/v1/usage/requests/{request_id}"),
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["cost_micro"], 0);
    assert_eq!(detail["upstream_cost_micro"], 0);
    assert!(detail["price_snapshot"].is_null());

    let (_, finance_detail) = send(
        &app,
        Method::GET,
        &format!("/api/admin/v1/usage/requests/{request_id}"),
        &finance,
        None,
    )
    .await;
    assert_eq!(finance_detail["cost_micro"], 1_000_000);
    assert_eq!(finance_detail["upstream_cost_micro"], 400_000);

    // 运营：可编辑渠道基础字段，但不能修改成本折扣；无成本折扣专用端点权限
    let (status, updated) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &operations,
        Some(json!({"remark": "ops-updated"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &operations,
        Some(json!({"cost_discount_bp": 5000})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}/cost-discount"),
        &operations,
        Some(json!({"cost_discount_bp": 5000})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &operations,
        Some(json!({
            "name": "ops-new-channel",
            "base_url": "https://ops.example.test/v1",
            "cost_discount_bp": 5000
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 运营：模型普通更新允许（随机 id 404 证明通过权限），模型折扣/价格写 403
    let missing = Uuid::new_v4();
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{missing}"),
        &operations,
        Some(json!({"description": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{missing}"),
        &operations,
        Some(json!({"discount_bp": 8000})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &operations,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 财务：财务/折扣/价格/计费项/审计可用，运维与系统写不可用
    for uri in [
        "/api/admin/v1/wallets",
        "/api/admin/v1/recharge-orders",
        "/api/admin/v1/tenant-discounts",
        "/api/admin/v1/billing-schedules",
        "/api/admin/v1/billing-items",
        "/api/admin/v1/usage-mappings",
        "/api/admin/v1/audit-logs",
        "/api/admin/v1/usage/report",
        "/api/admin/v1/fx/rates",
        "/api/admin/v1/models/prices",
        "/api/admin/v1/tenant-rate-limits",
    ] {
        let (status, body) = send(&app, Method::GET, uri, &finance, None).await;
        assert_eq!(status, StatusCode::OK, "finance GET {uri}: {body}");
    }
    for (method, uri, body) in [
        (Method::GET, "/api/admin/v1/route-targets", None),
        (Method::GET, "/api/admin/v1/config/revisions/latest", None),
        (
            Method::POST,
            "/api/admin/v1/channels",
            Some(json!({"name":"x","base_url":"https://x.test"})),
        ),
        (Method::GET, "/api/admin/v1/admin-users", None),
    ] {
        let (status, response) = send(&app, method, uri, &finance, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "finance {uri}: {response}");
    }
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &finance,
        Some(json!({"name": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{missing}"),
        &finance,
        Some(json!({"description": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{missing}"),
        &finance,
        Some(json!({"discount_bp": 8000})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings/apply-template",
        &finance,
        Some(json!({"protocol":"openai_chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 财务：设置只读 platform_name 与 fx_*，不含门户开关；FX 写走专用端点
    let (status, finance_settings) =
        send(&app, Method::GET, "/api/admin/v1/settings", &finance, None).await;
    assert_eq!(status, StatusCode::OK);
    let finance_keys: Vec<&str> = finance_settings["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["key"].as_str())
        .collect();
    assert!(finance_keys.contains(&"platform_name"));
    assert!(finance_keys.contains(&"fx_markup"));
    assert!(!finance_keys.contains(&"portal_registration_enabled"));
    let (status, _) = send(
        &app,
        Method::PATCH,
        "/api/admin/v1/settings",
        &finance,
        Some(json!({"values": {"platform_name": "x"}})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, fx) = send(
        &app,
        Method::PATCH,
        "/api/admin/v1/fx/settings",
        &finance,
        Some(json!({"values": {"fx_markup": {"default_bp": 250, "by_currency": {}}}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fx}");
    for (token, label) in [(&operations, "operations"), (&admin, "admin")] {
        let (status, _) = send(
            &app,
            Method::PATCH,
            "/api/admin/v1/fx/settings",
            token,
            Some(json!({"values": {"fx_markup": {"default_bp": 250, "by_currency": {}}}})),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{label} fx write");
    }

    // 财务：渠道列表脱敏 auth_config，可改成本折扣，不可改其他字段
    let (status, channels) =
        send(&app, Method::GET, "/api/admin/v1/channels", &finance, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(channels["items"][0].get("auth_config").is_none());
    let (status, ops_channels) = send(
        &app,
        Method::GET,
        "/api/admin/v1/channels",
        &operations,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(ops_channels["items"][0].get("auth_config").is_some());
    let (status, updated) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}/cost-discount"),
        &finance,
        Some(json!({"cost_discount_bp": 6000})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["cost_discount_bp"], 6000);

    // 财务：时段规则写操作可用（历史 admin 仍 403）
    let schedule_body = json!({
        "name": "Finance Schedule",
        "description": "rbac",
        "timezone": "Asia/Shanghai",
        "holiday_calendar": "",
        "rules": [{"key": "base", "when": {}, "multiplier_bp": 10000}]
    });
    let (status, schedule) = send(
        &app,
        Method::POST,
        "/api/admin/v1/billing-schedules",
        &finance,
        Some(schedule_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{schedule}");
    let (status, _) = send(
        &app,
        Method::POST,
        "/api/admin/v1/billing-schedules",
        &admin,
        Some(json!({"name": "Admin Schedule", "rules": [{"when": {}, "multiplier_bp": 10000}]})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    cleanup(&maintenance, pool, &db_name).await;
}
