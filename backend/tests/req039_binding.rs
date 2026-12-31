//! REQ-039 后端集成测试：迁移 0030 回填与解耦、模型归属方绑定供应商、渠道默认认证、
//! 渠道同名、路由目标跨供应商同渠道多模型、供应商删除守卫与拒绝认证配置。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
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

async fn create_isolated_pool(maintenance: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req039_{label}_{}", Uuid::new_v4().simple());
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

async fn drop_isolated_database(maintenance: &str, pool: PgPool, db_name: &str) {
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

async fn apply_migration_0030(connection: &mut PgConnection) {
    let path = migrations_dir().join("0030_model_provider_binding.sql");
    let sql = std::fs::read_to_string(&path).expect("read 0030");
    sqlx::raw_sql(&sql)
        .execute(&mut *connection)
        .await
        .expect("apply 0030");
}

async fn setup_app(maintenance: &str, label: &str) -> (PgPool, AppState, String) {
    let (pool, db_name) = create_isolated_pool(maintenance, label).await;
    let isolated = with_database(maintenance, &db_name);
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
    (pool, state, db_name)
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
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&value).expect("serialize body"))
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("build request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

#[tokio::test]
async fn migration_0030_backfill_decoupling_and_schema() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-039 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "migration").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 29).await;
        sqlx::raw_sql(
            r#"
            INSERT INTO providers (code, name) VALUES
                ('acme', 'Alpha Name'),
                ('beta', 'ACME'),
                ('gamma', 'Gamma Display');
            INSERT INTO channels (provider_id, name, base_url, auth_type, auth_header_name, auth_value_prefix)
            SELECT id, 'shared', 'https://api.example.test', 'api_key_header', 'x-api-key', ''
            FROM providers WHERE code = 'acme';
            INSERT INTO channels (provider_id, name, base_url)
            SELECT id, 'shared', 'https://other.example.test' FROM providers WHERE code = 'beta';
            INSERT INTO model_aliases (name, owned_by) VALUES
                ('m-code', 'ACME'),
                ('m-name', 'Gamma Display'),
                ('m-unmatched', 'Nobody');
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed pre-0030 data");

        apply_migration_0030(&mut connection).await;

        let column: (String, String) = sqlx::query_as(
            "SELECT data_type::text, is_nullable::text FROM information_schema.columns \
             WHERE table_name = 'model_aliases' AND column_name = 'provider_id'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("provider_id column");
        assert_eq!(column, ("uuid".into(), "YES".into()));

        let fk_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint c \
             JOIN pg_class t ON t.oid = c.conrelid \
             WHERE t.relname = 'model_aliases' AND c.contype = 'f' \
               AND pg_get_constraintdef(c.oid) LIKE '%REFERENCES providers(id)%'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("fk count");
        assert_eq!(fk_count, 1);

        let reason_idx: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_indexes \
             WHERE tablename = 'model_aliases' AND indexname = 'model_aliases_provider_idx')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("provider index");
        assert!(reason_idx);

        let provider_comment: String = sqlx::query_scalar(
            "SELECT col_description('public.model_aliases'::regclass, \
             (SELECT attnum FROM pg_attribute WHERE attrelid = 'public.model_aliases'::regclass \
              AND attname = 'provider_id'))",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("provider comment");
        assert!(provider_comment.contains("归属方"));

        let provider_auth_columns: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_name = 'providers' \
               AND column_name IN ('auth_type','auth_header_name','auth_value_prefix','extra_headers')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("provider auth columns");
        assert_eq!(provider_auth_columns, 0);

        let channel_provider_column: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_name = 'channels' AND column_name = 'provider_id'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel provider column");
        assert_eq!(channel_provider_column, 0);

        let old_indexes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_indexes \
             WHERE tablename = 'channels' \
               AND indexname IN ('channels_provider_name_key','channels_provider_idx')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old channel indexes");
        assert_eq!(old_indexes, 0);

        let name_index_unique: Option<bool> = sqlx::query_scalar(
            "SELECT i.indisunique FROM pg_indexes x \
             JOIN pg_class c ON c.relname = x.indexname \
             JOIN pg_index i ON i.indexrelid = c.oid \
             WHERE x.tablename = 'channels' AND x.indexname = 'channels_name_lower_idx'",
        )
        .fetch_optional(&mut *connection)
        .await
        .expect("name index unique flag");
        assert_eq!(name_index_unique, Some(false));

        let acme: Uuid = sqlx::query_scalar("SELECT id FROM providers WHERE code = 'acme'")
            .fetch_one(&mut *connection)
            .await
            .expect("acme");
        let gamma: Uuid = sqlx::query_scalar("SELECT id FROM providers WHERE code = 'gamma'")
            .fetch_one(&mut *connection)
            .await
            .expect("gamma");
        let code_backfill: Option<Uuid> =
            sqlx::query_scalar("SELECT provider_id FROM model_aliases WHERE name = 'm-code'")
                .fetch_one(&mut *connection)
                .await
                .expect("m-code");
        assert_eq!(code_backfill, Some(acme));
        let name_backfill: Option<Uuid> =
            sqlx::query_scalar("SELECT provider_id FROM model_aliases WHERE name = 'm-name'")
                .fetch_one(&mut *connection)
                .await
                .expect("m-name");
        assert_eq!(name_backfill, Some(gamma));
        let unmatched: Option<Uuid> =
            sqlx::query_scalar("SELECT provider_id FROM model_aliases WHERE name = 'm-unmatched'")
                .fetch_one(&mut *connection)
                .await
                .expect("m-unmatched");
        assert_eq!(unmatched, None);

        let channels: (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER ( \
                 WHERE auth_type = 'api_key_header' AND auth_header_name = 'x-api-key' \
             ) FROM channels WHERE name = 'shared'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channels preserved");
        assert_eq!(channels, (2, 1));

        // 允许同名渠道，且 0030 可重复执行（幂等）。
        sqlx::query(
            "INSERT INTO channels (name, base_url) VALUES ('shared', 'https://third.example.test')",
        )
        .execute(&mut *connection)
        .await
        .expect("duplicate channel name allowed");
        apply_migration_0030(&mut connection).await;
        let channel_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM channels WHERE name = 'shared'")
                .fetch_one(&mut *connection)
                .await
                .expect("channel count");
        assert_eq!(channel_count, 3);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // 全新库用内嵌迁移器应用全部已嵌入迁移并重复执行验证幂等。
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
    assert_eq!(latest_version, 57);
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req039_provider_channel_model_route_target_flows() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-039 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, state, db_name) = setup_app(&maintenance, "api").await;
    let app = build_app(state);
    let token = issue_admin_token(&pool, "admin039").await;

    // 供应商拒绝 auth_config，响应不含 auth_config/channel_count。
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/providers",
        &token,
        Some(json!({
            "code": "openai",
            "name": "OpenAI",
            "auth_config": {"auth_type": "bearer"}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, openai) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/providers",
        &token,
        Some(json!({"code": "openai", "name": "OpenAI"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let openai_id = openai["id"].as_str().expect("openai id").to_owned();
    assert!(openai.get("auth_config").is_none());
    assert!(openai.get("channel_count").is_none());

    let (status, anthropic) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/providers",
        &token,
        Some(json!({"code": "anthropic", "name": "Anthropic"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let anthropic_id = anthropic["id"].as_str().expect("anthropic id").to_owned();

    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/providers/{openai_id}"),
        &token,
        Some(json!({"auth_config": {"auth_type": "none"}})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, providers) =
        send_json(&app, Method::GET, "/api/admin/v1/providers", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    for item in providers["items"].as_array().expect("provider items") {
        assert!(item.get("auth_config").is_none());
        assert!(item.get("channel_count").is_none());
    }

    // 渠道拒绝 provider_id；省略 auth_config 时默认 bearer/Authorization/Bearer。
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({
            "provider_id": openai_id,
            "name": "main",
            "base_url": "https://api.example.test"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, channel) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({"name": "shared", "base_url": "https://api.example.test"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let channel_id = channel["id"].as_str().expect("channel id").to_owned();
    assert!(channel.get("provider_id").is_none());
    assert!(channel.get("provider_code").is_none());
    assert!(channel.get("provider_name").is_none());
    assert_eq!(
        channel["auth_config"],
        json!({
            "auth_type": "bearer",
            "auth_header_name": "Authorization",
            "auth_value_prefix": "Bearer ",
            "extra_headers": []
        })
    );

    // 允许同名渠道。
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({"name": "shared", "base_url": "https://second.example.test"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // 显式传入渠道认证配置。
    let (status, custom_channel) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({
            "name": "custom-auth",
            "base_url": "https://custom.example.test",
            "auth_config": {
                "auth_type": "api_key_header",
                "auth_header_name": "x-api-key",
                "extra_headers": [{"name": "anthropic-version", "value": "2023-06-01"}]
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(custom_channel["auth_config"]["auth_type"], "api_key_header");
    assert_eq!(
        custom_channel["auth_config"]["auth_header_name"],
        "x-api-key"
    );

    let (status, service_account_channel) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({
            "name": "vertex-sa",
            "base_url": "https://us-central1-aiplatform.googleapis.com/v1/projects/demo/locations/us-central1",
            "auth_config": {
                "auth_type": "service_account",
                "service_account_email": "bot@example.iam.gserviceaccount.com",
                "service_account_token_uri": "https://oauth2.googleapis.com/token",
                "service_account_scope": "https://www.googleapis.com/auth/cloud-platform"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        service_account_channel["auth_config"],
        json!({
            "auth_type": "service_account",
            "auth_header_name": "Authorization",
            "auth_value_prefix": "Bearer ",
            "extra_headers": [],
            "service_account_email": "bot@example.iam.gserviceaccount.com",
            "service_account_token_uri": "https://oauth2.googleapis.com/token",
            "service_account_scope": "https://www.googleapis.com/auth/cloud-platform"
        })
    );
    let service_account_channel_id = service_account_channel["id"]
        .as_str()
        .expect("service account channel id")
        .to_owned();
    let (status, updated_service_account) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{service_account_channel_id}"),
        &token,
        Some(json!({
            "auth_config": {
                "auth_type": "service_account",
                "service_account_email": "next@example.iam.gserviceaccount.com"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        updated_service_account["auth_config"]["service_account_email"],
        "next@example.iam.gserviceaccount.com"
    );
    assert!(updated_service_account["auth_config"]
        .get("service_account_token_uri")
        .is_none());

    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &token,
        Some(json!({"provider_id": openai_id})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, updated_channel) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &token,
        Some(json!({"auth_config": {"auth_type": "none"}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_channel["auth_config"]["auth_type"], "none");

    let (status, channels) =
        send_json(&app, Method::GET, "/api/admin/v1/channels", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(channels["total"], 4);
    for item in channels["items"].as_array().expect("channel items") {
        assert!(item.get("provider_id").is_none());
        assert!(item.get("provider_code").is_none());
        assert!(item.get("provider_name").is_none());
    }

    // 模型归属方：必填 provider_id，拒绝 owned_by，存在性 400 provider_not_found。
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models",
        &token,
        Some(json!({"name": "gpt-4o"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models",
        &token,
        Some(json!({"name": "gpt-4o", "provider_id": openai_id, "owned_by": "OpenAI"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models",
        &token,
        Some(json!({"name": "gpt-4o", "provider_id": Uuid::new_v4()})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "provider_not_found");

    let (status, gpt) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models",
        &token,
        Some(json!({"name": "gpt-4o", "provider_id": openai_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let gpt_id = gpt["id"].as_str().expect("gpt id").to_owned();
    assert_eq!(gpt["provider_id"], openai_id);
    assert_eq!(gpt["provider_name"], "OpenAI");
    assert_eq!(gpt["owned_by"], "OpenAI");

    let (status, claude) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models",
        &token,
        Some(json!({"name": "claude-3", "provider_id": anthropic_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let claude_id = claude["id"].as_str().expect("claude id").to_owned();

    // PATCH provider_id 同步 owned_by/provider_name。
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{gpt_id}"),
        &token,
        Some(json!({"provider_id": anthropic_id})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["provider_id"], anthropic_id);
    assert_eq!(patched["provider_name"], "Anthropic");
    assert_eq!(patched["owned_by"], "Anthropic");

    let (status, models) = send_json(&app, Method::GET, "/api/admin/v1/models", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(models["total"], 2);
    for item in models["items"].as_array().expect("model items") {
        assert!(item.get("provider_id").is_some());
        assert!(item.get("provider_name").is_some());
    }

    // 供应商改名同步 model_aliases.owned_by，关键字过滤与门户查询返回新名。
    let (status, renamed) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/providers/{anthropic_id}"),
        &token,
        Some(json!({"name": "Anthropic Renamed"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Anthropic Renamed");

    let (status, claude_after_rename) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{claude_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(claude_after_rename["provider_name"], "Anthropic Renamed");
    assert_eq!(claude_after_rename["owned_by"], "Anthropic Renamed");

    let (status, filtered) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=Anthropic%20Renamed",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(filtered["total"].as_i64().expect("filtered total") >= 2);
    for item in filtered["items"].as_array().expect("filtered items") {
        assert_eq!(item["provider_name"], "Anthropic Renamed");
        assert_eq!(item["owned_by"], "Anthropic Renamed");
    }

    // 路由目标不限供应商：模型（anthropic）指向任意渠道，同渠道多模型、多上游模型。
    let (status, target) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{gpt_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "claude-3-5"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(target["provider_code"], "anthropic");

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{claude_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "claude-3-opus"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // 门户可见性：存在路由目标后可见，归属方取供应商最新名称（REQ-039 COALESCE）。
    let mut connection = pool.acquire().await.expect("portal connection");
    let portal_models =
        mf_admin::modules::models::repository::list_active_portal_models(&mut connection, None)
            .await
            .expect("portal models");
    let claude_portal = portal_models
        .iter()
        .find(|item| item.name == "claude-3")
        .expect("claude portal model");
    assert_eq!(claude_portal.owned_by, "Anthropic Renamed");

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{gpt_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "gpt-4o-2026"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // 历史未绑定供应商的模型也可作为路由目标，provider_code 为空串。
    let legacy_alias: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('legacy') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("legacy alias");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(legacy_alias)
    .execute(&pool)
    .await
    .expect("legacy alias v1");
    let (status, legacy_target) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{legacy_alias}/targets"),
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "legacy-model"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(legacy_target["provider_code"], "");

    // 供应商删除守卫：被模型别名引用 → 409；未被引用可删除（即使存在渠道）。
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/providers/{anthropic_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, temp_provider) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/providers",
        &token,
        Some(json!({"code": "temp", "name": "Temp"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let temp_id = temp_provider["id"].as_str().expect("temp id");
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/providers/{temp_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/providers/{openai_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
