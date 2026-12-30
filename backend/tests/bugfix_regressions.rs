//! 缺陷回归：BUG-006 迁移失败状态输出、BUG-008 停用管理员撤销会话、BUG-017 租户联系人清空。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::{build_app, AppState};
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

async fn create_database(maintenance: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_bugfix_{label}_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(maintenance)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    (pool, db_name)
}

async fn drop_database(maintenance: &str, pool: PgPool, db_name: &str) {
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

fn build_test_app(maintenance: &str, db_name: &str) -> axum::Router {
    let url = with_database(maintenance, db_name);
    let config = Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(url.clone()),
        "JWT_SECRET" => Some(JWT_SECRET.to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&url, None, Some(4)).expect("pools");
    build_app(AppState::new(pools, config).expect("state"))
}

async fn issue_admin(pool: &PgPool, username: &str, role: &str) -> (Uuid, String) {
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
    (admin_id, issued.token)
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
async fn migration_failure_reports_embedded_and_applied_versions() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping BUG-006 regression: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_database(&maintenance, "migration").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("initial migrations");
    let max_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("max migration version");
    sqlx::query("UPDATE _sqlx_migrations SET checksum = $2 WHERE version = $1")
        .bind(max_version)
        .bind(vec![0u8; 48])
        .execute(&pool)
        .await
        .expect("corrupt checksum");

    let error = mf_store::run_migrations(&pool)
        .await
        .expect_err("checksum mismatch must fail");
    let rendered = error.to_string();
    assert!(rendered.contains("embedded versions"), "{rendered}");
    assert!(rendered.contains("applied versions"), "{rendered}");
    assert!(
        rendered.contains(&format!("applied versions [1, 2")),
        "{rendered}"
    );
    assert!(
        rendered.contains(&format!("{max_version}")),
        "missing max version {max_version}: {rendered}"
    );
    drop_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn disabled_admin_sessions_are_revoked_and_not_revived() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping BUG-008 regression: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_database(&maintenance, "admin").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run migrations");
    let app = build_test_app(&maintenance, &db_name);
    let (_, super_token) = issue_admin(&pool, "super_fix", "super_admin").await;
    let (target_id, target_token) = issue_admin(&pool, "target_fix", "admin").await;

    let (status, _) = send(
        &app,
        Method::GET,
        "/api/admin/v1/auth/me",
        &target_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/admin-users/{target_id}"),
        &super_token,
        Some(json!({ "status": "disabled" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _) = send(
        &app,
        Method::GET,
        "/api/admin/v1/auth/me",
        &target_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let revoked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM admin_sessions WHERE admin_user_id = $1 AND revoked_at IS NOT NULL",
    )
    .bind(target_id)
    .fetch_one(&pool)
    .await
    .expect("count revoked sessions");
    assert_eq!(revoked, 1);

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/admin-users/{target_id}"),
        &super_token,
        Some(json!({ "status": "active" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = send(
        &app,
        Method::GET,
        "/api/admin/v1/auth/me",
        &target_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    drop_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn tenant_patch_clears_contact_fields_only_with_explicit_null() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping BUG-017 regression: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_database(&maintenance, "tenant").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run migrations");
    let app = build_test_app(&maintenance, &db_name);
    let (_, token) = issue_admin(&pool, "tenant_fix", "super_admin").await;
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug, contact_email, contact_phone) \
         VALUES ('Contact Tenant', 'contact-tenant', 'ops@acme.test', '13800000000') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert tenant");

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenants/{tenant_id}"),
        &token,
        Some(json!({ "contact_email": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["contact_email"].is_null(), "{body}");
    assert_eq!(body["contact_phone"], "13800000000");

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenants/{tenant_id}"),
        &token,
        Some(json!({ "remark": "仅更新备注" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["contact_phone"], "13800000000");

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenants/{tenant_id}"),
        &token,
        Some(json!({ "contact_phone": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["contact_phone"].is_null(), "{body}");

    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/tenants/{tenant_id}"),
        &token,
        Some(json!({ "contact_email": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    drop_database(&maintenance, pool, &db_name).await;
}
