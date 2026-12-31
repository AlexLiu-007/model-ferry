//! REQ-045 后端集成测试：迁移 0033（模型能力字段/币种 CHECK/注释/幂等）、模型能力配置与审计、
//! 上架可见性（门户仅返回 active 且有路由目标）、路由目标全局列表（分页/过滤/排序/权限）、
//! 模型价格 alias_id 过滤与币种白名单。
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
    let db_name = format!("mf_req045_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0033_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0033_model_capabilities.sql"))
        .expect("read 0033")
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

async fn issue_portal_token(pool: &PgPool, slug: &str, email: &str) -> String {
    let tenant_id: Uuid =
        sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ($1, $2) RETURNING id")
            .bind(format!("REQ045 {slug}"))
            .bind(slug)
            .fetch_one(pool)
            .await
            .expect("tenant");
    issue_portal_token_for_role(pool, tenant_id, email, "owner")
        .await
        .0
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
    body: Value,
) -> (StatusCode, Value) {
    let mut payload = body;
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

async fn create_target(
    app: &axum::Router,
    token: &str,
    alias_id: &str,
    channel_id: &str,
    upstream_model: &str,
    extra: Value,
) -> Value {
    let mut payload = json!({"channel_id": channel_id, "upstream_model": upstream_model});
    if let (Some(target), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    let (status, body) = send_json(
        app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        token,
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body
}

#[tokio::test]
async fn req045_migration_fresh_upgrade_checks_comments_and_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-045 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let sql_0033 = migration_0033_sql();

    // 迁移目录版本连续 1..37（0034/0035/0036/0037 顺延，未改旧文件）。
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
    assert_eq!(versions, (1..=55).collect::<Vec<u32>>());

    // ---------- 场景 A：全新库 1..34 + 默认值/CHECK 拒绝矩阵/注释/幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 34).await;

        for (column, data_type, nullable) in [
            ("input_modalities", "_text", "NO"),
            ("output_modalities", "_text", "NO"),
            ("supports_structured_output", "bool", "NO"),
            ("supports_tools", "bool", "NO"),
            ("max_context_tokens", "int4", "YES"),
            ("max_output_tokens", "int4", "YES"),
        ] {
            let row: (String, String) = sqlx::query_as(
                "SELECT udt_name::text, is_nullable::text FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = 'model_aliases' AND column_name = $1",
            )
            .bind(column)
            .fetch_one(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("column {column}: {error}"));
            assert_eq!(row.0, data_type, "{column} type");
            assert_eq!(row.1, nullable, "{column} nullable");
            assert_column_comment(&mut connection, "model_aliases", column).await;
        }
        assert_column_comment(&mut connection, "model_prices", "currency").await;

        // 0033 将 0032 种子更新为仅高峰 2 条 ×2（无 off-peak），并更新描述。
        let seed_rules: Value = sqlx::query_scalar(
            "SELECT rules FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("seed rules");
        let rules = seed_rules.as_array().expect("seed rules array");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0]["key"], "peak-am");
        assert_eq!(
            rules[0]["when"],
            json!({"days": "mon-fri", "time": ["09:00-12:00"]})
        );
        assert_eq!(rules[0]["multiplier_bp"], 20000);
        assert_eq!(rules[1]["key"], "peak-pm");
        assert_eq!(
            rules[1]["when"],
            json!({"days": "mon-fri", "time": ["14:00-18:00"]})
        );
        assert_eq!(rules[1]["multiplier_bp"], 20000);
        assert!(rules.iter().all(|rule| rule["when"] != json!({})));
        let seed_description: String = sqlx::query_scalar(
            "SELECT description FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("seed description");
        assert_eq!(
            seed_description,
            "高峰 2 倍（工作日 09:00-12:00、14:00-18:00），其余时段按基础价（空闲价）1×"
        );
        let currency_default: Option<String> = sqlx::query_scalar(
            "SELECT column_default FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_prices' \
               AND column_name = 'currency'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("currency default");
        assert!(currency_default
            .as_deref()
            .is_some_and(|value| value.contains("CNY")));

        let marker: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('fresh-defaults') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("insert default alias");
        let defaults: (
            Vec<String>,
            Vec<String>,
            bool,
            bool,
            Option<i32>,
            Option<i32>,
        ) = sqlx::query_as(
            "SELECT input_modalities, output_modalities, supports_structured_output, \
                        supports_tools, max_context_tokens, max_output_tokens \
                 FROM model_aliases WHERE id = $1",
        )
        .bind(marker)
        .fetch_one(&mut *connection)
        .await
        .expect("default capability row");
        assert_eq!(
            defaults,
            (
                vec!["text".to_owned()],
                vec!["text".to_owned()],
                false,
                false,
                Some(1_000_000),
                Some(128_000)
            )
        );

        // CHECK 拒绝矩阵：非法模态/空数组/NULL 元素/非正 max/输出大于上下文/非白名单币种。
        let invalid_columns = [
            "input_modalities = '{}'::text[]",
            "input_modalities = ARRAY['text','pdf']::text[]",
            "input_modalities = ARRAY['text',NULL]::text[]",
            "output_modalities = '{}'::text[]",
            "output_modalities = ARRAY['image','unknown']::text[]",
            "max_context_tokens = 0",
            "max_context_tokens = -1",
            "max_output_tokens = 0",
            "max_context_tokens = 1000, max_output_tokens = 2000",
        ];
        for assignment in invalid_columns {
            let sql = format!("UPDATE model_aliases SET {assignment} WHERE id = $1");
            let result = sqlx::query(&sql)
                .bind(marker)
                .execute(&mut *connection)
                .await;
            assert!(result.is_err(), "expected CHECK reject: {assignment}");
        }
        sqlx::query(
            "UPDATE model_aliases SET input_modalities = ARRAY['image','text'], \
                output_modalities = ARRAY['text','audio','video'], \
                supports_structured_output = true, supports_tools = true, \
                max_context_tokens = 1000, max_output_tokens = 1000 \
             WHERE id = $1",
        )
        .bind(marker)
        .execute(&mut *connection)
        .await
        .expect("valid capability update");

        let price_alias: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('fresh-price') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("price alias");
        let price_alias_version: Uuid = sqlx::query_scalar(
            "INSERT INTO model_versions (alias_id, version, status, activated_at) \
             VALUES ($1, 'v1', 'active', now()) RETURNING id",
        )
        .bind(price_alias)
        .fetch_one(&mut *connection)
        .await
        .expect("price alias version");
        for currency in ["EUR", "JPY", "usd", ""] {
            let result = sqlx::query(
                "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, $3)",
            )
            .bind(price_alias)
            .bind(price_alias_version)
            .bind(currency)
            .execute(&mut *connection)
            .await;
            assert!(
                result.is_err(),
                "expected currency CHECK reject: {currency}"
            );
        }
        for currency in ["CNY", "USD"] {
            sqlx::query(
                "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, $3) \
                 ON CONFLICT (version_id) DO UPDATE SET currency = EXCLUDED.currency",
            )
            .bind(price_alias)
            .bind(price_alias_version)
            .bind(currency)
            .execute(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("valid currency {currency}: {error}"));
        }

        // 触发器保留：能力字段更新触发 config_revisions。
        let revisions_before: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_aliases'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("revisions before");
        sqlx::query("UPDATE model_aliases SET supports_tools = false WHERE id = $1")
            .bind(marker)
            .execute(&mut *connection)
            .await
            .expect("capability touch");
        let revisions_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_aliases'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("revisions after");
        assert_eq!(revisions_after, revisions_before + 1);

        // 重跑 0033 幂等（种子 UPDATE 命中条件不重复写配置版本）。
        let schedule_revisions_before: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'billing_schedules'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("schedule revisions before");
        sqlx::raw_sql(&sql_0033)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0033 is idempotent");
        let schedule_revisions_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'billing_schedules'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("schedule revisions after");
        assert_eq!(schedule_revisions_after, schedule_revisions_before);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：1..32 既有数据 → 0033 升级默认值与数据保留 + 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 32).await;
        sqlx::raw_sql(
            r#"
            WITH p AS (
                INSERT INTO providers (code, name) VALUES ('legacy-p', 'Legacy Provider') RETURNING id
            ), a AS (
                INSERT INTO model_aliases (name, provider_id, owned_by)
                SELECT 'legacy-model', id, 'Legacy Provider' FROM p RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency)
            SELECT id, 'CNY' FROM a;
            INSERT INTO model_aliases (name) VALUES ('legacy-default');
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed pre-0033 data");
        sqlx::raw_sql(&sql_0033)
            .execute(&mut *connection)
            .await
            .expect("apply 0033 upgrade");
        sqlx::raw_sql(&sql_0033)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0033 upgrade is idempotent");
        let sql_0034 = std::fs::read_to_string(migrations_dir().join("0034_model_versions.sql"))
            .expect("read 0034");
        sqlx::raw_sql(&sql_0034)
            .execute(&mut *connection)
            .await
            .expect("apply 0034 upgrade");
        sqlx::raw_sql(&sql_0034)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0034 upgrade is idempotent");

        #[derive(sqlx::FromRow)]
        struct LegacyAliasRow {
            input_modalities: Vec<String>,
            output_modalities: Vec<String>,
            supports_structured_output: bool,
            supports_tools: bool,
            max_context_tokens: Option<i32>,
            max_output_tokens: Option<i32>,
            owned_by: String,
        }
        let legacy: LegacyAliasRow = sqlx::query_as(
            "SELECT a.input_modalities, a.output_modalities, a.supports_structured_output, \
                    a.supports_tools, a.max_context_tokens, a.max_output_tokens, a.owned_by \
             FROM model_aliases a WHERE a.name = 'legacy-model'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy alias");
        assert_eq!(legacy.input_modalities, vec!["text".to_owned()]);
        assert_eq!(legacy.output_modalities, vec!["text".to_owned()]);
        assert!(!legacy.supports_structured_output);
        assert!(!legacy.supports_tools);
        assert_eq!(legacy.max_context_tokens, Some(1_000_000));
        assert_eq!(legacy.max_output_tokens, Some(128_000));
        assert_eq!(legacy.owned_by, "Legacy Provider");
        let legacy_versions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM model_versions WHERE alias_id = \
             (SELECT id FROM model_aliases WHERE name = 'legacy-model') AND status = 'active'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy versions");
        assert_eq!(legacy_versions, 1);
        let currency: String = sqlx::query_scalar(
            "SELECT p.currency FROM model_prices p JOIN model_aliases a ON a.id = p.alias_id \
             WHERE a.name = 'legacy-model'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy price");
        assert_eq!(currency, "CNY");

        let trigger_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_trigger WHERE tgrelid = 'public.model_aliases'::regclass \
             AND tgname = 'trg_model_aliases_config_revision' AND NOT tgisinternal",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("trigger");
        assert_eq!(trigger_count, 1);

        let seed_rules: Value = sqlx::query_scalar(
            "SELECT rules FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("upgrade seed rules");
        let rules = seed_rules.as_array().expect("upgrade seed rules array");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0]["key"], "peak-am");
        assert_eq!(rules[1]["key"], "peak-pm");
        assert!(rules
            .iter()
            .all(|rule| rule["key"] != "off-peak" && rule["multiplier_bp"] == 20000));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 C：1..32 含非 CNY/USD 历史价格行 → 0033 明确报错 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "badcurrency").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 32).await;
        sqlx::raw_sql(
            r#"
            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('legacy-eur') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency) SELECT id, 'EUR' FROM a;
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed legacy EUR price");
        let error = sqlx::raw_sql(&sql_0033)
            .execute(&mut *connection)
            .await
            .expect_err("0033 must reject non CNY/USD legacy currency");
        let message = error.to_string();
        assert!(
            message.contains("CNY/USD") && message.contains("EUR"),
            "expected explicit currency migration error, got: {message}"
        );
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req045_model_capabilities_create_update_validation_and_audit() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-045 capability API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin045cap", "admin").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;

    // 完整能力创建
    let (status, full) = create_model(
        &app,
        &token,
        &provider_id,
        json!({
            "name": "cap-full",
            "input_modalities": ["text", "image"],
            "output_modalities": ["text"],
            "supports_structured_output": true,
            "supports_tools": true,
            "max_context_tokens": 128000,
            "max_output_tokens": 8192
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(full["input_modalities"], json!(["text", "image"]));
    assert_eq!(full["output_modalities"], json!(["text"]));
    assert_eq!(full["supports_structured_output"], true);
    assert_eq!(full["supports_tools"], true);
    assert_eq!(full["max_context_tokens"], 128000);
    assert_eq!(full["max_output_tokens"], 8192);
    assert_eq!(full["is_listed"], false);
    assert_eq!(full["target_count"], 0);
    let full_id = full["id"].as_str().expect("full id").to_owned();

    // 缺省创建 → 默认能力值
    let (status, defaults) =
        create_model(&app, &token, &provider_id, json!({"name": "cap-default"})).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(defaults["input_modalities"], json!(["text"]));
    assert_eq!(defaults["output_modalities"], json!(["text"]));
    assert_eq!(defaults["supports_structured_output"], false);
    assert_eq!(defaults["supports_tools"], false);
    assert_eq!(defaults["max_context_tokens"], 1_000_000);
    assert_eq!(defaults["max_output_tokens"], 128_000);
    assert_eq!(defaults["is_listed"], false);
    let defaults_id = defaults["id"].as_str().expect("defaults id").to_owned();

    // 合法模态保持输入顺序（不再静默去重）
    let (status, ordered) = create_model(
        &app,
        &token,
        &provider_id,
        json!({
            "name": "cap-order",
            "input_modalities": ["image", "text", "audio"],
            "output_modalities": ["video", "text"]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        ordered["input_modalities"],
        json!(["image", "text", "audio"])
    );
    assert_eq!(ordered["output_modalities"], json!(["video", "text"]));

    // 非法创建矩阵 → 400 invalid_request（含重复模态）
    let invalid_payloads = [
        json!({"name": "bad-empty-in", "input_modalities": []}),
        json!({"name": "bad-empty-out", "output_modalities": []}),
        json!({"name": "bad-unknown", "input_modalities": ["pdf"]}),
        json!({"name": "bad-null", "input_modalities": ["text", null]}),
        json!({"name": "bad-empty-str", "output_modalities": [""]}),
        json!({"name": "bad-dup-in", "input_modalities": ["image", "text", "image"]}),
        json!({"name": "bad-dup-out", "output_modalities": ["video", "video"]}),
        json!({"name": "bad-ctx-zero", "max_context_tokens": 0}),
        json!({"name": "bad-ctx-neg", "max_context_tokens": -5}),
        json!({"name": "bad-ctx-big", "max_context_tokens": 10_000_001}),
        json!({"name": "bad-out-zero", "max_output_tokens": 0}),
        json!({"name": "bad-out-gt", "max_context_tokens": 1000, "max_output_tokens": 1001}),
    ];
    for payload in invalid_payloads {
        let (status, body) = create_model(&app, &token, &provider_id, payload).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    // PATCH 部分更新 + 显式 null 清空
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"supports_tools": false, "input_modalities": ["audio", "text"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["supports_tools"], false);
    assert_eq!(patched["supports_structured_output"], true);
    assert_eq!(patched["input_modalities"], json!(["audio", "text"]));
    assert_eq!(patched["output_modalities"], json!(["text"]));
    assert_eq!(patched["max_context_tokens"], 128000);
    assert_eq!(patched["max_output_tokens"], 8192);

    // PATCH 仅调小 context 至小于保留的 output=8192 → 400
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"max_context_tokens": 4096})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // PATCH 仅显式 null 清空 max_context_tokens：允许（output 单独保留）
    let (status, context_cleared) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"max_context_tokens": null})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(context_cleared["max_context_tokens"], Value::Null);
    assert_eq!(context_cleared["max_output_tokens"], 8192);

    // PATCH 补回 context 且不小于 output → 生效
    let (status, context_restored) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"max_context_tokens": 16384})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(context_restored["max_context_tokens"], 16384);
    assert_eq!(context_restored["max_output_tokens"], 8192);

    // 同时清空两个 max → 生效
    let (status, cleared) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"max_context_tokens": null, "max_output_tokens": null})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["max_context_tokens"], Value::Null);
    assert_eq!(cleared["max_output_tokens"], Value::Null);

    // 重新设置成对 max 与其余能力
    let (status, set_again) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({
            "supports_structured_output": false,
            "supports_tools": true,
            "max_context_tokens": 4096,
            "max_output_tokens": 2048
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(set_again["supports_structured_output"], false);
    assert_eq!(set_again["supports_tools"], true);
    assert_eq!(set_again["max_context_tokens"], 4096);
    assert_eq!(set_again["max_output_tokens"], 2048);

    // 空 PATCH、未知字段、非法 PATCH
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        Some(json!({"unknown_capability": true})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for payload in [
        json!({"input_modalities": []}),
        json!({"output_modalities": ["pdf"]}),
        json!({"input_modalities": ["text", "text"]}),
        json!({"output_modalities": ["text", "image", "image"]}),
        json!({"max_context_tokens": 0}),
        json!({"max_output_tokens": 10_000_001}),
        json!({"supports_tools": null}),
    ] {
        let (status, _) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/admin/v1/models/{full_id}"),
            &token,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    // 详情/列表包含能力字段与 is_listed
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{full_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["max_context_tokens"], 4096);
    assert_eq!(detail["max_output_tokens"], 2048);
    let (status, listed) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=cap-",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["total"], 3);
    for item in listed["items"].as_array().expect("items") {
        assert!(item.get("input_modalities").is_some());
        assert!(item.get("output_modalities").is_some());
        assert!(item.get("supports_structured_output").is_some());
        assert!(item.get("supports_tools").is_some());
        assert!(item.get("max_context_tokens").is_some());
        assert!(item.get("max_output_tokens").is_some());
        assert_eq!(item["is_listed"], false);
    }

    // 审计 payload 含能力字段；变更记录 changed_fields
    let created_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_created' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&defaults_id)
    .fetch_one(&pool)
    .await
    .expect("created audit");
    for key in [
        "input_modalities",
        "output_modalities",
        "supports_structured_output",
        "supports_tools",
        "max_context_tokens",
        "max_output_tokens",
    ] {
        assert!(created_detail.get(key).is_some(), "missing audit key {key}");
    }
    let updated_details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_updated' AND target_id = $1",
    )
    .bind(&full_id)
    .fetch_all(&pool)
    .await
    .expect("updated audits");
    assert!(!updated_details.is_empty());
    for updated_detail in &updated_details {
        for key in [
            "input_modalities",
            "output_modalities",
            "supports_structured_output",
            "supports_tools",
            "max_context_tokens",
            "max_output_tokens",
            "changed_fields",
        ] {
            assert!(updated_detail.get(key).is_some(), "missing audit key {key}");
        }
    }
    assert!(updated_details.iter().any(|detail| {
        let changed = detail["changed_fields"].as_array().expect("changed fields");
        ["supports_tools", "max_context_tokens", "max_output_tokens"]
            .iter()
            .all(|key| changed.iter().any(|item| item == key))
    }));

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req045_route_targets_global_list_and_portal_visibility() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-045 route-target/portal test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let admin_token = issue_admin_token(&pool, "admin045", "admin").await;
    let portal_token =
        issue_portal_token(&pool, "req045-visibility", "owner045@example.local").await;
    let provider_id = create_provider(&app, &admin_token, "openai", "OpenAI").await;
    let channel_a = create_channel(
        &app,
        &admin_token,
        "Channel Alpha",
        "https://alpha.example.test",
    )
    .await;
    let channel_b = create_channel(
        &app,
        &admin_token,
        "Channel Beta",
        "https://beta.example.test",
    )
    .await;

    // 模型 A（active 无路由）、B（active 有路由）、C（disabled 有路由）、D（active 有路由后删除）
    let (status, model_a) = create_model(
        &app,
        &admin_token,
        &provider_id,
        json!({
            "name": "portal-a",
            "input_modalities": ["text", "image"],
            "output_modalities": ["text"],
            "supports_structured_output": true,
            "supports_tools": true,
            "max_context_tokens": 128000,
            "max_output_tokens": 8192
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias_a = model_a["id"].as_str().expect("alias a").to_owned();
    let (status, model_b) = create_model(
        &app,
        &admin_token,
        &provider_id,
        json!({"name": "portal-b"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias_b = model_b["id"].as_str().expect("alias b").to_owned();
    let (status, model_c) = create_model(
        &app,
        &admin_token,
        &provider_id,
        json!({"name": "portal-c", "status": "disabled"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias_c = model_c["id"].as_str().expect("alias c").to_owned();
    let (status, model_d) = create_model(
        &app,
        &admin_token,
        &provider_id,
        json!({"name": "portal-d"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias_d = model_d["id"].as_str().expect("alias d").to_owned();

    // B/C/D 建路由目标；A 暂不建
    let target_b = create_target(
        &app,
        &admin_token,
        &alias_b,
        &channel_a,
        "upstream-b",
        json!({}),
    )
    .await;
    let target_b_id = target_b["id"].as_str().expect("target b").to_owned();
    let target_c = create_target(
        &app,
        &admin_token,
        &alias_c,
        &channel_a,
        "upstream-c",
        json!({}),
    )
    .await;
    let target_c_id = target_c["id"].as_str().expect("target c").to_owned();
    let target_d = create_target(
        &app,
        &admin_token,
        &alias_d,
        &channel_a,
        "upstream-d",
        json!({}),
    )
    .await;
    let target_d_id = target_d["id"].as_str().expect("target d").to_owned();

    // 门户可见性：仅 B（A 无路由、C disabled、D 稍后删）
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&portal_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let portal = body_json(response).await;
    let names: Vec<&str> = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, vec!["portal-b", "portal-d"]);
    assert_eq!(portal["items"][0]["owned_by"], "OpenAI");
    for key in [
        "input_modalities",
        "output_modalities",
        "supports_structured_output",
        "supports_tools",
        "max_context_tokens",
        "max_output_tokens",
    ] {
        assert!(
            portal["items"][0].get(key).is_some(),
            "portal item missing {key}"
        );
    }

    // 为 A 建路由 → 门户出现 A，能力字段完整
    let target_a = create_target(
        &app,
        &admin_token,
        &alias_a,
        &channel_a,
        "upstream-a",
        json!({}),
    )
    .await;
    let target_a_id = target_a["id"].as_str().expect("target a").to_owned();
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&portal_token),
        None,
    )
    .await;
    let portal = body_json(response).await;
    let names: Vec<&str> = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, vec!["portal-a", "portal-b", "portal-d"]);
    let portal_a = &portal["items"][0];
    assert_eq!(portal_a["input_modalities"], json!(["text", "image"]));
    assert_eq!(portal_a["output_modalities"], json!(["text"]));
    assert_eq!(portal_a["supports_structured_output"], true);
    assert_eq!(portal_a["supports_tools"], true);
    assert_eq!(portal_a["max_context_tokens"], 128000);
    assert_eq!(portal_a["max_output_tokens"], 8192);

    // 管理端 is_listed/target_count 与上架一致
    let (status, models) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=portal-",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let by_name = |name: &str| -> &Value {
        models["items"]
            .as_array()
            .expect("models")
            .iter()
            .find(|item| item["name"] == name)
            .unwrap_or_else(|| panic!("missing model {name}"))
    };
    assert_eq!(by_name("portal-a")["is_listed"], true);
    assert_eq!(by_name("portal-a")["target_count"], 1);
    assert_eq!(by_name("portal-b")["is_listed"], true);
    assert_eq!(by_name("portal-b")["target_count"], 1);
    assert_eq!(by_name("portal-c")["is_listed"], true);
    assert_eq!(by_name("portal-c")["target_count"], 1);
    assert_eq!(by_name("portal-d")["is_listed"], true);

    // 删除 A 全部路由目标 → 门户隐藏 A，管理端 is_listed=false/target_count=0
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/targets/{target_a_id}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&portal_token),
        None,
    )
    .await;
    let portal = body_json(response).await;
    let names: Vec<&str> = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, vec!["portal-b", "portal-d"]);
    let (status, model_a) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_a}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(model_a["is_listed"], false);
    assert_eq!(model_a["target_count"], 0);

    // ---------- 全局路由目标列表 ----------
    // 追加多条：排序 priority ASC, weight DESC, id ASC；keyword 覆盖模型/渠道/上游模型。
    let target_a2 = create_target(
        &app,
        &admin_token,
        &alias_a,
        &channel_b,
        "Upstream-MixedCase",
        json!({"priority": 50, "weight": 1, "protocols": ["anthropic_messages", "openai_chat"]}),
    )
    .await;
    let target_a3 = create_target(
        &app,
        &admin_token,
        &alias_a,
        &channel_a,
        "upstream-a-low",
        json!({"priority": 50, "weight": 9}),
    )
    .await;
    let target_a3_id = target_a3["id"].as_str().expect("target a3").to_owned();
    let target_a2_id = target_a2["id"].as_str().expect("target a2").to_owned();

    // 未登录 401
    let response = send(&app, Method::GET, "/api/admin/v1/route-targets", None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(body_json(response).await["error"]["code"], "unauthorized");

    // 普通 admin 可读；total=5（B/C/D/A2/A3，A 原路由已删除）
    let (status, all) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all["total"], 5);
    assert_eq!(all["page"], 1);
    assert_eq!(all["page_size"], 20);
    let items = all["items"].as_array().expect("global items");
    assert_eq!(items.len(), 5);
    // 排序：priority 50 的 A3(weight 9) 在 A2(weight 1) 前，之后 priority 100 按 weight DESC
    assert_eq!(items[0]["id"], target_a3_id);
    assert_eq!(items[0]["priority"], 50);
    assert_eq!(items[0]["weight"], 9);
    assert_eq!(items[1]["id"], target_a2_id);
    assert!(items[1].get("transform").is_none());
    assert!(items[1].get("capabilities").is_none());
    assert_eq!(
        items[1]["protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );
    assert_eq!(items[2]["priority"], 100);
    assert_eq!(items[3]["priority"], 100);
    assert_eq!(items[4]["priority"], 100);
    assert_eq!(items[2]["weight"], 1);
    assert_eq!(items[3]["weight"], 1);
    assert_eq!(items[4]["weight"], 1);
    // 同 priority/weight 时按 id ASC 稳定排序
    let tie_ids: Vec<&str> = items[2..5]
        .iter()
        .map(|item| item["id"].as_str().expect("tie id"))
        .collect();
    assert!(tie_ids[0] < tie_ids[1] && tie_ids[1] < tie_ids[2]);

    let expected_keys = [
        "id",
        "alias_id",
        "alias_name",
        "version_id",
        "version",
        "is_active_version",
        "channel_id",
        "channel_name",
        "channel_base_url",
        "upstream_model",
        "protocols",
        "normalize_targets",
        "priority",
        "weight",
        "created_at",
        "updated_at",
    ];
    let sample = items[0].as_object().expect("item object");
    assert_eq!(sample.len(), expected_keys.len());
    for key in expected_keys {
        assert!(sample.contains_key(key), "global item missing {key}");
    }
    assert_eq!(items[0]["alias_id"], alias_a);
    assert_eq!(items[0]["alias_name"], "portal-a");
    assert_eq!(items[0]["channel_id"], channel_a);
    assert_eq!(items[0]["channel_name"], "Channel Alpha");
    assert_eq!(items[0]["channel_base_url"], "https://alpha.example.test");
    assert_eq!(items[0]["upstream_model"], "upstream-a-low");
    assert_eq!(items[0]["protocols"], json!(["openai_chat"]));

    // 分页
    let (status, page1) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?page=1&page_size=2",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page1["total"], 5);
    assert_eq!(page1["page"], 1);
    assert_eq!(page1["page_size"], 2);
    assert_eq!(page1["items"].as_array().expect("page1").len(), 2);
    assert_eq!(page1["items"][0]["id"], target_a3_id);
    assert_eq!(page1["items"][1]["id"], target_a2_id);
    let (status, page3) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?page=3&page_size=2",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page3["items"].as_array().expect("page3").len(), 1);
    assert_eq!(page3["items"][0]["id"], items[4]["id"]);

    // alias_id / channel_id / keyword 过滤
    let (status, by_alias) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?alias_id={alias_a}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_alias["total"], 2);
    for item in by_alias["items"].as_array().expect("by alias") {
        assert_eq!(item["alias_id"], alias_a);
    }
    let (status, by_channel) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?channel_id={channel_b}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_channel["total"], 1);
    assert_eq!(by_channel["items"][0]["id"], target_a2_id);
    // keyword 匹配模型别名
    let (status, by_model) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?keyword=portal-b",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_model["total"], 1);
    assert_eq!(by_model["items"][0]["id"], target_b_id);
    // keyword 匹配渠道名（ILIKE 大小写不敏感）
    let (status, by_channel_name) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?keyword=channel%20beta",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_channel_name["total"], 1);
    assert_eq!(by_channel_name["items"][0]["id"], target_a2_id);
    // keyword 匹配上游模型（大小写不敏感）
    let (status, by_upstream) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/route-targets?keyword=upstream-mixedcase",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_upstream["total"], 1);
    assert_eq!(by_upstream["items"][0]["id"], target_a2_id);
    // 组合过滤 + 无匹配
    let (status, combined) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?alias_id={alias_a}&channel_id={channel_a}&keyword=upstream-a-low"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(combined["total"], 1);
    assert_eq!(combined["items"][0]["id"], target_a3_id);

    // 非法参数 400
    for query in [
        "alias_id=not-a-uuid",
        "channel_id=not-a-uuid",
        "page=0",
        "page=abc",
        "page_size=0",
        "page_size=101",
    ] {
        let (status, body) = send_json(
            &app,
            Method::GET,
            &format!("/api/admin/v1/route-targets?{query}"),
            &admin_token,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "query={query}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    // 既有嵌套 API 保持兼容
    let (status, nested) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_a}/targets"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nested["items"].as_array().expect("nested").len(), 2);
    // 嵌套接口分页内排序保持既有 priority ASC, created_at ASC, id ASC
    assert_eq!(nested["items"][0]["id"], target_a2_id);
    assert_eq!(nested["items"][1]["id"], target_a3_id);
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_a}/targets/{target_a2_id}"),
        &admin_token,
        Some(json!({"priority": 200})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // 更新后排序按 priority ASC：A2 移到末尾
    let (status, reordered) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/route-targets?alias_id={alias_a}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reordered["items"][0]["id"], target_a3_id);
    assert_eq!(reordered["items"][1]["id"], target_a2_id);
    assert_eq!(reordered["items"][1]["priority"], 200);

    // 清理：确认 portal 仍不包含 A（删除 A 剩余全部路由）
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/targets/{target_a3_id}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/models/{alias_a}/targets/{target_a2_id}"),
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&portal_token),
        None,
    )
    .await;
    let portal = body_json(response).await;
    assert!(portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .all(|item| item["name"] != "portal-a"));
    // 禁用模型 C 即使保留路由目标也不可见（portal 不含 C）
    assert!(portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .all(|item| item["name"] != "portal-c"));
    let _ = target_c_id;
    let _ = target_d_id;

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req045_prices_alias_filter_and_currency_whitelist() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-045 price API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin045price", "admin").await;
    let provider_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let (status, m1) = create_model(&app, &token, &provider_id, json!({"name": "price-one"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let alias1 = m1["id"].as_str().expect("alias1").to_owned();
    let (status, m2) = create_model(&app, &token, &provider_id, json!({"name": "price-two"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let alias2 = m2["id"].as_str().expect("alias2").to_owned();

    let item = json!([{"item_code": "text_input", "prices": {"default": 1000000}, "cost_prices": {"default": 0}}]);

    // CNY / USD 创建成功
    let (status, price1) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({"alias_id": alias1, "currency": "CNY", "items": item})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(price1["currency"], "CNY");
    let price1_id = price1["id"].as_str().expect("price1 id").to_owned();
    let (status, price2) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({"alias_id": alias2, "currency": "USD", "items": item})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(price2["currency"], "USD");
    let price2_id = price2["id"].as_str().expect("price2 id").to_owned();

    // 币种白名单：非法创建/更新 400 invalid_currency
    let (status, other_model) =
        create_model(&app, &token, &provider_id, json!({"name": "price-three"})).await;
    assert_eq!(status, StatusCode::CREATED);
    let alias3 = other_model["id"].as_str().expect("alias3").to_owned();
    for currency in ["EUR", "JPY", "usd", ""] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/models/prices",
            &token,
            Some(json!({"alias_id": alias3, "currency": currency, "items": item})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "currency={currency}");
        assert_eq!(body["error"]["code"], "invalid_currency");
    }
    for currency in ["EUR", "JPY", "usd", ""] {
        let (status, body) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/admin/v1/models/prices/{price1_id}"),
            &token,
            Some(json!({"currency": currency})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "currency={currency}");
        assert_eq!(body["error"]["code"], "invalid_currency");
    }
    // PATCH 切换 USD → CNY 成功
    let (status, switched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price2_id}"),
        &token,
        Some(json!({"currency": "CNY"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(switched["currency"], "CNY");

    // 列表 alias_id 过滤
    let (status, all) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models/prices",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all["total"], 2);
    let (status, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias1}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered["total"], 1);
    assert_eq!(filtered["items"][0]["id"], price1_id);
    assert_eq!(filtered["items"][0]["alias_id"], alias1);
    // 与 keyword 组合
    let (status, filtered_empty) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices?alias_id={alias1}&keyword=price-two"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered_empty["total"], 0);
    // 非法 alias_id / 分页 400
    for query in ["alias_id=not-a-uuid", "page=0", "page_size=101"] {
        let (status, body) = send_json(
            &app,
            Method::GET,
            &format!("/api/admin/v1/models/prices?{query}"),
            &token,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "query={query}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    // 无币种缺省为 CNY（与前端/README 一致）
    let (status, default_currency_model) = create_model(
        &app,
        &token,
        &provider_id,
        json!({"name": "price-default-currency"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias4 = default_currency_model["id"].as_str().expect("alias4");
    let (status, default_price) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        &token,
        Some(json!({"alias_id": alias4, "items": item})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(default_price["currency"], "CNY");

    // 价格明细被禁用币种 DB CHECK 拒绝之外的审计/数量保持稳定
    assert_eq!(count(&pool, "SELECT count(*) FROM model_prices").await, 3);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req045_member_created_key_cannot_be_assigned_and_exposes_creator_role() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-045 key assignment test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ045 keys', 'req045-keys') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant");
    let (owner_token, _owner_id) =
        issue_portal_token_for_role(&pool, tenant_id, "owner-key@example.local", "owner").await;
    let (member_token, member_id) =
        issue_portal_token_for_role(&pool, tenant_id, "member-key@example.local", "member").await;

    // 成员创建 Key → pending，owner 审批通过。
    let (status, member_key) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/keys",
        &member_token,
        Some(json!({"name": "member-key"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{member_key}");
    let member_key_id = member_key["id"].as_str().expect("member key id").to_owned();
    assert_eq!(member_key["approval_status"], "pending");
    let (status, approved) = send_json(
        &app,
        Method::POST,
        &format!("/api/portal/v1/keys/{member_key_id}/approve"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["approval_status"], "approved");
    assert_eq!(approved["created_by_role"], "member");

    // owner 创建 Key（可直接分配）。
    let (status, owner_key) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/keys",
        &owner_token,
        Some(json!({"name": "owner-key", "assigned_user_id": member_id})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{owner_key}");
    let owner_key_id = owner_key["id"].as_str().expect("owner key id").to_owned();
    assert_eq!(owner_key["assigned_user_id"], member_id.to_string());

    // 列表/详情返回 created_by_role。
    let (status, listed) =
        send_json(&app, Method::GET, "/api/portal/v1/keys", &owner_token, None).await;
    assert_eq!(status, StatusCode::OK);
    let items = listed["items"].as_array().expect("items");
    let member_row = items
        .iter()
        .find(|item| item["name"] == "member-key")
        .expect("member key row");
    assert_eq!(member_row["created_by_role"], "member");
    let owner_row = items
        .iter()
        .find(|item| item["name"] == "owner-key")
        .expect("owner key row");
    assert_eq!(owner_row["created_by_role"], "owner");
    assert_eq!(owner_row["assigned_user_id"], member_id.to_string());
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/keys/{member_key_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["key"]["created_by_role"], "member");

    // 成员创建的 Key：owner PATCH assigned_user_id（分配或取消分配）→ 403 key_assign_forbidden。
    for assigned in [json!(member_id), Value::Null] {
        let (status, body) = send_json(
            &app,
            Method::PATCH,
            &format!("/api/portal/v1/keys/{member_key_id}"),
            &owner_token,
            Some(json!({"assigned_user_id": assigned})),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "key_assign_forbidden");
        assert_eq!(body["error"]["message"], "成员创建的 Key 不支持分配");
    }

    // owner 创建的 Key：分配、取消分配均 200。
    let (status, assigned) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/portal/v1/keys/{owner_key_id}"),
        &owner_token,
        Some(json!({"assigned_user_id": member_id})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");
    assert_eq!(assigned["assigned_user_id"], member_id.to_string());
    assert_eq!(assigned["created_by_role"], "owner");
    let (status, unassigned) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/portal/v1/keys/{owner_key_id}"),
        &owner_token,
        Some(json!({"assigned_user_id": null})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unassigned}");
    assert_eq!(unassigned["assigned_user_id"], Value::Null);

    // 创建时成员不可分配保持 400，owner 可分配保持 201。
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/keys",
        &member_token,
        Some(json!({"name": "member-assign", "assigned_user_id": member_id})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "invalid_request");

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn tenant_tree_merges_tenants_and_users_with_search_and_filter() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping tenant tree test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let admin_token = issue_admin_token(&pool, "admin-tree", "admin").await;

    let acme_id: Uuid =
        sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ('Acme', 'acme') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("acme tenant");
    let beta_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug, status) VALUES ('Beta', 'beta', 'disabled') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("beta tenant");
    for (tenant_id, email, display_name, role) in [
        (acme_id, "owner@acme.test", "Acme Owner", "owner"),
        (acme_id, "member@acme.test", "Acme Member", "member"),
        (beta_id, "owner@beta.test", "Beta Owner", "owner"),
    ] {
        sqlx::query(
            "INSERT INTO users (tenant_id, email, display_name, role) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(tenant_id)
        .bind(email)
        .bind(display_name)
        .bind(role)
        .execute(&pool)
        .await
        .expect("insert user");
    }

    let (status, tree) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=20",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tree}");
    assert_eq!(tree["total"], 2);
    let items = tree["items"].as_array().expect("tree items");
    let acme = items
        .iter()
        .find(|item| item["slug"] == "acme")
        .expect("acme row");
    let acme_users = acme["users"].as_array().expect("acme users");
    assert_eq!(acme_users.len(), 2);
    assert_eq!(acme_users[0]["email"], "owner@acme.test");
    assert_eq!(acme_users[0]["role"], "owner");
    assert_eq!(acme_users[1]["email"], "member@acme.test");

    let (status, searched) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=20&keyword=member%40acme.test",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{searched}");
    assert_eq!(searched["total"], 1);
    assert_eq!(searched["items"][0]["slug"], "acme");
    assert_eq!(searched["items"][0]["users"].as_array().unwrap().len(), 2);

    let (status, disabled) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=20&status=disabled",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["total"], 1);
    assert_eq!(disabled["items"][0]["slug"], "beta");
    assert_eq!(disabled["items"][0]["users"].as_array().unwrap().len(), 1);

    let (status, invalid) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/tenants/tree?page=1&page_size=101",
        &admin_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
