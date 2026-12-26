//! REQ-047 后端集成测试：模型版本删除 API、生效版本自动切换、级联删除路由/价格与审计、
//! 零版本模型列表/详情/门户兼容、零版本创建路由/价格明确 409、零版本首版本自动生效。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::net::SocketAddr;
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

async fn create_isolated_pool(maintenance_url: &str) -> (PgPool, String) {
    let db_name = format!("mf_req047_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance_url)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(maintenance_url)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    (pool, db_name)
}

async fn drop_isolated_database(maintenance_url: &str, pool: PgPool, db_name: &str) {
    pool.close().await;
    if let Ok(admin) = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance_url)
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
    let (pool, db_name) = create_isolated_pool(&maintenance).await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    (pool, app, maintenance, db_name)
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

async fn issue_portal_token(pool: &PgPool, email: &str) -> String {
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ047', 'req047') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("tenant");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, $2, 'Portal User', 'owner') RETURNING id",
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

async fn send_json(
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
    let body = match body {
        Some(body) => {
            builder = builder.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&body).expect("serialize body"))
        }
        None => Body::empty(),
    };
    let mut request = builder.body(body).expect("build request");
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
    let response = app
        .clone()
        .oneshot(request)
        .await
        .expect("request response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .expect("count")
}

async fn create_provider(app: &axum::Router, token: &str, code: &str, name: &str) -> String {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/providers",
        token,
        Some(json!({"code": code, "name": name})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body["id"].as_str().expect("provider id").to_owned()
}

async fn create_channel(app: &axum::Router, token: &str, name: &str, base_url: &str) -> String {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/channels",
        token,
        Some(json!({"name": name, "base_url": base_url})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body["id"].as_str().expect("channel id").to_owned()
}

async fn create_model(app: &axum::Router, token: &str, provider_id: &str, name: &str) -> Value {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/models",
        token,
        Some(json!({"name": name, "provider_id": provider_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

async fn create_version(
    app: &axum::Router,
    token: &str,
    alias_id: &str,
    payload: Value,
) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        token,
        Some(payload),
    )
    .await
}

async fn create_target(
    app: &axum::Router,
    token: &str,
    alias_id: &str,
    payload: Value,
) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        token,
        Some(payload),
    )
    .await
}

async fn create_price(
    app: &axum::Router,
    token: &str,
    alias_id: &str,
    version_id: Option<&str>,
    amount: i64,
) -> (StatusCode, Value) {
    let mut payload = json!({
        "alias_id": alias_id,
        "currency": "CNY",
        "items": [{
            "item_code": "text_input",
            "per_units": 1000000,
            "prices": {"default": amount},
            "cost_prices": {"default": 0}
        }]
    });
    if let Some(version_id) = version_id {
        payload["version_id"] = json!(version_id);
    }
    send_json(
        app,
        Method::POST,
        "/api/admin/v1/models/prices",
        token,
        Some(payload),
    )
    .await
}

async fn audit_for_target(
    pool: &PgPool,
    action: &str,
    target_id: &str,
) -> (Value, Option<String>, Option<String>, Option<String>) {
    sqlx::query_as(
        "SELECT detail, request_id, target_type, host(ip_address) FROM audit_logs \
         WHERE action = $1 AND target_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(action)
    .bind(target_id)
    .fetch_one(pool)
    .await
    .expect("audit row")
}

async fn portal_model_names(app: &axum::Router, token: &str) -> Vec<String> {
    let (status, body) = send_json(app, Method::GET, "/api/portal/v1/models", token, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .map(|item| item["name"].as_str().expect("name").to_owned())
        .collect()
}

#[tokio::test]
async fn req047_delete_non_active_and_active_auto_switch() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-047 delete/auto-switch test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin047del").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_id = create_channel(&app, &token, "channel-a", "https://a.example.test").await;

    let model = create_model(&app, &token, &provider_id, "version-delete-model").await;
    let alias_id = model["id"].as_str().expect("alias id").to_owned();
    let v1_id = model["active_version_id"]
        .as_str()
        .expect("v1 id")
        .to_owned();

    let (status, v2) = create_version(
        &app,
        &token,
        &alias_id,
        json!({"version": "v2", "copy_from_version_id": null}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v2}");
    let v2_id = v2["id"].as_str().expect("v2 id").to_owned();
    let (status, v3) = create_version(
        &app,
        &token,
        &alias_id,
        json!({"version": "v3", "copy_from_version_id": null}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v3}");
    let v3_id = v3["id"].as_str().expect("v3 id").to_owned();
    let (status, v4) = create_version(
        &app,
        &token,
        &alias_id,
        json!({"version": "v4", "copy_from_version_id": null}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v4}");
    let v4_id = v4["id"].as_str().expect("v4 id").to_owned();

    // 可控 created_at：v3 最新、v4 次之，用于验证删除生效版本时按 created_at 最新自动切换。
    for (version_id, hours) in [(&v1_id, 5), (&v2_id, 4), (&v4_id, 2), (&v3_id, 1)] {
        sqlx::query(
            "UPDATE model_versions SET created_at = now() - make_interval(hours => $2) WHERE id = $1",
        )
        .bind(Uuid::parse_str(version_id).expect("version uuid"))
        .bind(hours)
        .execute(&pool)
        .await
        .expect("set created_at");
    }

    // 每个版本各建 1 条路由 + 1 份价格（含明细）。
    for (version_id, upstream, amount) in [
        (&v1_id, "v1-upstream", 100),
        (&v2_id, "v2-upstream", 200),
        (&v3_id, "v3-upstream", 300),
        (&v4_id, "v4-upstream", 400),
    ] {
        let (status, target) = create_target(
            &app,
            &token,
            &alias_id,
            json!({"channel_id": channel_id, "upstream_model": upstream, "version_id": version_id}),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{target}");
        let (status, price) = create_price(&app, &token, &alias_id, Some(version_id), amount).await;
        assert_eq!(status, StatusCode::CREATED, "{price}");
        assert_eq!(price["version_id"], version_id.as_str());
    }
    let v2_price_id: Uuid = sqlx::query_scalar("SELECT id FROM model_prices WHERE version_id = $1")
        .bind(Uuid::parse_str(&v2_id).expect("v2 uuid"))
        .fetch_one(&pool)
        .await
        .expect("v2 price id");

    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_price_items WHERE price_id = '{v2_price_id}'")
        )
        .await,
        1
    );

    // 1) 删除非生效版本 v2：级联删除其路由/价格/明细，其他版本不变。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(body, Value::Null);
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_versions WHERE id = '{v2_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM route_targets WHERE version_id = '{v2_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_prices WHERE version_id = '{v2_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_price_items WHERE price_id = '{v2_price_id}'")
        )
        .await,
        0
    );
    let statuses: Vec<(String, String)> = sqlx::query_as(
        "SELECT version, status FROM model_versions WHERE alias_id = $1 ORDER BY version",
    )
    .bind(Uuid::parse_str(&alias_id).expect("alias uuid"))
    .fetch_all(&pool)
    .await
    .expect("version statuses");
    assert_eq!(
        statuses,
        vec![
            ("v1".to_owned(), "active".to_owned()),
            ("v3".to_owned(), "inactive".to_owned()),
            ("v4".to_owned(), "inactive".to_owned()),
        ]
    );
    for version_id in [&v1_id, &v3_id, &v4_id] {
        assert_eq!(
            count(
                &pool,
                &format!("SELECT count(*) FROM route_targets WHERE version_id = '{version_id}'")
            )
            .await,
            1
        );
        assert_eq!(
            count(
                &pool,
                &format!("SELECT count(*) FROM model_prices WHERE version_id = '{version_id}'")
            )
            .await,
            1
        );
    }
    let (delete_detail, request_id, target_type, ip_address) =
        audit_for_target(&pool, "model_version.delete", &v2_id).await;
    assert_eq!(target_type.as_deref(), Some("model_version"));
    assert!(request_id.as_deref().is_some_and(|value| !value.is_empty()));
    assert_eq!(ip_address.as_deref(), Some("127.0.0.1"));
    assert_eq!(delete_detail["alias_id"], alias_id.as_str());
    assert_eq!(delete_detail["version_id"], v2_id.as_str());
    assert_eq!(delete_detail["version"], "v2");
    assert_eq!(delete_detail["was_active"], false);
    assert_eq!(delete_detail["deleted_route_count"], 1);
    assert_eq!(delete_detail["deleted_price_count"], 1);
    assert_eq!(delete_detail["auto_activated_version_id"], Value::Null);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_logs WHERE action = 'model_version.activate'"
        )
        .await,
        0
    );

    // 2) 删除生效版本 v1：剩余版本中 created_at 最新的 v3 自动生效（而非 v4），保持单活并写两条审计。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let statuses: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT version, status, activated_at IS NOT NULL FROM model_versions \
         WHERE alias_id = $1 ORDER BY version",
    )
    .bind(Uuid::parse_str(&alias_id).expect("alias uuid"))
    .fetch_all(&pool)
    .await
    .expect("version statuses after active delete");
    assert_eq!(
        statuses,
        vec![
            ("v3".to_owned(), "active".to_owned(), true),
            ("v4".to_owned(), "inactive".to_owned(), false),
        ]
    );
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM model_versions \
                 WHERE alias_id = '{alias_id}' AND status = 'active'"
            )
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM route_targets WHERE version_id = '{v1_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_prices WHERE version_id = '{v1_id}'")
        )
        .await,
        0
    );
    let (delete_detail, _, _, _) = audit_for_target(&pool, "model_version.delete", &v1_id).await;
    assert_eq!(delete_detail["alias_id"], alias_id.as_str());
    assert_eq!(delete_detail["version_id"], v1_id.as_str());
    assert_eq!(delete_detail["version"], "v1");
    assert_eq!(delete_detail["was_active"], true);
    assert_eq!(delete_detail["deleted_route_count"], 1);
    assert_eq!(delete_detail["deleted_price_count"], 1);
    assert_eq!(delete_detail["auto_activated_version_id"], v3_id.as_str());
    let (activate_detail, activate_request_id, activate_target_type, activate_ip) =
        audit_for_target(&pool, "model_version.activate", &v3_id).await;
    assert_eq!(activate_target_type.as_deref(), Some("model_version"));
    assert!(activate_request_id
        .as_deref()
        .is_some_and(|value| !value.is_empty()));
    assert_eq!(activate_ip.as_deref(), Some("127.0.0.1"));
    assert_eq!(activate_detail["alias_id"], alias_id.as_str());
    assert_eq!(activate_detail["version_id"], v3_id.as_str());
    assert_eq!(activate_detail["version"], "v3");
    assert_eq!(
        activate_detail["previous_active_version_id"],
        v1_id.as_str()
    );
    assert_eq!(activate_detail["auto_activated"], true);
    assert_eq!(activate_detail["trigger"], "model_version.delete");

    // 模型摘要与版本列表同步反映 active v3 + 2 个版本 + v3 的 1 条路由。
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["active_version_id"], v3_id.as_str());
    assert_eq!(detail["active_version"], "v3");
    assert_eq!(detail["version_count"], 2);
    assert_eq!(detail["target_count"], 1);
    assert_eq!(detail["is_listed"], true);
    let (status, versions) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{versions}");
    let items = versions["items"].as_array().expect("versions");
    assert_eq!(items.len(), 2);
    let v3_row = items
        .iter()
        .find(|item| item["id"] == v3_id.as_str())
        .expect("v3 row");
    assert_eq!(v3_row["status"], "active");
    assert!(v3_row["activated_at"].is_string());

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req047_zero_version_compat_and_first_version_auto_activate() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-047 zero-version test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin047zero").await;
    let portal_token = issue_portal_token(&pool, "owner047@example.local").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_id =
        create_channel(&app, &token, "channel-zero", "https://zero.example.test").await;

    let model = create_model(&app, &token, &provider_id, "zero-version-model").await;
    let alias_id = model["id"].as_str().expect("alias id").to_owned();
    let v1_id = model["active_version_id"]
        .as_str()
        .expect("v1 id")
        .to_owned();
    let listed_model = create_model(&app, &token, &provider_id, "listed-other-model").await;
    let listed_alias = listed_model["id"].as_str().expect("listed id").to_owned();
    let (status, listed_target) = create_target(
        &app,
        &token,
        &listed_alias,
        json!({"channel_id": channel_id, "upstream_model": "listed-upstream"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{listed_target}");

    let (status, target) = create_target(
        &app,
        &token,
        &alias_id,
        json!({"channel_id": channel_id, "upstream_model": "zero-upstream"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let (status, price) = create_price(&app, &token, &alias_id, None, 100).await;
    assert_eq!(status, StatusCode::CREATED, "{price}");
    assert_eq!(price["version_id"], v1_id.as_str());
    let initial_portal = portal_model_names(&app, &portal_token).await;
    assert!(initial_portal.contains(&"zero-version-model".to_owned()));
    assert!(initial_portal.contains(&"listed-other-model".to_owned()));

    // 删除最后一个版本 → 模型进入零版本状态。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_versions WHERE alias_id = '{alias_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM route_targets WHERE alias_id = '{alias_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_prices WHERE alias_id = '{alias_id}'")
        )
        .await,
        0
    );
    let (delete_detail, _, _, _) = audit_for_target(&pool, "model_version.delete", &v1_id).await;
    assert_eq!(delete_detail["was_active"], true);
    assert_eq!(delete_detail["deleted_route_count"], 1);
    assert_eq!(delete_detail["deleted_price_count"], 1);
    assert_eq!(delete_detail["auto_activated_version_id"], Value::Null);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_logs WHERE action = 'model_version.activate'"
        )
        .await,
        0
    );

    // 零版本模型详情/列表/版本列表/门户均正常，且门户不返回该模型。
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["active_version_id"], Value::Null);
    assert_eq!(detail["active_version"], Value::Null);
    assert_eq!(detail["version_count"], 0);
    assert_eq!(detail["is_listed"], false);
    assert_eq!(detail["target_count"], 0);
    assert_eq!(detail["status"], "active");
    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=zero-version-model",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let row = list["items"]
        .as_array()
        .expect("list items")
        .iter()
        .find(|item| item["id"] == alias_id.as_str())
        .expect("zero-version row");
    assert_eq!(row["active_version_id"], Value::Null);
    assert_eq!(row["active_version"], Value::Null);
    assert_eq!(row["version_count"], 0);
    assert_eq!(row["is_listed"], false);
    assert_eq!(row["target_count"], 0);
    let (status, versions) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{versions}");
    assert_eq!(versions["items"], json!([]));
    let names = portal_model_names(&app, &portal_token).await;
    assert!(
        !names.contains(&"zero-version-model".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"listed-other-model".to_owned()),
        "{names:?}"
    );
    let (status, global_targets) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?alias_id={alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{global_targets}");
    assert_eq!(global_targets["total"], 0);
    assert_eq!(global_targets["items"], json!([]));
    let (status, prices) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{prices}");
    assert_eq!(prices["total"], 0);
    assert_eq!(prices["items"], json!([]));

    // 零版本模型未指定版本创建路由/价格 → 409 model_version_required；指定已不存在版本 → 404。
    let (status, target_err) = create_target(
        &app,
        &token,
        &alias_id,
        json!({"channel_id": channel_id, "upstream_model": "no-version-target"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{target_err}");
    assert_eq!(target_err["error"]["code"], "model_version_required");
    assert_eq!(
        target_err["error"]["message"],
        "该模型暂无版本，请先在版本管理中创建版本"
    );
    let (status, target_err) = create_target(
        &app,
        &token,
        &alias_id,
        json!({"channel_id": channel_id, "upstream_model": "deleted-version-target", "version_id": v1_id}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{target_err}");
    let (status, price_err) = create_price(&app, &token, &alias_id, None, 100).await;
    assert_eq!(status, StatusCode::CONFLICT, "{price_err}");
    assert_eq!(price_err["error"]["code"], "model_version_required");
    let (status, price_err) = create_price(&app, &token, &alias_id, Some(&v1_id), 100).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{price_err}");
    let (status, preview_err) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({"alias_id": alias_id, "usage": {"prompt_tokens": 100}})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{preview_err}");
    assert_eq!(preview_err["error"]["code"], "version_not_found");
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM route_targets WHERE alias_id = '{alias_id}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_prices WHERE alias_id = '{alias_id}'")
        )
        .await,
        0
    );

    // 零版本模型创建首个版本 → 自动 active；再建版本 → 默认 inactive。
    let (status, new_v1) = create_version(&app, &token, &alias_id, json!({"version": "v1"})).await;
    assert_eq!(status, StatusCode::CREATED, "{new_v1}");
    assert_eq!(new_v1["status"], "active");
    assert!(new_v1["activated_at"].is_string());
    assert_eq!(new_v1["route_count"], 0);
    assert_eq!(
        new_v1["price_summary"],
        json!({"has_price": false, "currency": null, "item_count": 0})
    );
    let new_v1_id = new_v1["id"].as_str().expect("new v1 id").to_owned();
    let (create_detail, _, _, _) =
        audit_for_target(&pool, "model_version.create", &new_v1_id).await;
    assert_eq!(create_detail["auto_activated"], true);
    assert_eq!(create_detail["alias_id"], alias_id.as_str());
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM model_versions \
                 WHERE alias_id = '{alias_id}' AND status = 'active'"
            )
        )
        .await,
        1
    );

    let (status, new_v2) = create_version(&app, &token, &alias_id, json!({"version": "v2"})).await;
    assert_eq!(status, StatusCode::CREATED, "{new_v2}");
    assert_eq!(new_v2["status"], "inactive");
    assert_eq!(new_v2["activated_at"], Value::Null);
    let new_v2_id = new_v2["id"].as_str().expect("new v2 id").to_owned();
    let (create_detail, _, _, _) =
        audit_for_target(&pool, "model_version.create", &new_v2_id).await;
    assert_eq!(create_detail["auto_activated"], false);
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["active_version_id"], new_v1_id.as_str());
    assert_eq!(detail["active_version"], "v1");
    assert_eq!(detail["version_count"], 2);
    assert_eq!(detail["target_count"], 0);
    assert_eq!(detail["is_listed"], false);

    // 有 active 后默认创建走 active；显式指定 v2 同样成功。
    let (status, default_target) = create_target(
        &app,
        &token,
        &alias_id,
        json!({"channel_id": channel_id, "upstream_model": "default-v1"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{default_target}");
    assert_eq!(default_target["version_id"], new_v1_id.as_str());
    let (status, default_price) = create_price(&app, &token, &alias_id, None, 100).await;
    assert_eq!(status, StatusCode::CREATED, "{default_price}");
    assert_eq!(default_price["version_id"], new_v1_id.as_str());
    assert_eq!(default_price["is_active_version"], true);
    let (status, explicit_target) = create_target(
        &app,
        &token,
        &alias_id,
        json!({"channel_id": channel_id, "upstream_model": "explicit-v2", "version_id": new_v2_id}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{explicit_target}");
    assert_eq!(explicit_target["version_id"], new_v2_id.as_str());
    let (status, explicit_price) =
        create_price(&app, &token, &alias_id, Some(&new_v2_id), 200).await;
    assert_eq!(status, StatusCode::CREATED, "{explicit_price}");
    assert_eq!(explicit_price["version_id"], new_v2_id.as_str());
    assert_eq!(explicit_price["is_active_version"], false);

    // 删除当前生效的首版本 → 剩余 v2 自动生效（携带其路由/价格）。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{new_v1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (delete_detail, _, _, _) =
        audit_for_target(&pool, "model_version.delete", &new_v1_id).await;
    assert_eq!(delete_detail["was_active"], true);
    assert_eq!(delete_detail["deleted_route_count"], 1);
    assert_eq!(delete_detail["deleted_price_count"], 1);
    assert_eq!(
        delete_detail["auto_activated_version_id"],
        new_v2_id.as_str()
    );
    let (activate_detail, _, _, _) =
        audit_for_target(&pool, "model_version.activate", &new_v2_id).await;
    assert_eq!(activate_detail["auto_activated"], true);
    assert_eq!(
        activate_detail["previous_active_version_id"],
        new_v1_id.as_str()
    );
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["active_version_id"], new_v2_id.as_str());
    assert_eq!(detail["active_version"], "v2");
    assert_eq!(detail["version_count"], 1);
    assert_eq!(detail["target_count"], 1);
    assert_eq!(detail["is_listed"], true);

    // 再次删除最后一个版本 → 重新回到零版本状态。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{new_v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (delete_detail, _, _, _) =
        audit_for_target(&pool, "model_version.delete", &new_v2_id).await;
    assert_eq!(delete_detail["was_active"], true);
    assert_eq!(delete_detail["auto_activated_version_id"], Value::Null);
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["active_version_id"], Value::Null);
    assert_eq!(detail["active_version"], Value::Null);
    assert_eq!(detail["version_count"], 0);
    assert_eq!(detail["target_count"], 0);
    assert_eq!(detail["is_listed"], false);
    let names = portal_model_names(&app, &portal_token).await;
    assert!(
        !names.contains(&"zero-version-model".to_owned()),
        "{names:?}"
    );

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req047_delete_not_found_or_cross_model_returns_404_without_side_effects() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-047 not-found test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin047nf").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_id = create_channel(&app, &token, "channel-nf", "https://nf.example.test").await;

    let model_a = create_model(&app, &token, &provider_id, "model-a").await;
    let alias_a = model_a["id"].as_str().expect("alias a").to_owned();
    let a_v1 = model_a["active_version_id"]
        .as_str()
        .expect("a v1")
        .to_owned();
    let (status, a_v2) = create_version(
        &app,
        &token,
        &alias_a,
        json!({"version": "v2", "copy_from_version_id": null}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{a_v2}");
    let a_v2_id = a_v2["id"].as_str().expect("a v2").to_owned();
    let model_b = create_model(&app, &token, &provider_id, "model-b").await;
    let alias_b = model_b["id"].as_str().expect("alias b").to_owned();
    let b_v1 = model_b["active_version_id"]
        .as_str()
        .expect("b v1")
        .to_owned();

    let (status, target_a) = create_target(
        &app,
        &token,
        &alias_a,
        json!({"channel_id": channel_id, "upstream_model": "a-v2-upstream", "version_id": a_v2_id}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_a}");
    let (status, price_a) = create_price(&app, &token, &alias_a, Some(&a_v2_id), 100).await;
    assert_eq!(status, StatusCode::CREATED, "{price_a}");
    let (status, target_b) = create_target(
        &app,
        &token,
        &alias_b,
        json!({"channel_id": channel_id, "upstream_model": "b-v1-upstream"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_b}");
    let (status, price_b) = create_price(&app, &token, &alias_b, None, 100).await;
    assert_eq!(status, StatusCode::CREATED, "{price_b}");

    let audit_before = count(&pool, "SELECT count(*) FROM audit_logs").await;
    let versions_before = count(&pool, "SELECT count(*) FROM model_versions").await;
    let targets_before = count(&pool, "SELECT count(*) FROM route_targets").await;
    let prices_before = count(&pool, "SELECT count(*) FROM model_prices").await;
    let items_before = count(&pool, "SELECT count(*) FROM model_price_items").await;
    let revisions_before = count(&pool, "SELECT count(*) FROM config_revisions").await;

    // 别名下不存在的版本 → 404。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/versions/{}", Uuid::new_v4()),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // 跨模型版本（alias_a + model_b 的版本）→ 404。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/versions/{b_v1}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // 不存在的别名 + 有效版本 → 404。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{}/versions/{a_v1}", Uuid::new_v4()),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // 非法 UUID → 400。
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/versions/not-a-uuid"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "invalid_request");
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/not-a-uuid/versions/{a_v1}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "invalid_request");

    assert_eq!(
        count(&pool, "SELECT count(*) FROM audit_logs").await,
        audit_before
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM model_versions").await,
        versions_before
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM route_targets").await,
        targets_before
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM model_prices").await,
        prices_before
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM model_price_items").await,
        items_before
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM config_revisions").await,
        revisions_before
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_logs WHERE action = 'model_version.delete'"
        )
        .await,
        0
    );
    // model_b v1 及其路由/价格完好。
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM route_targets WHERE version_id = '{b_v1}'")
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_prices WHERE version_id = '{b_v1}'")
        )
        .await,
        1
    );
    drop_isolated_database(&maintenance, pool, &db_name).await;
}
