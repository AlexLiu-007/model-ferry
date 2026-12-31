//! REQ-040 后端集成测试：迁移 0031（协议维度/回填/模板种子/幂等）、路由目标协议集合、
//! 渠道协议 Base URL、映射协议作用域/模板应用、试算按协议解析与默认汇率源 URL。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::modules::usage_mappings::templates::{builtin_templates, ProtocolTemplate};
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use tower::ServiceExt;
use uuid::Uuid;

const JWT_SECRET: &str = "test-only-jwt-secret-0123456789abcdef";
const INSECURE_PASSWORD_HASH: &str = "phc";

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
    let db_name = format!("mf_req040_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0031_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0031_usage_mapping_protocol.sql"))
        .expect("read 0031")
}

fn template_map(templates: Vec<ProtocolTemplate>) -> BTreeMap<String, BTreeMap<String, Value>> {
    templates
        .into_iter()
        .map(|template| {
            (
                template.protocol_code.to_owned(),
                template
                    .items
                    .into_iter()
                    .map(|item| (item.item_code.to_owned(), item.config))
                    .collect(),
            )
        })
        .collect()
}

async fn assert_comment(connection: &mut PgConnection, table: &str, column: &str) {
    let comment: Option<String> = sqlx::query_scalar(
        "SELECT col_description(c.oid, a.attnum) \
         FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid \
         WHERE c.oid = $1::regclass AND a.attname = $2",
    )
    .bind(format!("public.{table}"))
    .bind(column)
    .fetch_one(connection)
    .await
    .expect("column comment query");
    assert!(
        comment.as_deref().is_some_and(|value| !value.is_empty()),
        "missing comment on {table}.{column}"
    );
}

