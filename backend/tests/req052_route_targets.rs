//! REQ-052 后端集成测试：迁移 0039（route_targets 删除 transform/capabilities；
//! fresh 1..39、upgrade 1..38→39、0039 原文重跑×2 幂等、列已不存在、config_revisions 触发器仍正常）、
//! 同一模型版本多条路由目标（不同渠道/优先级）创建/列表/PATCH/DELETE、旧字段 400 且响应不再返回两字段。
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
    let db_name = format!("mf_req052_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0039_sql() -> String {
    std::fs::read_to_string(
        migrations_dir().join("0039_route_targets_drop_transform_capabilities.sql"),
    )
    .expect("read 0039")
}

async fn columns_exist(connection: &mut PgConnection) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'route_targets' \
           AND column_name IN ('transform', 'capabilities') ORDER BY column_name",
    )
    .fetch_all(&mut *connection)
    .await
    .expect("query route_targets columns")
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
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("build request"))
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

async fn create_model(app: &axum::Router, token: &str, provider_id: &str, name: &str) -> String {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/models",
        token,
        Some(json!({"name": name, "provider_id": provider_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body["id"].as_str().expect("alias id").to_owned()
}

#[tokio::test]
async fn req052_migration_0039_fresh_upgrade_rerun_idempotent() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-052 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };

    let mut versions: Vec<u32> = std::fs::read_dir(migrations_dir())
        .expect("read migrations dir")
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
    assert_eq!(versions, (1..=52).collect::<Vec<u32>>());

    // ---------- fresh：内嵌迁移 1..41 ×2 幂等，列已不存在，触发器仍按 id 写配置版本 ----------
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
    assert_eq!(latest_version, 52);
    {
        let mut connection = pool.acquire().await.expect("acquire");
        assert!(columns_exist(&mut connection).await.is_empty());
        let table_comment: Option<String> = sqlx::query_scalar(
            "SELECT obj_description('public.route_targets'::regclass, 'pg_class')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("table comment");
        let table_comment = table_comment.expect("route_targets comment");
        assert!(table_comment.contains("自动推导"));
        assert!(table_comment.contains("模型级能力字段"));

        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req052-fresh') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias");
        let version_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_versions (alias_id, version, status, activated_at) \
             VALUES ($1, 'v1', 'active', now()) RETURNING id",
        )
        .bind(alias_id)
        .fetch_one(&mut *connection)
        .await
        .expect("version");
        let channel_a: Uuid = sqlx::query_scalar(
            "INSERT INTO channels (name, base_url) VALUES ('req052-a', 'https://a.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel a");
        let channel_b: Uuid = sqlx::query_scalar(
            "INSERT INTO channels (name, base_url) VALUES ('req052-b', 'https://b.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel b");

        // 同一模型版本可插入多条不同渠道的路由目标（不同 priority）。
        let route_a: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets \
             (alias_id, version_id, channel_id, upstream_model, priority, weight, protocols) \
             VALUES ($1, $2, $3, 'shared-upstream', 10, 1, ARRAY['openai_chat']) RETURNING id",
        )
        .bind(alias_id)
        .bind(version_id)
        .bind(channel_a)
        .fetch_one(&mut *connection)
        .await
        .expect("route a");
        let route_b: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets \
             (alias_id, version_id, channel_id, upstream_model, priority, weight, protocols) \
             VALUES ($1, $2, $3, 'shared-upstream', 20, 1, ARRAY['openai_chat']) RETURNING id",
        )
        .bind(alias_id)
        .bind(version_id)
        .bind(channel_b)
        .fetch_one(&mut *connection)
        .await
        .expect("route b");
        assert_ne!(route_a, route_b);

        // config_revisions 触发器仍正常：to_jsonb 取 id，不受删列影响。
        let revisions: Vec<(String, String)> = sqlx::query_as(
            "SELECT op, row_id FROM config_revisions \
             WHERE table_name = 'route_targets' AND row_id = $1 ORDER BY id",
        )
        .bind(route_a.to_string())
        .fetch_all(&mut *connection)
        .await
        .expect("route revisions");
        assert_eq!(revisions, vec![("insert".to_owned(), route_a.to_string())]);

        sqlx::query("UPDATE route_targets SET priority = 15 WHERE id = $1")
            .bind(route_a)
            .execute(&mut *connection)
            .await
            .expect("update route");
        sqlx::query("DELETE FROM route_targets WHERE id = $1")
            .bind(route_b)
            .execute(&mut *connection)
            .await
            .expect("delete route");
        let ops: Vec<String> = sqlx::query_scalar(
            "SELECT op FROM config_revisions \
             WHERE table_name = 'route_targets' AND row_id IN ($1, $2) ORDER BY id",
        )
        .bind(route_a.to_string())
        .bind(route_b.to_string())
        .fetch_all(&mut *connection)
        .await
        .expect("route revision ops");
        assert_eq!(
            ops,
            vec![
                "insert".to_owned(),
                "insert".to_owned(),
                "update".to_owned(),
                "delete".to_owned()
            ]
        );
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- upgrade：0001..0038 既有库 → 0039（原文重跑×2 幂等） ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire");
        apply_migration_files(&mut connection, 1, 38).await;
        assert_eq!(
            columns_exist(&mut connection).await,
            vec!["capabilities".to_owned(), "transform".to_owned()]
        );

        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req052-upgrade') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias");
        let version_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_versions (alias_id, version, status, activated_at) \
             VALUES ($1, 'v1', 'active', now()) RETURNING id",
        )
        .bind(alias_id)
        .fetch_one(&mut *connection)
        .await
        .expect("version");
        let channel_id: Uuid = sqlx::query_scalar(
            "INSERT INTO channels (name, base_url) VALUES ('req052-upgrade', 'https://u.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel");
        let route_id: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets \
             (alias_id, version_id, channel_id, upstream_model, priority, weight, transform, capabilities, protocols) \
             VALUES ($1, $2, $3, 'legacy-upstream', 10, 2, 'canonical', ARRAY['vision'], ARRAY['openai_chat']) RETURNING id",
        )
        .bind(alias_id)
        .bind(version_id)
        .bind(channel_id)
        .fetch_one(&mut *connection)
        .await
        .expect("legacy route");

        let sql_0039 = migration_0039_sql();
        for _ in 0..2 {
            sqlx::raw_sql(&sql_0039)
                .execute(&mut *connection)
                .await
                .expect("apply 0039 idempotent");
        }
        assert!(columns_exist(&mut connection).await.is_empty());

        // 既有数据完整保留（被删列不再可读/存在）。
        let preserved: (Uuid, Uuid, String, i32, i32, Vec<String>) = sqlx::query_as(
            "SELECT alias_id, version_id, upstream_model, priority, weight, protocols \
             FROM route_targets WHERE id = $1",
        )
        .bind(route_id)
        .fetch_one(&mut *connection)
        .await
        .expect("preserved route");
        assert_eq!(preserved.0, alias_id);
        assert_eq!(preserved.1, version_id);
        assert_eq!(preserved.2, "legacy-upstream");
        assert_eq!(preserved.3, 10);
        assert_eq!(preserved.4, 2);
        assert_eq!(preserved.5, vec!["openai_chat".to_owned()]);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req052_multiple_route_targets_and_rejected_legacy_fields() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-052 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "api").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    let token = issue_admin_token(&pool, "admin052").await;

    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_a = create_channel(&app, &token, "Channel A", "https://a.example.test").await;
    let channel_b = create_channel(&app, &token, "Channel B", "https://b.example.test").await;
    let alias_id = create_model(&app, &token, &provider_id, "req052-model").await;

    // 旧字段 create 请求返回 400。
    for payload in [
        json!({
            "channel_id": channel_a,
            "upstream_model": "upstream-x",
            "transform": "passthrough"
        }),
        json!({
            "channel_id": channel_a,
            "upstream_model": "upstream-x",
            "capabilities": ["vision"]
        }),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            &format!("/api/admin/v1/models/{alias_id}/targets"),
            &token,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    // 同一模型版本创建两条不同渠道路由目标（不同 priority），响应不含旧字段。
    let (status, target_a) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "upstream-shared",
            "priority": 10,
            "weight": 2,
            "protocols": ["openai_chat", "openai_responses"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_a}");
    assert!(target_a.get("transform").is_none());
    assert!(target_a.get("capabilities").is_none());
    let target_a_id = target_a["id"].as_str().expect("target a id").to_owned();
    let version_id = target_a["version_id"]
        .as_str()
        .expect("version id")
        .to_owned();

    let (status, target_b) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_b,
            "upstream_model": "upstream-shared",
            "priority": 20,
            "weight": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_b}");
    assert_eq!(target_b["version_id"], version_id.as_str());
    assert!(target_b.get("transform").is_none());
    assert!(target_b.get("capabilities").is_none());
    let target_b_id = target_b["id"].as_str().expect("target b id").to_owned();

    // 嵌套列表：两条都在、按 priority 升序、响应不再含 transform/capabilities。
    let (status, listed) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = listed["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], target_a_id.as_str());
    assert_eq!(items[1]["id"], target_b_id.as_str());
    assert_eq!(items[0]["channel_id"], channel_a.as_str());
    assert_eq!(items[1]["channel_id"], channel_b.as_str());
    assert_eq!(items[0]["priority"], 10);
    assert_eq!(items[1]["priority"], 20);
    for item in items {
        assert!(item.get("transform").is_none());
        assert!(item.get("capabilities").is_none());
    }

    // 全局列表同样两条且无旧字段。
    let (status, global) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(global["total"], 2);
    for item in global["items"].as_array().expect("global items") {
        assert!(item.get("transform").is_none());
        assert!(item.get("capabilities").is_none());
    }

    // PATCH 旧字段返回 400；正常 PATCH 成功且响应无旧字段。
    for payload in [
        json!({"transform": "canonical"}),
        json!({"capabilities": ["tools"]}),
        json!({"priority": 5, "transform": "canonical"}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/admin/v1/models/{alias_id}/targets/{target_a_id}"),
            &token,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/targets/{target_a_id}"),
        &token,
        Some(json!({"priority": 5, "weight": 3, "protocols": ["openai_chat"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(patched["priority"], 5);
    assert_eq!(patched["weight"], 3);
    assert_eq!(patched["protocols"], json!(["openai_chat"]));
    assert!(patched.get("transform").is_none());
    assert!(patched.get("capabilities").is_none());

    // 审计 detail 不含旧字段；updated.changed_fields 不含旧字段。
    let created_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_created' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&target_a_id)
    .fetch_one(&pool)
    .await
    .expect("created audit");
    assert!(created_detail.get("transform").is_none());
    assert!(created_detail.get("capabilities").is_none());
    assert_eq!(created_detail["priority"], 10);
    assert_eq!(created_detail["weight"], 2);
    let updated_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_updated' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&target_a_id)
    .fetch_one(&pool)
    .await
    .expect("updated audit");
    assert!(updated_detail.get("transform").is_none());
    assert!(updated_detail.get("capabilities").is_none());
    assert_eq!(
        updated_detail["changed_fields"],
        json!(["priority", "weight", "protocols"])
    );

    // 两条都可正常删除。
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/targets/{target_a_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, remaining) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(remaining["items"].as_array().expect("remaining").len(), 1);
    assert_eq!(remaining["items"][0]["id"], target_b_id.as_str());

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/targets/{target_b_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, empty) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(empty["items"].as_array().expect("empty items").is_empty());

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
