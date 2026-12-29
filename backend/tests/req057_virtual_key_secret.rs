//! REQ-057 后端集成测试：迁移 0042（virtual_keys.key_ciphertext 可空 text + 中文 COMMENT、
//! fresh 1..42 / upgrade 1..41→42 / 0042 重跑×2 幂等）、虚拟 Key 明文加密存储与查看接口
//! （新建 Key 可查看、旧 Key 409 key_secret_unavailable、跨租户/未分配 member 404、
//! 列表/详情不泄露明文/密文且 secret_available 正确、Cache-Control: no-store、
//! 审计仅含 tenant_id/key_id/name/key_prefix 且无明文/密文）。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::path::{Path, PathBuf};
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

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req057_{label}_{}", Uuid::new_v4().simple());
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

async fn apply_migration_files(connection: &mut PgConnection, from: u32, to: u32) {
    let mut files: Vec<(u32, PathBuf)> = std::fs::read_dir(migrations_dir())
        .expect("read migrations dir")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.ends_with(".sql") {
                return None;
            }
            let version = name.get(..4)?.parse::<u32>().ok()?;
            Some((version, path))
        })
        .filter(|(version, _)| (from..=to).contains(version))
        .collect();
    files.sort_by_key(|(version, _)| *version);
    assert_eq!(files.first().map(|(version, _)| *version), Some(from));
    assert_eq!(files.last().map(|(version, _)| *version), Some(to));
    for (version, path) in files {
        let sql = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        sqlx::raw_sql(&sql)
            .execute(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("apply migration {version}: {error}"));
    }
}

fn migration_0042_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0042_virtual_key_ciphertext.sql"))
        .expect("read 0042")
}

async fn key_ciphertext_column(connection: &mut PgConnection) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT udt_name::text, is_nullable::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'virtual_keys' \
           AND column_name = 'key_ciphertext'",
    )
    .fetch_optional(&mut *connection)
    .await
    .expect("key_ciphertext column")
}

async fn key_ciphertext_comment(connection: &mut PgConnection) -> Option<String> {
    sqlx::query_scalar(
        "SELECT col_description(c.oid, a.attnum) \
         FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid \
         WHERE c.oid = 'public.virtual_keys'::regclass AND a.attname = 'key_ciphertext'",
    )
    .fetch_one(&mut *connection)
    .await
    .expect("key_ciphertext comment")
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
    let (pool, db_name) = create_isolated_pool(&maintenance, "api").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    (pool, app, maintenance, db_name)
}

async fn issue_portal_token_for_role(
    pool: &PgPool,
    tenant_id: Uuid,
    email: &str,
    role: &str,
) -> (String, Uuid) {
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
    (issued.token, user_id)
}

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let body = match body {
        Some(body) => {
            builder = builder.header("content-type", "application/json");
            Body::from(serde_json::to_vec(body).expect("serialize body"))
        }
        None => Body::empty(),
    };
    app.clone()
        .oneshot(builder.body(body).expect("build request"))
        .await
        .expect("request response")
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let response = send(app, method, uri, Some(token), body.as_ref()).await;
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