#[tokio::test]
async fn migration_0031_upgrade_backfill_templates_and_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-040 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 30).await;

        sqlx::raw_sql(
            r#"
            INSERT INTO providers (code, name) VALUES
                ('openai', 'OpenAI'),
                ('moonshot', 'Moonshot'),
                ('kimi', 'Kimi'),
                ('custom_vendor', 'Custom Vendor');
            INSERT INTO model_aliases (name, owned_by) VALUES ('legacy-alias', '');
            INSERT INTO channels (name, base_url) VALUES ('legacy-channel', 'https://legacy.example.test');
            INSERT INTO route_targets (alias_id, channel_id, upstream_model)
                SELECT a.id, c.id, 'legacy-model' FROM model_aliases a, channels c;

            INSERT INTO usage_mappings (provider_id, item_code, config)
                SELECT id, 'text_input', '"usage.custom_input"'::jsonb FROM providers WHERE code = 'openai';
            INSERT INTO usage_mappings (provider_id, item_code, config)
                SELECT id, 'request', '{"constant": 1}'::jsonb FROM providers WHERE code = 'openai';
            INSERT INTO usage_mappings (provider_id, item_code, config, updated_at)
                SELECT id, 'text_output', '"usage.moonshot_out"'::jsonb, '2026-01-01T00:00:00Z'::timestamptz
                FROM providers WHERE code = 'moonshot';
            INSERT INTO usage_mappings (provider_id, item_code, config, updated_at)
                SELECT id, 'text_output', '"usage.kimi_out"'::jsonb, '2026-02-01T00:00:00Z'::timestamptz
                FROM providers WHERE code = 'kimi';
            INSERT INTO usage_mappings (provider_id, item_code, config)
                SELECT id, 'text_input', '"usage.custom_only"'::jsonb FROM providers WHERE code = 'custom_vendor';
            INSERT INTO usage_mappings (alias_id, item_code, config)
                SELECT id, 'text_input', '"usage.alias_input"'::jsonb FROM model_aliases WHERE name = 'legacy-alias';
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed pre-0031 data");

        sqlx::raw_sql(&migration_0031_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0031");

        // route_targets.protocols：默认值/CHECK/索引/注释。
        let protocols: Vec<String> =
            sqlx::query_scalar("SELECT protocols FROM route_targets LIMIT 1")
                .fetch_one(&mut *connection)
                .await
                .expect("existing route target protocols");
        assert_eq!(protocols, vec!["openai_chat".to_owned()]);
        let default_expr: String = sqlx::query_scalar(
            "SELECT column_default FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'route_targets' AND column_name = 'protocols'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("protocols default");
        assert!(default_expr.contains("openai_chat"));
        let gin_index: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_indexes \
             WHERE schemaname = 'public' AND indexname = 'route_targets_protocols_gin_idx')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("gin index");
        assert!(gin_index);
        let explicit: Vec<String> = sqlx::query_scalar(
            "INSERT INTO route_targets (alias_id, channel_id, upstream_model, protocols) \
             SELECT a.id, c.id, 'ordered-model', ARRAY['anthropic_messages','openai_chat']::text[] \
             FROM model_aliases a, channels c RETURNING protocols",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("ordered protocols insert");
        assert_eq!(
            explicit,
            vec!["anthropic_messages".to_owned(), "openai_chat".to_owned()]
        );
        for invalid in [
            "ARRAY[]::text[]",
            "ARRAY['bogus_protocol']::text[]",
            "ARRAY[NULL]::text[]",
        ] {
            let result = sqlx::raw_sql(&format!(
                "INSERT INTO route_targets (alias_id, channel_id, upstream_model, protocols) \
                 SELECT a.id, c.id, 'invalid-model', {invalid} FROM model_aliases a, channels c"
            ))
            .execute(&mut *connection)
            .await;
            assert!(result.is_err(), "protocols {invalid} must be rejected");
        }
        assert_comment(&mut connection, "route_targets", "protocols").await;

        // channels.protocol_base_urls：默认 {} / CHECK / 注释。
        let base_urls: Value =
            sqlx::query_scalar("SELECT protocol_base_urls FROM channels LIMIT 1")
                .fetch_one(&mut *connection)
                .await
                .expect("existing protocol_base_urls");
        assert_eq!(base_urls, json!({}));
        sqlx::query(
            "UPDATE channels SET protocol_base_urls = \
             '{\"anthropic_messages\":\"https://api.deepseek.com/anthropic\"}'::jsonb",
        )
        .execute(&mut *connection)
        .await
        .expect("update protocol_base_urls");
        let updated_base_urls: Value =
            sqlx::query_scalar("SELECT protocol_base_urls FROM channels LIMIT 1")
                .fetch_one(&mut *connection)
                .await
                .expect("updated protocol_base_urls");
        assert_eq!(
            updated_base_urls,
            json!({"anthropic_messages": "https://api.deepseek.com/anthropic"})
        );
        assert!(
            sqlx::raw_sql("UPDATE channels SET protocol_base_urls = '[]'::jsonb")
                .execute(&mut *connection)
                .await
                .is_err()
        );
        assert_comment(&mut connection, "channels", "protocol_base_urls").await;

        // usage_mappings：provider_id 列/旧索引删除；新索引/CHECK；数据迁移与种子。
        let provider_column: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'usage_mappings' AND column_name = 'provider_id'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("provider_id column count");
        assert_eq!(provider_column, 0);
        let old_index: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_indexes \
             WHERE schemaname = 'public' AND indexname = 'usage_mappings_provider_key')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old index");
        assert!(!old_index);
        for index in ["usage_mappings_protocol_key", "usage_mappings_alias_key"] {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_indexes WHERE schemaname = 'public' AND indexname = $1)",
            )
            .bind(index)
            .fetch_one(&mut *connection)
            .await
            .expect("unique index");
            assert!(exists, "missing index {index}");
        }
        let scope_check: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = 'public.usage_mappings'::regclass AND conname = 'usage_mappings_scope_check'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("scope check");
        assert!(scope_check.contains("protocol_code") && scope_check.contains("alias_id"));
        assert!(sqlx::raw_sql(
            "INSERT INTO usage_mappings (protocol_code, alias_id, item_code, config) \
             VALUES ('openai_chat', (SELECT id FROM model_aliases LIMIT 1), 'text_input', '\"usage.x\"'::jsonb)"
        )
        .execute(&mut *connection)
        .await
        .is_err());
        assert!(sqlx::raw_sql(
            "INSERT INTO usage_mappings (item_code, config) VALUES ('text_input', '\"usage.x\"'::jsonb)"
        )
        .execute(&mut *connection)
        .await
        .is_err());

        let migrated_input: Value = sqlx::query_scalar(
            "SELECT config FROM usage_mappings WHERE protocol_code = 'openai_chat' AND item_code = 'text_input'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("migrated openai text_input");
        assert_eq!(migrated_input, json!("usage.custom_input"));
        let migrated_request: Value = sqlx::query_scalar(
            "SELECT config FROM usage_mappings WHERE protocol_code = 'openai_chat' AND item_code = 'request'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("migrated openai request");
        assert_eq!(migrated_request, json!({"constant": 1}));
        let moonshot_output: Vec<Value> = sqlx::query_scalar(
            "SELECT config FROM usage_mappings WHERE protocol_code = 'moonshot_chat' AND item_code = 'text_output'",
        )
        .fetch_all(&mut *connection)
        .await
        .expect("migrated moonshot text_output");
        assert_eq!(moonshot_output, vec![json!("usage.kimi_out")]);
        let custom_rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM usage_mappings WHERE protocol_code IS NOT NULL AND config = '\"usage.custom_only\"'::jsonb",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("custom rows");
        assert_eq!(custom_rows, 0);
        let alias_row: (Option<String>, Value) = sqlx::query_as(
            "SELECT protocol_code, config FROM usage_mappings WHERE alias_id IS NOT NULL AND item_code = 'text_input'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias row preserved");
        assert_eq!(alias_row.0, None);
        assert_eq!(alias_row.1, json!("usage.alias_input"));

        let before_rerun: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count before rerun");
        sqlx::raw_sql(&migration_0031_sql())
            .execute(&mut *connection)
            .await
            .expect("re-apply 0031 must be idempotent");
        let after_rerun: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count after rerun");
        assert_eq!(before_rerun, after_rerun);
        let migrated_input_after: Value = sqlx::query_scalar(
            "SELECT config FROM usage_mappings WHERE protocol_code = 'openai_chat' AND item_code = 'text_input'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("migrated openai text_input after rerun");
        assert_eq!(migrated_input_after, json!("usage.custom_input"));

        // 0031 种子全部 20 个协议模板；0036 才收口为 7 标准协议并重置矩阵。
        let protocol_codes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT protocol_code FROM usage_mappings WHERE protocol_code IS NOT NULL ORDER BY protocol_code",
        )
        .fetch_all(&mut *connection)
        .await
        .expect("protocol codes");
        assert_eq!(protocol_codes.len(), 20);
        let openai_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM usage_mappings WHERE protocol_code = 'openai_chat'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("openai template count");
        assert_eq!(openai_count, 9);

        let rows: Vec<(String, String, Value)> = sqlx::query_as(
            "SELECT protocol_code, item_code, config FROM usage_mappings WHERE protocol_code IS NOT NULL",
        )
        .fetch_all(&mut *connection)
        .await
        .expect("protocol rows");
        let mut db_map: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
        for (protocol, item, config) in rows {
            db_map.entry(protocol).or_default().insert(item, config);
        }
        let moonshot = db_map.get("moonshot_chat").expect("moonshot template");
        assert_eq!(moonshot.get("text_output"), Some(&json!("usage.kimi_out")));
        assert_eq!(
            moonshot.get("text_input"),
            Some(
                &json!({"sources":[{"paths":["usage.prompt_tokens","usage.input_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1},{"paths":["usage.prompt_tokens_details.cache_write_tokens"],"sign":-1}]})
            )
        );
        let openai = db_map.get("openai_chat").expect("openai template");
        assert_eq!(openai.get("text_input"), Some(&json!("usage.custom_input")));
        assert_eq!(openai.get("request"), Some(&json!({"constant": 1})));
        assert_eq!(
            openai.get("text_output"),
            Some(
                &json!({"sources":[{"paths":["usage.completion_tokens_details.text_tokens","usage.completion_tokens"],"sign":1},{"paths":["usage.completion_tokens_details.reasoning_tokens"],"sign":-1},{"paths":["usage.completion_tokens_details.audio_tokens"],"sign":-1}]})
            )
        );

        assert_comment(&mut connection, "usage_mappings", "protocol_code").await;
        assert_comment(&mut connection, "usage_mappings", "alias_id").await;
        let table_comment: Option<String> = sqlx::query_scalar(
            "SELECT obj_description('public.usage_mappings'::regclass, 'pg_class')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("table comment");
        assert!(table_comment.is_some_and(|value| value.contains("协议模板")));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn fresh_migrations_seed_protocol_templates_and_match_builtins() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-040 fresh migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("apply embedded migrations");
    mf_store::run_migrations(&pool)
        .await
        .expect("re-run embedded migrations is idempotent");
    let latest_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("latest version");
    assert_eq!(latest_version, 57);

    let rows: Vec<(String, String, Value)> = sqlx::query_as(
        "SELECT protocol_code, item_code, config FROM usage_mappings \
         WHERE protocol_code IS NOT NULL ORDER BY protocol_code, item_code",
    )
    .fetch_all(&pool)
    .await
    .expect("seeded protocol templates");
    let mut db_map: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    for (protocol, item, config) in rows {
        db_map.entry(protocol).or_default().insert(item, config);
    }
    let builtin = template_map(builtin_templates());
    assert_eq!(db_map, builtin);
    let alias_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM usage_mappings WHERE alias_id IS NOT NULL")
            .fetch_one(&pool)
            .await
            .expect("alias rows");
    assert_eq!(alias_rows, 0);
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

async fn setup_app(maintenance: &str, label: &str) -> (PgPool, AppState, String) {
    let (pool, db_name) = create_isolated_pool(maintenance, label).await;
    let isolated = with_database(maintenance, &db_name);
    let config = Config::from_lookup(|name| match name {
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

async fn issue_admin_token(pool: &PgPool, username: &str, role: &str) -> String {
    let admin_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (username, email, password_hash, display_name, role) \
         VALUES ($1, $2, $3, 'Test', $4) RETURNING id",
    )
    .bind(username)
    .bind(format!("{username}@example.local"))
    .bind(INSECURE_PASSWORD_HASH)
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

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .expect("count")
}

#[tokio::test]
async fn req040_http_route_targets_channels_mappings_preview_settings() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-040 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, state, db_name) = setup_app(&maintenance, "api").await;
    let app = build_app(state);
    let token = issue_admin_token(&pool, "admin040", "admin").await;
    let super_token = issue_admin_token(&pool, "super040", "super_admin").await;
    let provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name) VALUES ('openai', 'OpenAI') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("provider");
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('req040-model', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(&pool)
    .await
    .expect("alias");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(alias_id)
    .execute(&pool)
    .await
    .expect("req040 alias v1");

    // ---------- channels.protocol_base_urls ----------
    let (status, channel) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({"name": "c-default", "base_url": "https://api.default.test"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(channel["protocol_base_urls"], json!({}));
    let channel_id = channel["id"].as_str().expect("channel id").to_owned();

    let (status, deepseek) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/channels",
        &token,
        Some(json!({
            "name": "c-deepseek",
            "base_url": "https://api.deepseek.com",
            "protocol_base_urls": {
                "anthropic_messages": "https://api.deepseek.com/anthropic",
                "openai_chat": "https://api.deepseek.com"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        deepseek["protocol_base_urls"],
        json!({
            "anthropic_messages": "https://api.deepseek.com/anthropic",
            "openai_chat": "https://api.deepseek.com"
        })
    );
    let deepseek_id = deepseek["id"].as_str().expect("deepseek id").to_owned();
    assert_eq!(deepseek["base_url"], "https://api.deepseek.com");

    for invalid in [
        json!({"name": "bad-key", "base_url": "https://x.test", "protocol_base_urls": {"unknown_protocol": "https://x.test"}}),
        json!({"name": "bad-url", "base_url": "https://x.test", "protocol_base_urls": {"openai_chat": "ftp://x.test"}}),
        json!({"name": "bad-type", "base_url": "https://x.test", "protocol_base_urls": []}),
        json!({"name": "bad-value", "base_url": "https://x.test", "protocol_base_urls": {"openai_chat": 1}}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/channels",
            &token,
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    let (status, patched_channel) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &token,
        Some(json!({"protocol_base_urls": {"openai_chat": "https://api.override.test/v1"}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        patched_channel["protocol_base_urls"],
        json!({"openai_chat": "https://api.override.test/v1"})
    );
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &token,
        Some(json!({"protocol_base_urls": {"bogus": "https://api.override.test"}})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, cleared) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/channels/{channel_id}"),
        &token,
        Some(json!({"protocol_base_urls": {}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["protocol_base_urls"], json!({}));

    let (status, channels) =
        send_json(&app, Method::GET, "/api/admin/v1/channels", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    let listed = channels["items"]
        .as_array()
        .expect("channel items")
        .iter()
        .find(|item| item["id"] == deepseek_id)
        .expect("deepseek channel listed");
    assert_eq!(
        listed["protocol_base_urls"],
        json!({
            "anthropic_messages": "https://api.deepseek.com/anthropic",
            "openai_chat": "https://api.deepseek.com"
        })
    );
    let channel_audit_with_protocols: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action IN ('channel_created','channel_updated') AND detail ? 'protocol_base_urls'",
    )
    .fetch_one(&pool)
    .await
    .expect("channel audit");
    assert!(channel_audit_with_protocols >= 2);

    // ---------- route_targets.protocols ----------
    let targets_base = format!("/api/admin/v1/models/{alias_id}/targets");
    let (status, default_target) = send_json(
        &app,
        Method::POST,
        &targets_base,
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "target-default"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(default_target["protocols"], json!(["openai_chat"]));

    let (status, multi_target) = send_json(
        &app,
        Method::POST,
        &targets_base,
        &token,
        Some(json!({
            "channel_id": channel_id,
            "upstream_model": "target-multi",
            "protocols": ["anthropic_messages", "openai_chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        multi_target["protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );
    let multi_id = multi_target["id"]
        .as_str()
        .expect("multi target id")
        .to_owned();

    let (status, second_protocol_target) = send_json(
        &app,
        Method::POST,
        &targets_base,
        &token,
        Some(json!({
            "channel_id": channel_id,
            "upstream_model": "target-ark",
            "protocols": ["ark_images"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(second_protocol_target["protocols"], json!(["ark_images"]));

    for protocols in [json!([]), json!(["bogus"]), json!(["openai_chat", "bogus"])] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            &targets_base,
            &token,
            Some(json!({
                "channel_id": channel_id,
                "upstream_model": format!("invalid-{}", Uuid::new_v4().simple()),
                "protocols": protocols
            })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    let (status, targets) = send_json(&app, Method::GET, &targets_base, &token, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(targets["items"].as_array().expect("targets").len(), 3);
    assert!(targets["items"]
        .as_array()
        .expect("targets")
        .iter()
        .all(|item| item["protocols"].is_array()));

    let (status, patched_target) = send_json(
        &app,
        Method::PATCH,
        &format!("{targets_base}/{multi_id}"),
        &token,
        Some(json!({"protocols": ["deepseek_chat", "openai_chat"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        patched_target["protocols"],
        json!(["deepseek_chat", "openai_chat"])
    );
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("{targets_base}/{multi_id}"),
        &token,
        Some(json!({"protocols": []})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let route_audit_with_protocols: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action IN ('route_target_created','route_target_updated') AND detail ? 'protocols'",
    )
    .fetch_one(&pool)
    .await
    .expect("route target audit");
    assert!(route_audit_with_protocols >= 4);

    // ---------- usage_mappings protocol/alias scope + templates/apply ----------
    let (status, templates) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/usage-mappings/templates",
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let protocols = templates["protocols"].as_array().expect("protocols");
    assert_eq!(protocols.len(), 7);
    let openai_template = protocols
        .iter()
        .find(|item| item["protocol_code"] == "openai_chat")
        .expect("openai_chat template");
    assert_eq!(
        openai_template["items"].as_array().expect("items").len(),
        10
    );
    assert_eq!(openai_template["label"], "OpenAI Chat");
    assert!(templates.get("templates").is_none());

    let (status, created_mapping) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings",
        &super_token,
        Some(json!({
            "protocol_code": "openai_chat",
            "item_code": "video_output_tokens",
            "config": {"constant": 1}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created_mapping["protocol_code"], "openai_chat");
    assert_eq!(created_mapping["alias_id"], Value::Null);
    let mapping_id = created_mapping["id"]
        .as_str()
        .expect("mapping id")
        .to_owned();
    let (status, updated_mapping) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings",
        &super_token,
        Some(json!({
            "protocol_code": "openai_chat",
            "item_code": "video_output_tokens",
            "config": "request.flag",
            "status": "active"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_mapping["id"], mapping_id);

    let (status, alias_mapping) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings",
        &super_token,
        Some(json!({
            "alias_id": alias_id,
            "item_code": "text_input",
            "config": "usage.prompt_tokens"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(alias_mapping["alias_id"], alias_id.to_string());
    assert_eq!(alias_mapping["protocol_code"], Value::Null);
    assert_eq!(alias_mapping["alias_name"], "req040-model");
    let alias_mapping_id = alias_mapping["id"]
        .as_str()
        .expect("alias mapping id")
        .to_owned();

    for invalid in [
        json!({"protocol_code": "openai_chat", "alias_id": alias_id, "item_code": "text_input", "config": "usage.x"}),
        json!({"item_code": "text_input", "config": "usage.x"}),
        json!({"provider_id": provider_id, "item_code": "text_input", "config": "usage.x"}),
        json!({"protocol_code": "unknown_protocol", "item_code": "text_input", "config": "usage.x"}),
        json!({"protocol_code": "deepseek_chat", "item_code": "text_input", "config": "usage.x"}),
        json!({"protocol_code": "", "item_code": "text_input", "config": "usage.x"}),
        json!({"protocol_code": "openai_chat", "item_code": "text_input", "config": {"sources": []}}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/usage-mappings",
            &super_token,
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    let (status, protocol_list) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/usage-mappings?protocol_code=openai_chat&page_size=100",
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(protocol_list["total"], 11);
    assert!(protocol_list["items"]
        .as_array()
        .expect("protocol mappings")
        .iter()
        .all(|item| item["protocol_code"] == "openai_chat"));
    let (status, alias_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/usage-mappings?alias_id={alias_id}"),
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(alias_list["total"], 1);
    assert_eq!(alias_list["items"][0]["protocol_code"], Value::Null);
    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/usage-mappings?protocol_code=unknown_protocol",
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, patched_mapping) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/usage-mappings/{mapping_id}"),
        &super_token,
        Some(json!({"config": {"constant": 2}, "status": "disabled"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched_mapping["status"], "disabled");
    assert_eq!(patched_mapping["config"], json!({"constant": 2}));

    let (status, applied_protocol) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings/apply-template",
        &super_token,
        Some(json!({"protocol_code": "openai_chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied_protocol["applied"], 10);
    assert_eq!(applied_protocol["protocol_code"], "openai_chat");
    let (status, applied_again) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings/apply-template",
        &super_token,
        Some(json!({"protocol_code": "openai_chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied_again["applied"], 10);

    let (status, applied_alias) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings/apply-template",
        &super_token,
        Some(json!({"alias_id": alias_id, "protocol_code": "deepseek_chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied_alias["applied"], 10);
    assert_eq!(applied_alias["protocol_code"], "openai_chat");
    let (status, applied_alias_again) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings/apply-template",
        &super_token,
        Some(json!({"alias_id": alias_id, "protocol_code": "deepseek_chat"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied_alias_again["applied"], 10);
    let (status, alias_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/usage-mappings?alias_id={alias_id}"),
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(alias_list["total"], 10);

    for invalid in [
        json!({}),
        json!({"protocol_code": "unknown_protocol"}),
        json!({"alias_id": Uuid::new_v4(), "protocol_code": "openai_chat"}),
        json!({"provider_code": "openai"}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/usage-mappings/apply-template",
            &super_token,
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/usage-mappings/{alias_mapping_id}"),
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/usage-mappings/{alias_mapping_id}"),
        &super_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mapping_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action IN ('usage_mapping.upsert','usage_mapping.apply_template','usage_mapping.delete')",
    )
    .fetch_one(&pool)
    .await
    .expect("mapping audit");
    assert!(mapping_audit >= 8);

    // ---------- billing preview protocol resolution ----------
    let preview_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('preview-multi', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(&pool)
    .await
    .expect("preview alias");
    let preview_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(preview_alias)
    .fetch_one(&pool)
    .await
    .expect("preview version");
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model, priority, protocols) \
         VALUES ($1, $3, $2, 'preview-claude', 10, ARRAY['anthropic_messages']::text[]), \
                ($1, $3, $2, 'preview-openai', 20, ARRAY['openai_chat']::text[])",
    )
    .bind(preview_alias)
    .bind(Uuid::parse_str(&channel_id).expect("channel uuid"))
    .bind(preview_version)
    .execute(&pool)
    .await
    .expect("preview routes");
    let preview_price: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'CNY') RETURNING id",
    )
    .bind(preview_alias)
    .bind(preview_version)
    .fetch_one(&pool)
    .await
    .expect("preview price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) VALUES \
         ($1, 'text_input', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb), \
         ($1, 'text_output', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb)",
    )
    .bind(preview_price)
    .execute(&pool)
    .await
    .expect("preview price items");

    let preview_no_route: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('preview-no-route', $1, 'OpenAI') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(&pool)
    .await
    .expect("preview no route alias");
    let preview_no_route_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(preview_no_route)
    .fetch_one(&pool)
    .await
    .expect("preview no route version");
    let no_route_price: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'CNY') RETURNING id",
    )
    .bind(preview_no_route)
    .bind(preview_no_route_version)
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

    let before_preview = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    let multi_usage = json!({
        "input_tokens": 1000,
        "output_tokens": 500,
        "prompt_tokens": 800,
        "completion_tokens": 300
    });
    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({"alias_id": preview_alias, "usage": multi_usage})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["protocol"], "anthropic_messages");
    let lines = payload["charge"]["lines"].as_array().expect("lines");
    let line = |item_code: &str| {
        lines
            .iter()
            .find(|line| line["item_code"] == item_code)
            .unwrap_or_else(|| panic!("missing line {item_code}"))
    };
    assert_eq!(line("text_input")["qty_micro"], 1_000_000_000i64);
    assert_eq!(line("text_output")["qty_micro"], 500_000_000i64);

    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({
            "alias_id": preview_alias,
            "protocol": "openai_chat",
            "usage": multi_usage
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["protocol"], "openai_chat");
    let lines = payload["charge"]["lines"].as_array().expect("lines");
    let line = |item_code: &str| {
        lines
            .iter()
            .find(|line| line["item_code"] == item_code)
            .unwrap_or_else(|| panic!("missing line {item_code}"))
    };
    assert_eq!(line("text_input")["qty_micro"], 800_000_000i64);
    assert_eq!(line("text_output")["qty_micro"], 300_000_000i64);
    let after_protocol_previews = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    assert_eq!(
        before_preview, after_protocol_previews,
        "preview must not write rows"
    );

    // alias 覆盖优先于协议模板。
    sqlx::query(
        "INSERT INTO usage_mappings (alias_id, item_code, config) \
         VALUES ($1, 'text_output', '{\"constant\": 7}'::jsonb)",
    )
    .bind(preview_alias)
    .execute(&pool)
    .await
    .expect("preview alias override");
    let before_preview = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({
            "alias_id": preview_alias,
            "protocol": "openai_chat",
            "usage": multi_usage
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["protocol"], "openai_chat");
    let lines = payload["charge"]["lines"].as_array().expect("lines");
    assert_eq!(
        lines
            .iter()
            .find(|line| line["item_code"] == "text_output")
            .expect("text_output")["qty_micro"],
        7_000_000i64
    );

    // 无路由默认 openai_chat。
    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({
            "alias_id": preview_no_route,
            "usage": {"prompt_tokens": 400, "completion_tokens": 100}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["protocol"], "openai_chat");
    let lines = payload["charge"]["lines"].as_array().expect("lines");
    assert_eq!(
        lines
            .iter()
            .find(|line| line["item_code"] == "text_input")
            .expect("text_input")["qty_micro"],
        400_000_000i64
    );

    for invalid in [
        json!({"alias_id": preview_alias, "usage": {}, "protocol": "unknown_protocol"}),
        json!({"alias_id": preview_alias, "usage": {}, "protocol": ""}),
        json!({"alias_id": preview_alias, "usage": {}, "provider_id": provider_id}),
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/billing/preview",
            &token,
            Some(invalid),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let after_preview = (
        count(&pool, "usage_requests").await,
        count(&pool, "audit_logs").await,
        count(&pool, "config_revisions").await,
        count(&pool, "fx_rates").await,
    );
    assert_eq!(before_preview, after_preview, "preview must not write rows");

    // ---------- settings default FX provider URL ----------
    let default_fx_url = "https://open.er-api.com/v6/latest/USD";
    let (status, settings) =
        send_json(&app, Method::GET, "/api/admin/v1/settings", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    let fx_item = settings["items"]
        .as_array()
        .expect("settings items")
        .iter()
        .find(|item| item["key"] == "fx_provider_url")
        .expect("fx_provider_url item");
    assert_eq!(fx_item["value"], default_fx_url);
    assert_eq!(fx_item["default_value"], default_fx_url);
    assert!(fx_item["description"]
        .as_str()
        .expect("description")
        .contains(default_fx_url));

    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        "/api/admin/v1/settings",
        &super_token,
        Some(json!({"values": {"fx_provider_url": ""}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cleared = patched["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["key"] == "fx_provider_url")
        .expect("fx item");
    assert_eq!(cleared["value"], "");
    assert_eq!(cleared["default_value"], default_fx_url);
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        "/api/admin/v1/settings",
        &super_token,
        Some(json!({"values": {"fx_provider_url": default_fx_url}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let restored = patched["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["key"] == "fx_provider_url")
        .expect("fx item");
    assert_eq!(restored["value"], default_fx_url);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
