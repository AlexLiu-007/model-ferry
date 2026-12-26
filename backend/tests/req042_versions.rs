//! REQ-042 后端集成测试：迁移 0034（model_versions 表/单活部分唯一/回填/唯一索引切换/usage 版本列/
//! config_revisions 触发器/幂等）、模型别名小写规范化与不可修改、版本列表/创建复制/激活单活/编辑/审计、
//! 路由目标与价格按版本隔离、试算按版本、门户 active 版本可见性。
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
    let db_name = format!("mf_req042_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0034_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0034_model_versions.sql")).expect("read 0034")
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

async fn issue_admin_token(pool: &PgPool, username: &str, role: &str) -> String {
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

async fn issue_portal_token(pool: &PgPool, email: &str) -> String {
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ042', 'req042') RETURNING id",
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

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .expect("count")
}

async fn assert_column_comment(connection: &mut PgConnection, table: &str, column: &str) {
    let comment: Option<String> = sqlx::query_scalar(
        "SELECT col_description(c.oid, a.attnum) \
         FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid \
         WHERE c.oid = $1::regclass AND a.attname = $2",
    )
    .bind(format!("public.{table}"))
    .bind(column)
    .fetch_one(&mut *connection)
    .await
    .expect("column comment query");
    assert!(
        comment.as_deref().is_some_and(|value| !value.is_empty()),
        "missing comment on {table}.{column}"
    );
}

async fn assert_table_comment(connection: &mut PgConnection, table: &str) {
    let comment: Option<String> =
        sqlx::query_scalar("SELECT obj_description($1::regclass, 'pg_class')")
            .bind(format!("public.{table}"))
            .fetch_one(&mut *connection)
            .await
            .expect("table comment query");
    assert!(
        comment.as_deref().is_some_and(|value| !value.is_empty()),
        "missing comment on table {table}"
    );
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

async fn create_model(
    app: &axum::Router,
    token: &str,
    provider_id: &str,
    payload: Value,
) -> (StatusCode, Value) {
    let mut payload = payload;
    payload["provider_id"] = json!(provider_id);
    send_json(
        app,
        Method::POST,
        "/api/admin/v1/models",
        token,
        Some(payload),
    )
    .await
}

#[tokio::test]
async fn req042_migration_fresh_upgrade_backfill_indexes_and_constraints() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-042 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let sql_0034 = migration_0034_sql();

    // 迁移目录版本连续 1..35（0035 为 REQ-046 顺延，未改旧文件）。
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
    assert_eq!(versions, (1..=36).collect::<Vec<u32>>());

    // ---------- 场景 A：1..33 既有数据 → 0034 回填 + 约束 + 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 33).await;
        let alias_a: Uuid =
            sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('legacy-a') RETURNING id")
                .fetch_one(&mut *connection)
                .await
                .expect("alias a");
        let alias_b: Uuid =
            sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('legacy-b') RETURNING id")
                .fetch_one(&mut *connection)
                .await
                .expect("alias b");
        let channel: Uuid = sqlx::query_scalar(
            "INSERT INTO channels (name, base_url) VALUES ('legacy-channel', 'https://legacy.example.test') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("channel");
        let route_id: Uuid = sqlx::query_scalar(
            "INSERT INTO route_targets (alias_id, channel_id, upstream_model, priority, weight, transform, capabilities, protocols) \
             VALUES ($1, $2, 'legacy-upstream', 10, 3, 'canonical', ARRAY['vision']::text[], ARRAY['openai_chat','anthropic_messages']::text[]) RETURNING id",
        )
        .bind(alias_a)
        .bind(channel)
        .fetch_one(&mut *connection)
        .await
        .expect("route target");
        let price_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_prices (alias_id, currency) VALUES ($1, 'CNY') RETURNING id",
        )
        .bind(alias_a)
        .fetch_one(&mut *connection)
        .await
        .expect("price");
        sqlx::query(
            "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) \
             VALUES ($1, 'text_input', 1000000, '{\"default\":1000000}'::jsonb, '{\"default\":0}'::jsonb)",
        )
        .bind(price_id)
        .execute(&mut *connection)
        .await
        .expect("price item");
        let tenant_id: Uuid = sqlx::query_scalar(
            "INSERT INTO tenants (name, slug) VALUES ('Legacy', 'legacy') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("tenant");
        let request_id = "req042-legacy";
        sqlx::query(
            "INSERT INTO usage_requests (request_id, tenant_id, status) VALUES ($1, $2, 'success')",
        )
        .bind(request_id)
        .bind(tenant_id)
        .execute(&mut *connection)
        .await
        .expect("usage request");
        sqlx::query(
            "INSERT INTO usage_request_items \
             (request_id, tenant_id, item_code, unit, per_units, pricing_currency) \
             VALUES ($1, $2, 'text_input', 'token', 1000000, 'CNY')",
        )
        .bind(request_id)
        .bind(tenant_id)
        .execute(&mut *connection)
        .await
        .expect("usage item");

        sqlx::raw_sql(&sql_0034)
            .execute(&mut *connection)
            .await
            .expect("apply 0034 upgrade");

        // 每个既有别名都有且仅有一个 v1 active，activated_at 已写入；max tokens NULL 回填默认值。
        for (alias_id, name) in [(alias_a, "legacy-a"), (alias_b, "legacy-b")] {
            let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
                "SELECT version, status, activated_at::text FROM model_versions WHERE alias_id = $1",
            )
            .bind(alias_id)
            .fetch_all(&mut *connection)
            .await
            .expect("versions");
            assert_eq!(rows.len(), 1, "{name}");
            assert_eq!(rows[0].0, "v1");
            assert_eq!(rows[0].1, "active");
            assert!(rows[0].2.is_some());
            let bounds: (Option<i32>, Option<i32>) = sqlx::query_as(
                "SELECT max_context_tokens, max_output_tokens FROM model_aliases WHERE id = $1",
            )
            .bind(alias_id)
            .fetch_one(&mut *connection)
            .await
            .expect("max token bounds");
            assert_eq!(bounds, (Some(1_000_000), Some(128_000)), "{name}");
            let thinking: (bool, String) = sqlx::query_as(
                "SELECT thinking_enabled, reasoning_effort FROM model_aliases WHERE id = $1",
            )
            .bind(alias_id)
            .fetch_one(&mut *connection)
            .await
            .expect("thinking defaults");
            assert_eq!(thinking, (true, "high".to_owned()), "{name}");
        }
        // 思考模式 CHECK 拒绝非法枚举；显式值可写入并在重跑迁移后保留。
        let err =
            sqlx::query("UPDATE model_aliases SET reasoning_effort = 'minimal' WHERE id = $1")
                .bind(alias_b)
                .execute(&mut *connection)
                .await
                .expect_err("invalid reasoning_effort must be rejected");
        assert!(err
            .to_string()
            .contains("model_aliases_reasoning_effort_check"));
        sqlx::query(
            "UPDATE model_aliases SET thinking_enabled = false, reasoning_effort = 'xhigh' \
             WHERE id = $1",
        )
        .bind(alias_b)
        .execute(&mut *connection)
        .await
        .expect("valid thinking config update");
        let legacy_version: Uuid =
            sqlx::query_scalar("SELECT id FROM model_versions WHERE alias_id = $1")
                .bind(alias_a)
                .fetch_one(&mut *connection)
                .await
                .expect("legacy v1");

        // 路由/价格回填到 v1 且保留 alias_id 冗余列与字段。
        let route_row: (Uuid, Uuid, String, i32, i32, String, Vec<String>, Vec<String>) =
            sqlx::query_as(
                "SELECT version_id, alias_id, upstream_model, priority, weight, transform, capabilities, protocols \
                 FROM route_targets WHERE id = $1",
            )
            .bind(route_id)
            .fetch_one(&mut *connection)
            .await
            .expect("route backfill");
        assert_eq!(route_row.0, legacy_version);
        assert_eq!(route_row.1, alias_a);
        assert_eq!(route_row.2, "legacy-upstream");
        assert_eq!(route_row.3, 10);
        assert_eq!(route_row.4, 3);
        assert_eq!(route_row.5, "canonical");
        assert_eq!(route_row.6, vec!["vision".to_owned()]);
        assert_eq!(
            route_row.7,
            vec!["openai_chat".to_owned(), "anthropic_messages".to_owned()]
        );
        let price_row: (Uuid, Uuid) =
            sqlx::query_as("SELECT version_id, alias_id FROM model_prices WHERE id = $1")
                .bind(price_id)
                .fetch_one(&mut *connection)
                .await
                .expect("price backfill");
        assert_eq!(price_row, (legacy_version, alias_a));

        // usage 版本列默认值/可空。
        let usage_row: (String, Option<Uuid>) = sqlx::query_as(
            "SELECT model_version, version_id FROM usage_requests WHERE request_id = $1",
        )
        .bind(request_id)
        .fetch_one(&mut *connection)
        .await
        .expect("usage backfill row");
        assert_eq!(usage_row.0, "");
        assert_eq!(usage_row.1, None);
        let item_version: String = sqlx::query_scalar(
            "SELECT model_version FROM usage_request_items WHERE request_id = $1",
        )
        .bind(request_id)
        .fetch_one(&mut *connection)
        .await
        .expect("usage item version");
        assert_eq!(item_version, "");

        // 非空 + 外键 + 旧唯一索引删除 + 新唯一索引/部分唯一索引存在。
        for table in ["route_targets", "model_prices"] {
            let nullable: String = sqlx::query_scalar(
                "SELECT is_nullable FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = $1 AND column_name = 'version_id'",
            )
            .bind(table)
            .fetch_one(&mut *connection)
            .await
            .expect("version_id nullable");
            assert_eq!(nullable, "NO", "{table}.version_id");
            let fk_count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_constraint \
                 WHERE conrelid = $1::regclass AND contype = 'f' \
                   AND confrelid = 'public.model_versions'::regclass",
            )
            .bind(format!("public.{table}"))
            .fetch_one(&mut *connection)
            .await
            .expect("version fk");
            assert_eq!(fk_count, 1, "{table} version_id fk");
        }
        let old_route_index = count(
            &pool,
            "SELECT count(*) FROM pg_indexes WHERE schemaname = 'public' AND indexname = 'route_targets_unique_key'",
        )
        .await;
        assert_eq!(old_route_index, 0);
        let old_price_index = count(
            &pool,
            "SELECT count(*) FROM pg_indexes WHERE schemaname = 'public' AND indexname = 'model_prices_alias_id_key'",
        )
        .await;
        assert_eq!(old_price_index, 0);
        for index in [
            "model_versions_alias_version_key",
            "model_versions_single_active_key",
            "model_versions_alias_idx",
            "route_targets_version_unique_key",
            "model_prices_version_key",
        ] {
            let exists = count(
                &pool,
                &format!(
                    "SELECT count(*) FROM pg_indexes WHERE schemaname = 'public' AND indexname = '{index}'"
                ),
            )
            .await;
            assert_eq!(exists, 1, "missing index {index}");
        }
        let single_active_def: String = sqlx::query_scalar(
            "SELECT indexdef FROM pg_indexes \
             WHERE schemaname = 'public' AND indexname = 'model_versions_single_active_key'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("single active indexdef");
        assert!(
            single_active_def.contains("WHERE") && single_active_def.contains("active"),
            "{single_active_def}"
        );

        // DB 单活拒绝：为同一别名再插入 active 版本。
        let err = sqlx::query(
            "INSERT INTO model_versions (alias_id, version, status) VALUES ($1, 'v2', 'active')",
        )
        .bind(alias_a)
        .execute(&mut *connection)
        .await
        .expect_err("second active must be rejected");
        assert!(err.to_string().contains("model_versions_single_active_key"));

        // DB 版本名大小写不敏感唯一 & 格式 CHECK。
        let err = sqlx::query(
            "INSERT INTO model_versions (alias_id, version, status) VALUES ($1, 'V1', 'inactive')",
        )
        .bind(alias_a)
        .execute(&mut *connection)
        .await
        .expect_err("case-insensitive duplicate version must be rejected");
        assert!(err.to_string().contains("model_versions_alias_version_key"));
        for bad in ["", "bad version", "v/1", &"a".repeat(33)] {
            let result = sqlx::query(
                "INSERT INTO model_versions (alias_id, version, status) VALUES ($1, $2, 'inactive')",
            )
            .bind(alias_a)
            .bind(bad)
            .execute(&mut *connection)
            .await;
            assert!(result.is_err(), "invalid version {bad:?} must be rejected");
        }

        // 新版本可插入路由/价格；同版本重复仍被唯一索引拒绝，跨版本允许同渠道/上游模型。
        let v2_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_versions (alias_id, version, status) VALUES ($1, 'v2', 'inactive') RETURNING id",
        )
        .bind(alias_a)
        .fetch_one(&mut *connection)
        .await
        .expect("v2");
        let err = sqlx::query(
            "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
             VALUES ($1, $2, $3, 'LEGACY-UPSTREAM')",
        )
        .bind(alias_a)
        .bind(legacy_version)
        .bind(channel)
        .execute(&mut *connection)
        .await
        .expect_err("duplicate route in v1 must be rejected");
        assert!(err.to_string().contains("route_targets_version_unique_key"));
        sqlx::query(
            "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
             VALUES ($1, $2, $3, 'legacy-upstream')",
        )
        .bind(alias_a)
        .bind(v2_id)
        .bind(channel)
        .execute(&mut *connection)
        .await
        .expect("same upstream in another version allowed");
        let err = sqlx::query(
            "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'CNY')",
        )
        .bind(alias_a)
        .bind(legacy_version)
        .execute(&mut *connection)
        .await
        .expect_err("duplicate price in v1 must be rejected");
        assert!(err.to_string().contains("model_prices_version_key"));
        sqlx::query(
            "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'USD')",
        )
        .bind(alias_a)
        .bind(v2_id)
        .execute(&mut *connection)
        .await
        .expect("price in another version allowed");

        // model_aliases 能力上限列默认值 1000000/128000（仍可显式 null 清空）；
        // 思考模式默认开启 + high。
        for (column, expected_default) in [
            ("max_context_tokens", "1000000"),
            ("max_output_tokens", "128000"),
            ("thinking_enabled", "true"),
            ("reasoning_effort", "high"),
        ] {
            let column_default: Option<String> = sqlx::query_scalar(
                "SELECT column_default FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'model_aliases' AND column_name = $1",
            )
            .bind(column)
            .fetch_one(&mut *connection)
            .await
            .expect("max token default");
            assert!(
                column_default
                    .as_deref()
                    .is_some_and(|value| value.contains(expected_default)),
                "{column} default: {column_default:?}"
            );
        }
        // 中文 COMMENT 齐全。
        assert_table_comment(&mut connection, "model_versions").await;
        for column in [
            "id",
            "alias_id",
            "version",
            "description",
            "status",
            "activated_at",
            "created_by",
            "updated_by",
            "created_at",
            "updated_at",
        ] {
            assert_column_comment(&mut connection, "model_versions", column).await;
        }
        for (table, column) in [
            ("model_aliases", "thinking_enabled"),
            ("model_aliases", "reasoning_effort"),
            ("route_targets", "version_id"),
            ("model_prices", "version_id"),
            ("usage_requests", "model_version"),
            ("usage_requests", "version_id"),
            ("usage_request_items", "model_version"),
        ] {
            assert_column_comment(&mut connection, table, column).await;
        }

        // config_revisions 白名单/触发器覆盖 model_versions。
        let trigger_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_trigger WHERE tgrelid = 'public.model_versions'::regclass \
             AND tgname = 'trg_model_versions_config_revision' AND NOT tgisinternal",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("model_versions trigger");
        assert_eq!(trigger_count, 1);
        let revisions_before = count(
            &pool,
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_versions'",
        )
        .await;
        sqlx::query("UPDATE model_versions SET description = '触发测试' WHERE id = $1")
            .bind(v2_id)
            .execute(&mut *connection)
            .await
            .expect("update version triggers revision");
        let revisions_after = count(
            &pool,
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_versions'",
        )
        .await;
        assert_eq!(revisions_after, revisions_before + 1);

        // 应用层显式 null 清空后重跑迁移不应被回填覆盖。
        sqlx::query("UPDATE model_aliases SET max_context_tokens = NULL WHERE id = $1")
            .bind(alias_b)
            .execute(&mut *connection)
            .await
            .expect("explicit null clear");
        // 重跑 0034 幂等：不新增版本、不复写配置版本。
        let version_total_before = count(&pool, "SELECT count(*) FROM model_versions").await;
        let revisions_total_before = count(&pool, "SELECT count(*) FROM config_revisions").await;
        sqlx::raw_sql(&sql_0034)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0034 is idempotent");
        let version_total_after = count(&pool, "SELECT count(*) FROM model_versions").await;
        let revisions_total_after = count(&pool, "SELECT count(*) FROM config_revisions").await;
        assert_eq!(version_total_after, version_total_before);
        assert_eq!(revisions_total_after, revisions_total_before);
        let cleared_context: Option<i32> =
            sqlx::query_scalar("SELECT max_context_tokens FROM model_aliases WHERE id = $1")
                .bind(alias_b)
                .fetch_one(&mut *connection)
                .await
                .expect("cleared context");
        assert_eq!(cleared_context, None);
        let preserved_thinking: (bool, String) = sqlx::query_as(
            "SELECT thinking_enabled, reasoning_effort FROM model_aliases WHERE id = $1",
        )
        .bind(alias_b)
        .fetch_one(&mut *connection)
        .await
        .expect("preserved thinking config");
        assert_eq!(preserved_thinking, (false, "xhigh".to_owned()));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：全新库 1..34 + 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 34).await;
        sqlx::raw_sql(&sql_0034)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0034 on fresh");
        let table_exists = count(
            &pool,
            "SELECT count(*) FROM information_schema.tables \
             WHERE table_schema = 'public' AND table_name = 'model_versions'",
        )
        .await;
        assert_eq!(table_exists, 1);
        assert_table_comment(&mut connection, "model_versions").await;
        for (table, column) in [
            ("model_aliases", "thinking_enabled"),
            ("model_aliases", "reasoning_effort"),
            ("route_targets", "version_id"),
            ("model_prices", "version_id"),
            ("usage_requests", "model_version"),
            ("usage_requests", "version_id"),
            ("usage_request_items", "model_version"),
        ] {
            assert_column_comment(&mut connection, table, column).await;
        }
        // 双 active 拒绝。
        let alias: Uuid =
            sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('fresh') RETURNING id")
                .fetch_one(&mut *connection)
                .await
                .expect("fresh alias");
        sqlx::query(
            "INSERT INTO model_versions (alias_id, version, status, activated_at) \
             VALUES ($1, 'v1', 'active', now())",
        )
        .bind(alias)
        .execute(&mut *connection)
        .await
        .expect("fresh v1");
        let err = sqlx::query(
            "INSERT INTO model_versions (alias_id, version, status, activated_at) \
             VALUES ($1, 'v2', 'active', now())",
        )
        .bind(alias)
        .execute(&mut *connection)
        .await
        .expect_err("second active rejected");
        assert!(err.to_string().contains("model_versions_single_active_key"));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req042_alias_normalization_immutability_and_version_api() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-042 version API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin042v", "admin").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_a = create_channel(&app, &token, "channel-a", "https://a.example.test").await;
    let schedule_id: Uuid = sqlx::query_scalar(
        "INSERT INTO billing_schedules (name, timezone, holiday_calendar, rules) \
         VALUES ('REQ042 时段', 'Asia/Shanghai', '', \
                 '[{\"key\":\"all\",\"when\":{},\"multiplier_bp\":10000}]'::jsonb) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("schedule");

    // 名称规范化：trim + lowercase。
    let (status, created) = create_model(
        &app,
        &token,
        &provider_id,
        json!({"name": "  DeepSeek-Flash  "}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["name"], "deepseek-flash");
    assert_eq!(created["active_version"], "v1");
    assert_eq!(created["version_count"], 1);
    assert_eq!(created["target_count"], 0);
    assert_eq!(created["is_listed"], false);
    assert_eq!(created["max_context_tokens"], 1_000_000);
    assert_eq!(created["max_output_tokens"], 128_000);
    assert_eq!(created["thinking_enabled"], true);
    assert_eq!(
        created["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    assert!(created.get("reasoning_effort").is_none());
    // 显式 null 与未传同样落到默认能力上限。
    let (status, null_bounds) = create_model(
        &app,
        &token,
        &provider_id,
        json!({
            "name": "Null-Bounds-Model",
            "max_context_tokens": null,
            "max_output_tokens": null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{null_bounds}");
    assert_eq!(null_bounds["name"], "null-bounds-model");
    assert_eq!(null_bounds["max_context_tokens"], 1_000_000);
    assert_eq!(null_bounds["max_output_tokens"], 128_000);
    assert_eq!(null_bounds["thinking_enabled"], true);
    assert_eq!(
        null_bounds["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    // 思考模式完整配置：关闭 + 推理强度子集。
    let (status, thinking_full) = create_model(
        &app,
        &token,
        &provider_id,
        json!({
            "name": "Thinking-Full",
            "thinking_enabled": false,
            "reasoning_efforts": ["low", "xhigh"]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{thinking_full}");
    assert_eq!(thinking_full["name"], "thinking-full");
    assert_eq!(thinking_full["thinking_enabled"], false);
    assert_eq!(thinking_full["reasoning_efforts"], json!(["low", "xhigh"]));
    // 非法推理强度创建（未知值/空数组/重复值/旧单值字段）→ 400 invalid_request。
    for (index, effort) in ["minimal", "ultra", "HIGH", " high", ""].iter().enumerate() {
        let (status, body) = create_model(
            &app,
            &token,
            &provider_id,
            json!({
                "name": format!("bad-effort-{index}"),
                "reasoning_efforts": [effort]
            }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "effort={effort:?}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    for (index, payload) in [
        json!({"reasoning_efforts": []}),
        json!({"reasoning_efforts": ["low", "low"]}),
        json!({"reasoning_effort": "high"}),
    ]
    .iter()
    .enumerate()
    {
        let mut request = json!({"name": format!("bad-efforts-shape-{index}")});
        for (key, value) in payload.as_object().expect("payload object") {
            request[key] = value.clone();
        }
        let (status, body) = create_model(&app, &token, &provider_id, request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let alias_id = created["id"].as_str().expect("alias id").to_owned();
    let v1_id = created["active_version_id"]
        .as_str()
        .expect("active version id")
        .to_owned();

    // 非法名称与重复（大小写不敏感）拒绝。
    for name in [
        "",
        "   ",
        "Bad Name",
        "-leading",
        ".leading",
        "bad:name",
        "模型名",
        &"a".repeat(65),
    ] {
        let (status, body) = create_model(&app, &token, &provider_id, json!({"name": name})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "name={name:?}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let (status, body) = create_model(
        &app,
        &token,
        &provider_id,
        json!({"name": "DEEPSEEK-FLASH"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");

    // PATCH 修改 name 为不同值 → 400 model_alias_name_immutable。
    let (status, body) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"name": "new-name"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "model_alias_name_immutable");
    assert_eq!(
        body["error"]["message"],
        "模型别名创建后不可修改，请重新创建"
    );
    // 大小写相同视为无变更；同时允许其他字段更新。
    let (status, same_name) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"name": "DEEPSEEK-FLASH"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{same_name}");
    assert_eq!(same_name["name"], "deepseek-flash");
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"name": "DeepSeek-Flash", "description": "已更新描述"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(patched["name"], "deepseek-flash");
    assert_eq!(patched["description"], "已更新描述");
    assert_eq!(patched["thinking_enabled"], true);
    assert_eq!(
        patched["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    assert!(patched.get("reasoning_effort").is_none());

    // 思考模式 PATCH 部分更新：仅改开关不改强度，再仅改强度不改开关。
    let (status, thinking_off) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"thinking_enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{thinking_off}");
    assert_eq!(thinking_off["thinking_enabled"], false);
    assert_eq!(
        thinking_off["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    let (status, effort_medium) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"reasoning_efforts": ["low", "medium"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{effort_medium}");
    assert_eq!(effort_medium["thinking_enabled"], false);
    assert_eq!(effort_medium["reasoning_efforts"], json!(["low", "medium"]));
    assert!(effort_medium.get("reasoning_effort").is_none());
    for payload in [
        json!({"reasoning_efforts": ["ultra"]}),
        json!({"reasoning_efforts": []}),
        json!({"reasoning_efforts": ["low", "low"]}),
        json!({"reasoning_efforts": null}),
        json!({"reasoning_effort": "high"}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/admin/v1/models/{alias_id}"),
            &token,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    // 初始版本列表。
    let (status, versions) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = versions["items"].as_array().expect("versions");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], v1_id.as_str());
    assert_eq!(items[0]["version"], "v1");
    assert_eq!(items[0]["status"], "active");
    assert_eq!(items[0]["route_count"], 0);
    assert_eq!(
        items[0]["price_summary"],
        json!({"has_price": false, "currency": null, "item_count": 0})
    );
    assert!(items[0]["activated_at"].is_string());

    // v1 路由与价格（含协议/能力/时段/币种/阶梯）。
    let (status, v1_target) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "upstream-v1",
            "priority": 10,
            "weight": 5,
            "transform": "canonical",
            "capabilities": ["vision", "tools"],
            "protocols": ["anthropic_messages", "openai_chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v1_target}");
    assert_eq!(v1_target["version_id"], v1_id.as_str());
    assert_eq!(v1_target["version"], "v1");
    let v1_target_id = v1_target["id"].as_str().expect("v1 target id").to_owned();

    let tier_scheme = json!({
        "levels": [
            {"key": "base", "when": {"context": "<=1000"}},
            {"key": "long", "when": {}}
        ]
    });
    let v1_items = json!([
        {
            "item_code": "text_input",
            "per_units": 1000000,
            "prices": {"base": 1000000, "long": 2000000},
            "cost_prices": {"base": 500000, "long": 1000000}
        },
        {
            "item_code": "text_output",
            "per_units": 1000000,
            "prices": {"base": 3000000, "long": 6000000},
            "cost_prices": {"base": 1000000, "long": 2000000}
        }
    ]);
    let (status, v1_price) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "currency": "USD",
            "tier_scheme": tier_scheme,
            "schedule_id": schedule_id,
            "items": v1_items
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v1_price}");
    assert_eq!(v1_price["version_id"], v1_id.as_str());
    assert_eq!(v1_price["version"], "v1");
    assert_eq!(v1_price["is_active_version"], true);
    let v1_price_id = v1_price["id"].as_str().expect("v1 price id").to_owned();

    let (status, versions) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(versions["items"][0]["route_count"], 1);
    assert_eq!(
        versions["items"][0]["price_summary"],
        json!({"has_price": true, "currency": "USD", "item_count": 2})
    );

    // 新建 v2：默认从 active v1 复制路由与价格（独立行）。
    let model_version_revisions_before = count(
        &pool,
        "SELECT count(*) FROM config_revisions WHERE table_name = 'model_versions'",
    )
    .await;
    let (status, v2) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "v2", "description": "第二版"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v2}");
    assert_eq!(v2["version"], "v2");
    assert_eq!(v2["description"], "第二版");
    assert_eq!(v2["status"], "inactive");
    assert_eq!(v2["activated_at"], Value::Null);
    assert_eq!(v2["route_count"], 1);
    assert_eq!(
        v2["price_summary"],
        json!({"has_price": true, "currency": "USD", "item_count": 2})
    );
    let v2_id = v2["id"].as_str().expect("v2 id").to_owned();
    let model_version_revisions_after = count(
        &pool,
        "SELECT count(*) FROM config_revisions WHERE table_name = 'model_versions'",
    )
    .await;
    assert_eq!(
        model_version_revisions_after,
        model_version_revisions_before + 1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_logs WHERE action = 'model_version.create'"
        )
        .await,
        1
    );
    let create_audit_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_version.create' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("create audit");
    assert_eq!(create_audit_detail["version"], "v2");
    assert_eq!(create_audit_detail["copy_from_version_id"], v1_id.as_str());
    assert_eq!(create_audit_detail["route_count"], 1);
    assert_eq!(create_audit_detail["price_summary"]["item_count"], 2);

    // 复制后是独立行：路由字段一致但 id/version 不同；价格行/明细一致但 id 不同。
    let copied_route: (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT id, version_id, channel_id FROM route_targets WHERE version_id = $1",
    )
    .bind(Uuid::parse_str(&v2_id).expect("v2 uuid"))
    .fetch_one(&pool)
    .await
    .expect("copied route");
    assert_ne!(copied_route.0.to_string(), v1_target_id);
    assert_eq!(copied_route.1.to_string(), v2_id);
    assert_eq!(copied_route.2.to_string(), channel_a);
    let copied_route_fields: (String, i32, i32, String, Vec<String>, Vec<String>) = sqlx::query_as(
        "SELECT upstream_model, priority, weight, transform, capabilities, protocols \
         FROM route_targets WHERE version_id = $1",
    )
    .bind(Uuid::parse_str(&v2_id).expect("v2 uuid"))
    .fetch_one(&pool)
    .await
    .expect("copied route fields");
    assert_eq!(
        copied_route_fields,
        (
            "upstream-v1".to_owned(),
            10,
            5,
            "canonical".to_owned(),
            vec!["vision".to_owned(), "tools".to_owned()],
            vec!["anthropic_messages".to_owned(), "openai_chat".to_owned()]
        )
    );
    let copied_price: (Uuid, String, Option<Uuid>, Value) = sqlx::query_as(
        "SELECT id, currency, schedule_id, tier_scheme FROM model_prices WHERE version_id = $1",
    )
    .bind(Uuid::parse_str(&v2_id).expect("v2 uuid"))
    .fetch_one(&pool)
    .await
    .expect("copied price");
    assert_ne!(copied_price.0.to_string(), v1_price_id);
    assert_eq!(copied_price.1, "USD");
    assert_eq!(copied_price.2, Some(schedule_id));
    assert_eq!(copied_price.3, tier_scheme);
    let copied_price_id = copied_price.0;
    let copied_items: Vec<(String, Value, Value)> = sqlx::query_as(
        "SELECT item_code, prices, cost_prices FROM model_price_items WHERE price_id = $1 ORDER BY item_code",
    )
    .bind(copied_price_id)
    .fetch_all(&pool)
    .await
    .expect("copied items");
    assert_eq!(copied_items.len(), 2);
    assert_eq!(
        copied_items[0].0, "text_input",
        "copied items sorted by item_code"
    );
    assert_eq!(copied_items[0].1, json!({"base": 1000000, "long": 2000000}));
    assert_eq!(copied_items[0].2, json!({"base": 500000, "long": 1000000}));

    // 改 v2 不影响 v1（路由 & 价格独立）。
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/targets/{}", copied_route.0),
        &token,
        Some(json!({"priority": 50})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, v1_targets) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v1_targets["items"][0]["priority"], 10);
    let (status, v2_targets) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets?version_id={v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v2_targets["items"][0]["priority"], 50);

    let (status, updated_v2_price) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{copied_price_id}"),
        &token,
        Some(json!({
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"base": 9000000, "long": 9000000},
                "cost_prices": {"base": 0, "long": 0}
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated_v2_price}");
    assert_eq!(
        updated_v2_price["items"].as_array().expect("items").len(),
        1
    );
    let (status, v1_price_after) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{v1_price_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v1_price_after["currency"], "USD");
    assert_eq!(v1_price_after["items"].as_array().expect("items").len(), 2);
    assert_eq!(
        v1_price_after["items"][0]["prices"],
        json!({"base": 1000000, "long": 2000000})
    );

    // 版本唯一（大小写不敏感）与非法格式。
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "V2"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    for bad in ["", "bad version", "v/1", &"a".repeat(33)] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            &format!("/api/admin/v1/models/{alias_id}/versions"),
            &token,
            Some(json!({"version": bad})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "version={bad:?}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    // copy_from_version_id: null 表示不复制；显式指定 v1 复制；跨别名 404。
    let (status, v3) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "v3", "copy_from_version_id": null})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v3}");
    assert_eq!(v3["route_count"], 0);
    assert_eq!(
        v3["price_summary"],
        json!({"has_price": false, "currency": null, "item_count": 0})
    );
    let (status, v4) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "v4", "copy_from_version_id": v1_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{v4}");
    assert_eq!(v4["route_count"], 1);
    assert_eq!(v4["price_summary"]["item_count"], 2);
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "v5", "copy_from_version_id": Uuid::new_v4()})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{}/versions", Uuid::new_v4()),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{}/versions", Uuid::new_v4()),
        &token,
        Some(json!({"version": "v1"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 激活 v2：单活切换、幂等、审计。
    let (status, activated) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{activated}");
    assert_eq!(activated["status"], "active");
    assert!(activated["activated_at"].is_string());
    let active_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT version, status FROM model_versions WHERE alias_id = $1 ORDER BY version",
    )
    .bind(Uuid::parse_str(&alias_id).expect("alias uuid"))
    .fetch_all(&pool)
    .await
    .expect("versions status");
    assert_eq!(
        active_rows,
        vec![
            ("v1".to_owned(), "inactive".to_owned()),
            ("v2".to_owned(), "active".to_owned()),
            ("v3".to_owned(), "inactive".to_owned()),
            ("v4".to_owned(), "inactive".to_owned()),
        ]
    );
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM model_versions WHERE alias_id = '{alias_id}' AND status = 'active'"
            )
        )
        .await,
        1
    );
    let activate_audits_before = count(
        &pool,
        "SELECT count(*) FROM audit_logs WHERE action = 'model_version.activate'",
    )
    .await;
    assert!(activate_audits_before >= 1);
    // 重复激活幂等。
    let (status, activated_again) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{activated_again}");
    assert_eq!(activated_again["status"], "active");
    assert_eq!(
        count(
            &pool,
            &format!(
                "SELECT count(*) FROM model_versions WHERE alias_id = '{alias_id}' AND status = 'active'"
            )
        )
        .await,
        1
    );

    // 目标不属于该 alias 或不存在 → 404。
    let (status, other_model) =
        create_model(&app, &token, &provider_id, json!({"name": "other-model"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let other_alias_id = other_model["id"].as_str().expect("other alias id");
    let other_v1 = other_model["active_version_id"]
        .as_str()
        .expect("other v1 id");
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions/{other_v1}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/admin/v1/models/{alias_id}/versions/{}/activate",
            Uuid::new_v4()
        ),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 模型摘要反映 active 版本与 active 版本路由数。
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["active_version"], "v2");
    assert_eq!(detail["version_count"], 4);
    assert_eq!(detail["target_count"], 1);
    assert_eq!(detail["is_listed"], true);
    assert_eq!(detail["thinking_enabled"], false);
    assert_eq!(detail["reasoning_efforts"], json!(["low", "medium"]));
    assert!(detail.get("reasoning_effort").is_none());
    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=deepseek-flash",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"][0]["active_version"], "v2");
    assert_eq!(list["items"][0]["version_count"], 4);
    assert_eq!(list["items"][0]["target_count"], 1);
    assert_eq!(list["items"][0]["is_listed"], true);
    assert_eq!(list["items"][0]["thinking_enabled"], false);
    assert_eq!(
        list["items"][0]["reasoning_efforts"],
        json!(["low", "medium"])
    );
    assert!(list["items"][0].get("reasoning_effort").is_none());

    // 历史版本价格仍可查询且标记非生效。
    let (status, prices) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(prices["total"], 3);
    let price_items = prices["items"].as_array().expect("price items");
    let v1_price_row = price_items
        .iter()
        .find(|item| item["id"] == v1_price_id)
        .expect("v1 price row");
    assert_eq!(v1_price_row["version_id"], v1_id.as_str());
    assert_eq!(v1_price_row["version"], "v1");
    assert_eq!(v1_price_row["is_active_version"], false);
    let v2_price_row = price_items
        .iter()
        .find(|item| item["version_id"] == v2_id.as_str())
        .expect("v2 price row");
    assert_eq!(v2_price_row["version"], "v2");
    assert_eq!(v2_price_row["is_active_version"], true);

    // PATCH 版本描述/改名；重名 409；非法 400；审计；不提供删除。
    let (status, patched_v2) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        &token,
        Some(json!({"description": "新版说明"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched_v2}");
    assert_eq!(patched_v2["description"], "新版说明");
    assert_eq!(patched_v2["version"], "v2");
    let (status, renamed_v2) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        &token,
        Some(json!({"version": "v2-renamed"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renamed_v2}");
    assert_eq!(renamed_v2["version"], "v2-renamed");
    let (status, body) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        &token,
        Some(json!({"version": "V1"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    for bad in ["", "bad version", "v/1"] {
        let (status, _) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
            &token,
            Some(json!({"version": bad})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "rename={bad:?}");
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_logs WHERE action = 'model_version.update'"
        )
        .await,
        2
    );
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        &token,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let response = send(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    let (status, versions) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v2_row = versions["items"]
        .as_array()
        .expect("versions")
        .iter()
        .find(|item| item["id"] == v2_id.as_str())
        .expect("v2 row");
    assert_eq!(v2_row["version"], "v2-renamed");
    assert_eq!(v2_row["description"], "新版说明");
    assert_eq!(v2_row["status"], "active");

    // 删除守卫：存在路由/价格 → 409；无引用模型可删除并清理版本。
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, temp_model) =
        create_model(&app, &token, &provider_id, json!({"name": "temp-model"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let temp_id = temp_model["id"].as_str().expect("temp id");
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{temp_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        count(
            &pool,
            &format!("SELECT count(*) FROM model_versions WHERE alias_id = '{temp_id}'")
        )
        .await,
        0
    );
    let _ = other_alias_id;

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req042_route_targets_prices_preview_and_portal_by_version() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-042 version routing test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin042r", "admin").await;
    let portal_token = issue_portal_token(&pool, "owner042@example.local").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let channel_a = create_channel(&app, &token, "channel-a", "https://a.example.test").await;
    let channel_b = create_channel(&app, &token, "channel-b", "https://b.example.test").await;

    let (status, model) =
        create_model(&app, &token, &provider_id, json!({"name": "Version-Model"})).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(model["name"], "version-model");
    let alias_id = model["id"].as_str().expect("alias id").to_owned();
    let v1_id = model["active_version_id"]
        .as_str()
        .expect("v1 id")
        .to_owned();
    let (status, other_model) = create_model(
        &app,
        &token,
        &provider_id,
        json!({"name": "other-route-model"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let other_alias_id = other_model["id"].as_str().expect("other alias").to_owned();
    let other_v1_id = other_model["active_version_id"]
        .as_str()
        .expect("other v1")
        .to_owned();

    // 无 active 版本的模型（直接插入模拟历史/异常数据）路由默认查询 404。
    let no_version_alias: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('no-version') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("no version alias");
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{no_version_alias}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({"alias_id": no_version_alias, "items": [{"item_code": "text_input", "prices": {"default": 1}}]})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // v2 不复制路由/价格（显式 null）。
    let (status, v2) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions"),
        &token,
        Some(json!({"version": "v2", "copy_from_version_id": null})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let v2_id = v2["id"].as_str().expect("v2 id").to_owned();

    // 嵌套路由目标：默认 active v1；显式 version_id 写 v2；跨版本可同渠道+上游模型。
    let (status, t1) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "shared-upstream",
            "protocols": ["openai_chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{t1}");
    assert_eq!(t1["version_id"], v1_id.as_str());
    assert_eq!(t1["version"], "v1");
    let t1_id = t1["id"].as_str().expect("t1 id").to_owned();
    let (status, t2) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_a,
            "upstream_model": "shared-upstream",
            "version_id": v2_id,
            "priority": 10,
            "weight": 1,
            "protocols": ["deepseek_chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{t2}");
    assert_eq!(t2["version_id"], v2_id.as_str());
    assert_eq!(t2["version"], "v2");
    let t2_id = t2["id"].as_str().expect("t2 id").to_owned();
    // 同版本重复 → 409。
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "SHARED-UPSTREAM"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "shared-upstream", "version_id": v2_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // 不属于该 alias 的 version_id / 非法 uuid。
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "bad-version", "version_id": other_v1_id})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "bad-version", "version_id": "not-a-uuid"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 查询：默认 active v1；version_id 过滤；兼容 /route-targets 路径别名。
    let (status, v1_targets) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v1_targets["items"].as_array().expect("v1").len(), 1);
    assert_eq!(v1_targets["items"][0]["id"], t1_id);
    assert_eq!(v1_targets["items"][0]["version_id"], v1_id.as_str());
    assert_eq!(v1_targets["items"][0]["version"], "v1");
    let (status, route_targets_alias_path) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/route-targets?version_id={v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        route_targets_alias_path["items"]
            .as_array()
            .expect("v2")
            .len(),
        1
    );
    assert_eq!(route_targets_alias_path["items"][0]["id"], t2_id);
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets?version_id=not-a-uuid"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets?version_id={other_v1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // v2 增加第二条路由（channel_b, priority 50）用于全局排序/过滤。
    let (status, t2b) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({
            "channel_id": channel_b,
            "upstream_model": "v2-b",
            "version_id": v2_id,
            "priority": 50,
            "weight": 2
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let t2b_id = t2b["id"].as_str().expect("t2b id").to_owned();

    // PATCH/DELETE 按 target id 且校验 alias 匹配；v1 修改不影响 v2。
    let (status, patched_t1) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}/targets/{t1_id}"),
        &token,
        Some(json!({"priority": 200})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched_t1["priority"], 200);
    assert_eq!(patched_t1["version_id"], v1_id.as_str());
    assert_eq!(patched_t1["version"], "v1");
    let (status, v2_targets_after) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets?version_id={v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v2_targets_after["items"].as_array().expect("v2").len(), 2);
    let t2_after = v2_targets_after["items"]
        .as_array()
        .expect("v2")
        .iter()
        .find(|item| item["id"] == t2_id)
        .expect("t2 after");
    assert_eq!(t2_after["priority"], 10);
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{other_alias_id}/targets/{t1_id}"),
        &token,
        Some(json!({"priority": 1})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{other_alias_id}/targets/{t1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 全局路由目标：默认所有版本 + 新字段；version_id 过滤；排序保持 priority ASC, weight DESC, id ASC。
    let (status, all_targets) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?alias_id={alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all_targets["total"], 3);
    let all_items = all_targets["items"].as_array().expect("all targets");
    for item in all_items {
        for key in ["version_id", "version", "is_active_version"] {
            assert!(item.get(key).is_some(), "missing {key}");
        }
    }
    let v2_filtered = all_items
        .iter()
        .filter(|item| item["version_id"] == v2_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(v2_filtered.len(), 2);
    assert!(v2_filtered
        .iter()
        .all(|item| item["version"] == "v2" && item["is_active_version"] == false));
    let v1_filtered = all_items
        .iter()
        .find(|item| item["version_id"] == v1_id.as_str())
        .expect("v1 item");
    assert_eq!(v1_filtered["id"], t1_id);
    assert_eq!(v1_filtered["version"], "v1");
    assert_eq!(v1_filtered["is_active_version"], true);
    // 排序：全局 t2(priority 10) 先于 t2b(priority 50) 先于 t1(priority 200)
    assert_eq!(all_items[0]["id"], t2_id);
    assert_eq!(all_items[1]["id"], t2b_id);
    assert_eq!(all_items[2]["id"], t1_id);
    let (status, by_version) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?version_id={v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_version["total"], 2);
    for item in by_version["items"].as_array().expect("by version") {
        assert_eq!(item["version_id"], v2_id.as_str());
        assert_eq!(item["is_active_version"], false);
    }
    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?version_id=not-a-uuid",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 价格按版本：默认 active 版本；POST 重复版本 409；显式 version_id；跨版本隔离。
    let (status, p1) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "currency": "CNY",
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"default": 1000000},
                "cost_prices": {"default": 0}
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{p1}");
    assert_eq!(p1["version_id"], v1_id.as_str());
    assert_eq!(p1["version"], "v1");
    assert_eq!(p1["is_active_version"], true);
    let p1_id = p1["id"].as_str().expect("p1 id").to_owned();
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, p2) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "version_id": v2_id,
            "currency": "CNY",
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"default": 2000000},
                "cost_prices": {"default": 0}
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{p2}");
    assert_eq!(p2["version_id"], v2_id.as_str());
    assert_eq!(p2["version"], "v2");
    assert_eq!(p2["is_active_version"], false);
    let p2_id = p2["id"].as_str().expect("p2 id").to_owned();
    // 不存在/跨别名 version_id → 404；非法格式 → 400。
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "version_id": Uuid::new_v4(),
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "version_id": other_v1_id,
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({
            "alias_id": alias_id,
            "version_id": "not-a-uuid",
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // PATCH v2 价格不影响 v1（不带 version_id，兼容旧客户端）。
    let (status, p2_updated) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{p2_id}"),
        &token,
        Some(json!({
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"default": 2500000},
                "cost_prices": {"default": 0}
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{p2_updated}");
    assert_eq!(p2_updated["version_id"], v2_id.as_str());
    // PATCH 携带匹配的 version_id（价格抽屉实际请求体）→ 200。
    let (status, p2_with_version) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{p2_id}"),
        &token,
        Some(json!({
            "version_id": v2_id,
            "currency": "CNY",
            "tier_scheme": {"levels": []},
            "schedule_id": null,
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"default": 2500000},
                "cost_prices": {"default": 0},
                "cost_mode": "computed",
                "cost_mapping": {},
                "status": "active"
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{p2_with_version}");
    assert_eq!(p2_with_version["version_id"], v2_id.as_str());
    assert_eq!(
        p2_with_version["items"][0]["prices"],
        json!({"default": 2500000})
    );
    // PATCH 携带不匹配的 version_id → 400 invalid_request 且价格不变。
    let (status, mismatch) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{p2_id}"),
        &token,
        Some(json!({
            "version_id": v1_id,
            "items": [{
                "item_code": "text_input",
                "per_units": 1000000,
                "prices": {"default": 9999999},
                "cost_prices": {"default": 0}
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{mismatch}");
    assert_eq!(mismatch["error"]["code"], "invalid_request");
    let (status, p2_after_mismatch) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{p2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p2_after_mismatch["version_id"], v2_id.as_str());
    assert_eq!(
        p2_after_mismatch["items"][0]["prices"],
        json!({"default": 2500000})
    );
    let (status, p1_after) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{p1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p1_after["version_id"], v1_id.as_str());
    assert_eq!(p1_after["version"], "v1");
    assert_eq!(p1_after["is_active_version"], true);
    assert_eq!(p1_after["items"][0]["prices"], json!({"default": 1000000}));

    // 价格列表过滤 alias_id + version_id。
    let (status, all_prices) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all_prices["total"], 2);
    let (status, only_v2) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias_id}&version_id={v2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(only_v2["total"], 1);
    assert_eq!(only_v2["items"][0]["id"], p2_id);
    assert_eq!(only_v2["items"][0]["version"], "v2");
    assert_eq!(only_v2["items"][0]["is_active_version"], false);
    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models/prices?version_id=not-a-uuid",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 试算：默认 active(v1) 用 v1 价格+路由协议；显式 v2 用 v2 价格+协议。
    let preview = |body: Value| {
        let app = app.clone();
        let token = token.clone();
        async move {
            send_json(
                &app,
                Method::POST,
                "/api/admin/v1/billing/preview",
                &token,
                Some(body),
            )
            .await
        }
    };
    let usage = json!({"prompt_tokens": 1_000_000});
    let (status, preview_v1) = preview(json!({"alias_id": alias_id, "usage": usage})).await;
    assert_eq!(status, StatusCode::OK, "{preview_v1}");
    assert_eq!(preview_v1["version"], "v1");
    assert_eq!(preview_v1["version_id"], v1_id.as_str());
    assert_eq!(preview_v1["protocol"], "openai_chat");
    let v1_line = preview_v1["charge"]["lines"]
        .as_array()
        .expect("v1 lines")
        .iter()
        .find(|line| line["item_code"] == "text_input")
        .expect("v1 text_input line");
    assert_eq!(v1_line["amount_pricing_micro"], 1000000);

    let (status, preview_v2) = preview(json!({
        "alias_id": alias_id,
        "version_id": v2_id,
        "usage": usage
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{preview_v2}");
    assert_eq!(preview_v2["version"], "v2");
    assert_eq!(preview_v2["version_id"], v2_id.as_str());
    assert_eq!(preview_v2["protocol"], "deepseek_chat");
    let v2_line = preview_v2["charge"]["lines"]
        .as_array()
        .expect("v2 lines")
        .iter()
        .find(|line| line["item_code"] == "text_input")
        .expect("v2 text_input line");
    assert_eq!(v2_line["amount_pricing_micro"], 2500000);

    // 试算错误：版本不属于 alias / 不存在 / 无 active 版本。
    let (status, body) = preview(json!({
        "alias_id": alias_id,
        "version_id": other_v1_id,
        "usage": usage
    }))
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "version_not_found");
    let (status, body) = preview(json!({
        "alias_id": no_version_alias,
        "usage": usage
    }))
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "version_not_found");

    // 激活 v2：默认试算切到 v2；仍可指定历史 v1 试算。
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/versions/{v2_id}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, default_after) = preview(json!({"alias_id": alias_id, "usage": usage})).await;
    assert_eq!(status, StatusCode::OK, "{default_after}");
    assert_eq!(default_after["version"], "v2");
    assert_eq!(default_after["version_id"], v2_id.as_str());
    assert_eq!(default_after["protocol"], "deepseek_chat");
    assert_eq!(
        default_after["charge"]["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .find(|line| line["item_code"] == "text_input")
            .expect("line")["amount_pricing_micro"],
        2500000
    );
    let (status, historical_v1) = preview(json!({
        "alias_id": alias_id,
        "version_id": v1_id,
        "usage": usage
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{historical_v1}");
    assert_eq!(historical_v1["version"], "v1");
    assert_eq!(historical_v1["protocol"], "openai_chat");
    assert_eq!(
        historical_v1["charge"]["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .find(|line| line["item_code"] == "text_input")
            .expect("line")["amount_pricing_micro"],
        1000000
    );

    // 门户可见性按 active 版本是否存在路由目标判定。
    let portal_names = |app: axum::Router, token: String| async move {
        let response = send(
            &app,
            Method::GET,
            "/api/portal/v1/models",
            Some(&token),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        body["items"]
            .as_array()
            .expect("portal items")
            .iter()
            .map(|item| item["name"].as_str().expect("name").to_owned())
            .collect::<Vec<_>>()
    };
    // 当前主模型 active v2 有路由 → 可见；other-route-model 无路由不可见。
    let names = portal_names(app.clone(), portal_token.clone()).await;
    assert!(names.contains(&"version-model".to_owned()), "{names:?}");
    assert!(!names.contains(&"other-route-model".to_owned()));
    // 门户模型广场返回思考模式配置字段。
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&portal_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let portal_body = body_json(response).await;
    let portal_model = portal_body["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == "version-model")
        .expect("portal version-model");
    assert_eq!(portal_model["thinking_enabled"], true);
    assert_eq!(
        portal_model["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    assert!(portal_model.get("reasoning_effort").is_none());
    // other-route-model 在 v1 建路由 → 可见；再建无路由 v2 并激活 → 隐藏；给 v2 建路由 → 重新可见。
    let (status, other_t1) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{other_alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "other-v1"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{other_t1}");
    let names = portal_names(app.clone(), portal_token.clone()).await;
    assert!(names.contains(&"other-route-model".to_owned()));
    let (status, other_v2) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{other_alias_id}/versions"),
        &token,
        Some(json!({"version": "v2", "copy_from_version_id": null})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let other_v2_id = other_v2["id"].as_str().expect("other v2 id");
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{other_alias_id}/versions/{other_v2_id}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names = portal_names(app.clone(), portal_token.clone()).await;
    assert!(
        !names.contains(&"other-route-model".to_owned()),
        "active version without routes must hide portal model: {names:?}"
    );
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{other_alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_a, "upstream_model": "other-v2", "version_id": other_v2_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let names = portal_names(app.clone(), portal_token.clone()).await;
    assert!(names.contains(&"other-route-model".to_owned()));

    // 删除一个版本的价格不影响另一个版本。
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/prices/{p2_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, p1_still) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{p1_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p1_still["version_id"], v1_id.as_str());

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