async fn body_json(response: Response) -> Value {
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

#[tokio::test]
async fn req057_migration_fresh_upgrade_and_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-057 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let sql_0042 = migration_0042_sql();

    // 迁移目录版本连续 1..42，0042 顺延且未改 0001~0041。
    let mut versions: Vec<u32> = std::fs::read_dir(migrations_dir())
        .expect("read migrations")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            name.ends_with(".sql")
                .then(|| name.get(..4)?.parse::<u32>().ok())
                .flatten()
        })
        .collect();
    versions.sort_unstable();
    assert_eq!(versions, (1..=49).collect::<Vec<u32>>());

    // ---------- 场景 A：upgrade 1..41 → 42，既有 Key 保持 NULL 不可恢复；0042 重跑×2 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 41).await;
        assert!(
            key_ciphertext_column(&mut connection).await.is_none(),
            "key_ciphertext should not exist before 0042"
        );
        let tenant_id: Uuid = sqlx::query_scalar(
            "INSERT INTO tenants (name, slug) VALUES ('Legacy 057', 'legacy-057') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy tenant");
        let user_id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, display_name, role) \
             VALUES ($1, 'legacy-057@example.local', 'Legacy User', 'owner') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(&mut *connection)
        .await
        .expect("legacy user");
        let key_id: Uuid = sqlx::query_scalar(
            "INSERT INTO virtual_keys (tenant_id, created_by, name, key_hash, key_prefix) \
             VALUES ($1, $2, 'legacy-key', $3, 'sk-mf-legac') RETURNING id",
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(vec![7u8; 32])
        .fetch_one(&mut *connection)
        .await
        .expect("legacy key");

        sqlx::raw_sql(&sql_0042)
            .execute(&mut *connection)
            .await
            .expect("apply 0042");
        sqlx::raw_sql(&sql_0042)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0042 is idempotent");

        assert_eq!(
            key_ciphertext_column(&mut connection).await,
            Some(("text".to_owned(), "YES".to_owned()))
        );
        let comment = key_ciphertext_comment(&mut connection)
            .await
            .expect("key_ciphertext comment");
        assert!(comment.contains("AES-256-GCM"), "{comment}");
        assert!(comment.contains("不可恢复"), "{comment}");

        let legacy_ciphertext: Option<String> =
            sqlx::query_scalar("SELECT key_ciphertext FROM virtual_keys WHERE id = $1")
                .bind(key_id)
                .fetch_one(&mut *connection)
                .await
                .expect("legacy key ciphertext");
        assert!(legacy_ciphertext.is_none());
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：全新库 1..42 两次幂等，新 Key 可写入密文 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("apply embedded migrations");
    mf_store::run_migrations(&pool)
        .await
        .expect("re-run embedded migrations");
    let latest_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("latest version");
    assert_eq!(latest_version, 49);
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        assert_eq!(
            key_ciphertext_column(&mut connection).await,
            Some(("text".to_owned(), "YES".to_owned()))
        );
        let comment = key_ciphertext_comment(&mut connection)
            .await
            .expect("key_ciphertext comment");
        assert!(!comment.trim().is_empty());
    }
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('Fresh 057', 'fresh-057') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh tenant");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, 'fresh-057@example.local', 'Fresh User', 'owner') RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(&pool)
    .await
    .expect("fresh user");
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO virtual_keys (tenant_id, created_by, name, key_hash, key_prefix, key_ciphertext) \
         VALUES ($1, $2, 'fresh-key', $3, 'sk-mf-fresh', 'v1:ciphertext') RETURNING key_ciphertext",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(vec![8u8; 32])
    .fetch_one(&pool)
    .await
    .expect("fresh key");
    assert_eq!(inserted.as_deref(), Some("v1:ciphertext"));
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req057_virtual_key_secret_reveal_visibility_and_no_leak() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-057 secret API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;

    let tenant_a: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ057 A', 'req057-a') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant a");
    let tenant_b: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ057 B', 'req057-b') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant b");
    let (owner_a_token, _) =
        issue_portal_token_for_role(&pool, tenant_a, "owner-a-057@example.local", "owner").await;
    let (member1_token, member1_id) =
        issue_portal_token_for_role(&pool, tenant_a, "member1-057@example.local", "member").await;
    let (member2_token, _) =
        issue_portal_token_for_role(&pool, tenant_a, "member2-057@example.local", "member").await;
    let (owner_b_token, _) =
        issue_portal_token_for_role(&pool, tenant_b, "owner-b-057@example.local", "owner").await;

    // owner 创建 Key 并分配给 member1。
    let (status, owner_key) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/keys",
        &owner_a_token,
        Some(json!({"name": "owner-key", "assigned_user_id": member1_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{owner_key}");
    let owner_key_id = owner_key["id"].as_str().expect("owner key id").to_owned();
    let owner_secret = owner_key["key"].as_str().expect("owner secret").to_owned();
    let owner_prefix = owner_key["key_prefix"].as_str().expect("owner prefix");
    assert!(owner_secret.starts_with("sk-mf-"));

    // member1 创建自己的 Key。
    let (status, member_key) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/keys",
        &member1_token,
        Some(json!({"name": "member-key"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{member_key}");
    let member_key_id = member_key["id"].as_str().expect("member key id").to_owned();
    let member_secret = member_key["key"]
        .as_str()
        .expect("member secret")
        .to_owned();

    let owner_uuid = Uuid::parse_str(&owner_key_id).expect("owner uuid");
    let owner_ciphertext: Option<String> =
        sqlx::query_scalar("SELECT key_ciphertext FROM virtual_keys WHERE id = $1")
            .bind(owner_uuid)
            .fetch_one(&pool)
            .await
            .expect("owner ciphertext");
    let owner_ciphertext = owner_ciphertext.expect("ciphertext stored");
    assert!(owner_ciphertext.starts_with("v1:"));
    assert_ne!(owner_ciphertext, owner_secret);

    // owner 查看成功：返回 { id, key } 且带 Cache-Control: no-store。
    let secret_uri = format!("/api/portal/v1/keys/{owner_key_id}/secret");
    let response = send(&app, Method::GET, &secret_uri, Some(&owner_a_token), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
    let revealed = body_json(response).await;
    assert_eq!(revealed, json!({"id": owner_key_id, "key": owner_secret}));

    // 被分配者 member1 可查看 owner-key；创建者 member1 可查看自己的 Key。
    let (status, revealed) = send_json(&app, Method::GET, &secret_uri, &member1_token, None).await;
    assert_eq!(status, StatusCode::OK, "{revealed}");
    assert_eq!(revealed["id"], owner_key_id);
    assert_eq!(revealed["key"], owner_secret);
    let (status, revealed) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{member_key_id}/secret"),
        &member1_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{revealed}");
    assert_eq!(revealed["key"], member_secret);

    // 未分配 member2 / 其他租户 owner / 不存在 Key 均 404。
    let (status, body) = send_json(&app, Method::GET, &secret_uri, &member2_token, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, body) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{member_key_id}/secret"),
        &member2_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, body) = send_json(&app, Method::GET, &secret_uri, &owner_b_token, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, body) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{}/secret", Uuid::new_v4()),
        &owner_a_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    // 列表/详情：secret_available 正确，不返回明文/密文，无 key_ciphertext 字段。
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/keys",
        Some(&owner_a_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let list_bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("list body");
    let list_text = String::from_utf8(list_bytes.to_vec()).expect("list utf8");
    for secret_material in [&owner_secret, &member_secret, &owner_ciphertext] {
        assert!(
            !list_text.contains(secret_material.as_str()),
            "list leaked secret material"
        );
    }
    assert!(!list_text.contains("key_ciphertext"));
    let listed: Value = serde_json::from_str(&list_text).expect("list json");
    let items = listed["items"].as_array().expect("list items");
    let owner_row = items
        .iter()
        .find(|item| item["id"] == owner_key_id.as_str())
        .expect("owner row");
    assert_eq!(owner_row["secret_available"], true);
    assert!(owner_row.get("key_ciphertext").is_none());
    assert!(owner_row.get("key").is_none());
    let member_row = items
        .iter()
        .find(|item| item["id"] == member_key_id.as_str())
        .expect("member row");
    assert_eq!(member_row["secret_available"], true);
    assert!(member_row.get("key_ciphertext").is_none());
    assert!(member_row.get("key").is_none());

    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{owner_key_id}"),
        &owner_a_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["key"]["secret_available"], true);
    assert!(detail["key"].get("key_ciphertext").is_none());
    assert!(detail["key"].get("key").is_none());

    // 审计：virtual_key_secret_revealed 仅记录 tenant_id/key_id/name/key_prefix，无明文/密文。
    let audit_details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs \
         WHERE action = 'virtual_key_secret_revealed' AND target_id = $1 \
         ORDER BY created_at ASC",
    )
    .bind(owner_key_id.clone())
    .fetch_all(&pool)
    .await
    .expect("audit details");
    assert_eq!(audit_details.len(), 2);
    for detail in &audit_details {
        assert_eq!(detail["tenant_id"], json!(tenant_a));
        assert_eq!(detail["key_id"], json!(owner_key_id));
        assert_eq!(detail["name"], "owner-key");
        assert_eq!(detail["key_prefix"], json!(owner_prefix));
        assert_eq!(
            detail.as_object().expect("audit object").len(),
            4,
            "{detail}"
        );
        let text = detail.to_string();
        assert!(!text.contains(&owner_secret));
        assert!(!text.contains(&owner_ciphertext));
    }
    let leaked_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE position($1 in detail::text) > 0 \
            OR position($2 in detail::text) > 0 \
            OR position($3 in detail::text) > 0",
    )
    .bind(&owner_secret)
    .bind(&member_secret)
    .bind(&owner_ciphertext)
    .fetch_one(&pool)
    .await
    .expect("leaked audit count");
    assert_eq!(leaked_audit, 0);

    // 旧 Key（key_ciphertext 置空）：可见用户 409 key_secret_unavailable，审计不新增。
    sqlx::query("UPDATE virtual_keys SET key_ciphertext = NULL WHERE id = $1")
        .bind(owner_uuid)
        .execute(&pool)
        .await
        .expect("clear ciphertext");
    let (status, body) = send_json(&app, Method::GET, &secret_uri, &owner_a_token, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "key_secret_unavailable");
    let (status, body) = send_json(&app, Method::GET, &secret_uri, &member1_token, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "key_secret_unavailable");
    // 跨租户仍优先 404，不暴露旧 Key 状态。
    let (status, body) = send_json(&app, Method::GET, &secret_uri, &owner_b_token, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let audit_after_old: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'virtual_key_secret_revealed'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit count after old key");
    assert_eq!(audit_after_old, 3);

    // 列表/详情旧 Key secret_available=false。
    let (status, listed) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/keys",
        &owner_a_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let owner_row = listed["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == owner_key_id.as_str())
        .expect("owner row");
    assert_eq!(owner_row["secret_available"], false);
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{owner_key_id}"),
        &owner_a_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["key"]["secret_available"], false);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
