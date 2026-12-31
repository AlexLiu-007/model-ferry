//! REQ-059 后端集成测试：迁移 0044（route_targets.normalize_targets jsonb 默认 `{}`、object CHECK、
//! 中文 COMMENT、fresh 1..44 / upgrade 1..43→44 / 0044 原文重跑×2 幂等）、路由目标 API
//! create/update/list/global 与快照返回 `normalize_targets`（省略默认 `{}`、PATCH 省略保留原值、
//! 非法 key/value/重复 key/非字符串 400、审计 detail 与 changed_fields）。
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
const GATEWAY_TOKEN: &str = "test-gateway-internal-token-0123456789";
const SNAPSHOT_URI: &str = "/internal/gateway/v1/snapshot";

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
    let db_name = format!("mf_req059_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0044_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0044_route_target_normalize_targets.sql"))
        .expect("read 0044")
}

async fn column_meta(connection: &mut PgConnection) -> (String, String, Option<String>) {
    sqlx::query_as(
        "SELECT data_type::text, is_nullable::text, column_default \
         FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'route_targets' \
           AND column_name = 'normalize_targets'",
    )
    .fetch_one(&mut *connection)
    .await
    .expect("normalize_targets column meta")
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
    AppState::new(pools, config)
        .expect("state")
        .with_gateway_internal_token(Some(GATEWAY_TOKEN.to_owned()))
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

async fn send_raw(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let body = match body {
        Some(body) => {
            builder = builder.header("content-type", "application/json");
            Body::from(body.to_owned())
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

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let serialized = body.map(|value| serde_json::to_string(&value).expect("serialize body"));
    send_raw(app, method, uri, token, serialized.as_deref()).await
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
async fn req059_migration_0044_fresh_upgrade_rerun_idempotent() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-059 migration test: MF_TEST_DATABASE_URL not set");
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
    assert_eq!(versions, (1..=56).collect::<Vec<u32>>());

    // ---------- fresh：内嵌迁移 1..44 ×2 幂等 + 列元数据/CHECK/中文 COMMENT ----------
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
    assert_eq!(latest_version, 56);
    {
        let mut connection = pool.acquire().await.expect("acquire");
        let (data_type, is_nullable, column_default) = column_meta(&mut connection).await;
        assert_eq!(data_type, "jsonb");
        assert_eq!(is_nullable, "NO");
        assert_eq!(column_default.as_deref(), Some("'{}'::jsonb"));

        let comment: Option<String> = sqlx::query_scalar(
            "SELECT col_description('public.route_targets'::regclass, a.attnum) \
             FROM pg_attribute a \
             WHERE a.attrelid = 'public.route_targets'::regclass \
               AND a.attname = 'normalize_targets'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column comment");
        let comment = comment.expect("normalize_targets comment");
        assert!(comment.contains("入口协议"), "{comment}");
        assert!(comment.contains("目标上游协议"), "{comment}");

        // 既有/新行默认空对象；非 object 被 CHECK 拒绝。
        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req059-fresh') RETURNING id",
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
            "INSERT INTO channels (name, base_url) \
             VALUES ('req059-fresh', 'https://fresh.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel");
        let route_id: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets \
             (alias_id, version_id, channel_id, upstream_model, priority, weight, protocols) \
             VALUES ($1, $2, $3, 'up', 10, 1, ARRAY['openai_chat']) RETURNING id",
        )
        .bind(alias_id)
        .bind(version_id)
        .bind(channel_id)
        .fetch_one(&mut *connection)
        .await
        .expect("route");
        let stored: Value =
            sqlx::query_scalar("SELECT normalize_targets FROM route_targets WHERE id = $1")
                .bind(route_id)
                .fetch_one(&mut *connection)
                .await
                .expect("stored normalize_targets");
        assert_eq!(stored, json!({}));

        let rejected =
            sqlx::query("UPDATE route_targets SET normalize_targets = '[]'::jsonb WHERE id = $1")
                .bind(route_id)
                .execute(&mut *connection)
                .await;
        assert!(
            rejected.is_err(),
            "non-object normalize_targets must fail CHECK"
        );
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- upgrade：0001..0043 既有库 → 0044（原文重跑×2 幂等，既有行默认 {}） ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire");
        apply_migration_files(&mut connection, 1, 43).await;
        let column_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'route_targets' \
               AND column_name = 'normalize_targets')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column exists");
        assert!(!column_exists);

        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req059-upgrade') RETURNING id",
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
            "INSERT INTO channels (name, base_url) \
             VALUES ('req059-upgrade', 'https://upgrade.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel");
        let route_id: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets \
             (alias_id, version_id, channel_id, upstream_model, priority, weight, protocols) \
             VALUES ($1, $2, $3, 'legacy-upstream', 10, 2, \
                     ARRAY['openai_chat', 'openai_responses']) RETURNING id",
        )
        .bind(alias_id)
        .bind(version_id)
        .bind(channel_id)
        .fetch_one(&mut *connection)
        .await
        .expect("legacy route");

        let sql_0044 = migration_0044_sql();
        for _ in 0..2 {
            sqlx::raw_sql(&sql_0044)
                .execute(&mut *connection)
                .await
                .expect("apply 0044 idempotent");
        }

        let (stored_key, stored_normalize): (String, Value) = sqlx::query_as(
            "SELECT upstream_model, normalize_targets FROM route_targets WHERE id = $1",
        )
        .bind(route_id)
        .fetch_one(&mut *connection)
        .await
        .expect("preserved route");
        assert_eq!(stored_key, "legacy-upstream");
        assert_eq!(stored_normalize, json!({}));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req059_route_targets_api_and_snapshot_include_normalize_targets() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-059 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "api").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    let token = issue_admin_token(&pool, "admin059").await;

    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_a = create_channel(&app, &token, "Channel A", "https://a.example.test").await;
    let channel_b = create_channel(&app, &token, "Channel B", "https://b.example.test").await;
    let alias_id = create_model(&app, &token, &provider_id, "req059-model").await;
    let targets_uri = format!("/api/admin/v1/models/{alias_id}/targets");

    // create 携带 normalize_targets → 201 响应/审计包含。
    let (status, target_a) = send_json(
        &app,
        Method::POST,
        &targets_uri,
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "up-a",
            "priority": 10,
            "weight": 1,
            "protocols": ["openai_chat", "openai_responses"],
            "normalize_targets": {"anthropic_messages": "openai_responses"}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_a}");
    assert_eq!(
        target_a["normalize_targets"],
        json!({"anthropic_messages": "openai_responses"})
    );
    let target_a_id = target_a["id"].as_str().expect("target a id").to_owned();

    let created_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_created' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&target_a_id)
    .fetch_one(&pool)
    .await
    .expect("created audit");
    assert_eq!(
        created_detail["normalize_targets"],
        json!({"anthropic_messages": "openai_responses"})
    );

    // create 省略 / 显式 null → 默认 {}。
    let (status, target_b) = send_json(
        &app,
        Method::POST,
        &targets_uri,
        &token,
        Some(json!({
            "channel_id": channel_b,
            "upstream_model": "up-b",
            "protocols": ["openai_chat", "openai_responses"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_b}");
    assert_eq!(target_b["normalize_targets"], json!({}));
    let target_b_id = target_b["id"].as_str().expect("target b id").to_owned();

    let (status, target_c) = send_json(
        &app,
        Method::POST,
        &targets_uri,
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "up-c",
            "protocols": ["openai_chat"],
            "normalize_targets": null
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target_c}");
    assert_eq!(target_c["normalize_targets"], json!({}));
    let target_c_id = target_c["id"].as_str().expect("target c id").to_owned();

    // 非法 create：非法 key / value 不在 protocols / 空 value / 非字符串 / 非对象 / 重复 key → 400。
    for payload in [
        json!({"channel_id": channel_a, "upstream_model": "bad-1",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": {"gemini_generate_content": "openai_chat"}}),
        json!({"channel_id": channel_a, "upstream_model": "bad-2",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": {"anthropic_messages": "anthropic_messages"}}),
        json!({"channel_id": channel_a, "upstream_model": "bad-3",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": {"anthropic_messages": ""}}),
        json!({"channel_id": channel_a, "upstream_model": "bad-4",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": {"anthropic_messages": 123}}),
        json!({"channel_id": channel_a, "upstream_model": "bad-5",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": ["openai_chat"]}),
        json!({"channel_id": channel_a, "upstream_model": "bad-6",
               "protocols": ["openai_chat", "openai_responses"],
               "normalize_targets": "openai_chat"}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            &targets_uri,
            &token,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload} -> {body}");
        assert_eq!(body["error"]["code"], "invalid_request", "{payload}");
    }
    let duplicate_body = format!(
        r#"{{"channel_id":"{channel_a}","upstream_model":"bad-dup","protocols":["openai_chat","openai_responses"],"normalize_targets":{{"anthropic_messages":"openai_chat","anthropic_messages":"openai_responses"}}}}"#
    );
    let (status, body) = send_raw(
        &app,
        Method::POST,
        &targets_uri,
        &token,
        Some(&duplicate_body),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "invalid_request");

    // 列表 & 全局列表返回 normalize_targets。
    let (status, listed) = send_json(&app, Method::GET, &targets_uri, &token, None).await;
    assert_eq!(status, StatusCode::OK);
    let items = listed["items"].as_array().expect("items");
    assert_eq!(items.len(), 3);
    let listed_a = items
        .iter()
        .find(|item| item["id"] == target_a_id.as_str())
        .expect("listed a");
    assert_eq!(
        listed_a["normalize_targets"],
        json!({"anthropic_messages": "openai_responses"})
    );
    let listed_b = items
        .iter()
        .find(|item| item["id"] == target_b_id.as_str())
        .expect("listed b");
    assert_eq!(listed_b["normalize_targets"], json!({}));

    let (status, global) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(global["total"], 3);
    for item in global["items"].as_array().expect("global items") {
        assert!(item.get("normalize_targets").is_some(), "{item}");
    }

    // PATCH 省略 normalize_targets（仅改 priority）→ 保留原值，changed_fields 不含。
    let target_a_uri = format!("{targets_uri}/{target_a_id}");
    let (status, patched_priority) = send_json(
        &app,
        Method::PATCH,
        &target_a_uri,
        &token,
        Some(json!({"priority": 5})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched_priority}");
    assert_eq!(patched_priority["priority"], 5);
    assert_eq!(
        patched_priority["normalize_targets"],
        json!({"anthropic_messages": "openai_responses"})
    );
    let updated_audits: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_updated' \
         AND target_id = $1",
    )
    .bind(&target_a_id)
    .fetch_all(&pool)
    .await
    .expect("updated audits");
    let priority_audit = updated_audits
        .iter()
        .find(|detail| detail["changed_fields"] == json!(["priority"]))
        .expect("priority audit");
    assert_eq!(priority_audit["changed_fields"], json!(["priority"]));
    assert_eq!(
        priority_audit["normalize_targets"],
        json!({"anthropic_messages": "openai_responses"})
    );

    // PATCH 非法 normalize_targets → 400 且不更新。
    for payload in [
        json!({"normalize_targets": {"unknown_protocol": "openai_chat"}}),
        json!({"normalize_targets": {"anthropic_messages": "anthropic_messages"}}),
        json!({"normalize_targets": {"anthropic_messages": ""}}),
        json!({"normalize_targets": {"anthropic_messages": 1}}),
        json!({"priority": 7, "normalize_targets": {"anthropic_messages": "not_declared"}}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::PATCH,
            &target_a_uri,
            &token,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload} -> {body}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let duplicate_patch = r#"{"normalize_targets":{"anthropic_messages":"openai_chat","anthropic_messages":"openai_responses"}}"#;
    let (status, body) = send_raw(
        &app,
        Method::PATCH,
        &target_a_uri,
        &token,
        Some(duplicate_patch),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // PATCH 收窄 protocols 导致既有 normalize_targets 失效 → 400；同时传合法 normalize_targets → 200。
    let (status, body) = send_json(
        &app,
        Method::PATCH,
        &target_a_uri,
        &token,
        Some(json!({"protocols": ["openai_chat"]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, patched_normalize) = send_json(
        &app,
        Method::PATCH,
        &target_a_uri,
        &token,
        Some(json!({
            "protocols": ["openai_chat", "openai_responses"],
            "normalize_targets": {"anthropic_messages": "openai_chat"}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched_normalize}");
    assert_eq!(
        patched_normalize["normalize_targets"],
        json!({"anthropic_messages": "openai_chat"})
    );
    let updated_audits: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_updated' \
         AND target_id = $1",
    )
    .bind(&target_a_id)
    .fetch_all(&pool)
    .await
    .expect("updated audits after normalize");
    let normalize_audit = updated_audits
        .iter()
        .find(|detail| {
            detail["changed_fields"]
                .as_array()
                .is_some_and(|fields| fields.iter().any(|field| field == "normalize_targets"))
        })
        .expect("normalize audit");
    assert_eq!(
        normalize_audit["changed_fields"],
        json!(["protocols", "normalize_targets"])
    );
    assert_eq!(
        normalize_audit["normalize_targets"],
        json!({"anthropic_messages": "openai_chat"})
    );

    // 快照 aliases[].routes[] 包含 normalize_targets（默认 {}）。
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(SNAPSHOT_URI)
                .header("x-gateway-token", GATEWAY_TOKEN)
                .body(Body::empty())
                .expect("build snapshot request"),
        )
        .await
        .expect("snapshot response");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read snapshot body");
    let snapshot: Value = serde_json::from_slice(&bytes).expect("parse snapshot");
    let alias = snapshot["aliases"]
        .as_array()
        .expect("aliases")
        .iter()
        .find(|item| item["alias_id"] == alias_id.as_str())
        .expect("snapshot alias");
    let routes = alias["routes"].as_array().expect("snapshot routes");
    assert_eq!(routes.len(), 3);
    let route_a = routes
        .iter()
        .find(|route| route["route_target_id"] == target_a_id.as_str())
        .expect("snapshot route a");
    assert_eq!(
        route_a["normalize_targets"],
        json!({"anthropic_messages": "openai_chat"})
    );
    let route_b = routes
        .iter()
        .find(|route| route["route_target_id"] == target_b_id.as_str())
        .expect("snapshot route b");
    assert_eq!(route_b["normalize_targets"], json!({}));
    let route_c = routes
        .iter()
        .find(|route| route["route_target_id"] == target_c_id.as_str())
        .expect("snapshot route c");
    assert_eq!(route_c["normalize_targets"], json!({}));

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
