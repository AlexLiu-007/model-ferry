//! REQ-041 后端集成测试：迁移 0041（model_aliases.entry_protocols 默认三入口协议/非空/白名单 CHECK/中文 COMMENT，
//! usage_requests 与 usage_request_items 新增 entry_protocol/protocol 快照列与索引，upgrade 1..40→41 与重跑×2 幂等）
//! 与模型 API 对外协议（create 默认三协议/显式子集保序/非法 400、PATCH 收窄/非法 400、
//! 列表/详情/门户/审计字段）。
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
    let db_name = format!("mf_req041_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0041_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0041_multi_protocol_entry.sql"))
        .expect("read 0041")
}

fn default_entry_protocols() -> Vec<String> {
    vec![
        "openai_chat".to_owned(),
        "openai_responses".to_owned(),
        "anthropic_messages".to_owned(),
        "gemini_generate_content".to_owned(),
    ]
}

fn legacy_entry_protocols() -> Vec<String> {
    vec![
        "openai_chat".to_owned(),
        "openai_responses".to_owned(),
        "anthropic_messages".to_owned(),
    ]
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
        "INSERT INTO tenants (name, slug) VALUES ('REQ041', 'req041') RETURNING id",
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
    let mut builder = Request::builder().method(method).uri(uri);
    builder = builder.header("authorization", format!("Bearer {token}"));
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

async fn send_portal(app: &axum::Router, uri: &str, token: &str) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let response = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("build request"))
        .await
        .expect("request response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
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

async fn entry_protocols_column(connection: &mut PgConnection) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT udt_name::text, is_nullable::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'model_aliases' \
           AND column_name = 'entry_protocols'",
    )
    .fetch_optional(&mut *connection)
    .await
    .expect("entry_protocols column")
}

#[tokio::test]
async fn req041_migration_fresh_upgrade_check_comments_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-041 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let sql_0041 = migration_0041_sql();

    // 迁移目录版本连续 1..41，0041 顺延且未改 0001~0040。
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

    // ---------- 场景 A：upgrade 1..40 → 41，既有别名/用量行获得默认值，重复执行幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 40).await;

        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name, owned_by) \
             VALUES ('legacy-model', 'Legacy') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy alias");
        let tenant_id: Uuid = sqlx::query_scalar(
            "INSERT INTO tenants (name, slug) VALUES ('Legacy', 'legacy') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy tenant");
        let item_code: String =
            sqlx::query_scalar("SELECT code FROM billing_items ORDER BY code ASC LIMIT 1")
                .fetch_one(&mut *connection)
                .await
                .expect("billing item");
        sqlx::query(
            "INSERT INTO usage_requests (request_id, tenant_id, status) \
             VALUES ('legacy-request', $1, 'success')",
        )
        .bind(tenant_id)
        .execute(&mut *connection)
        .await
        .expect("legacy request");
        sqlx::query(
            "INSERT INTO usage_request_items \
             (request_id, tenant_id, item_code, unit, per_units, pricing_currency) \
             VALUES ('legacy-request', $1, $2, 'token', 1000000, 'CNY')",
        )
        .bind(tenant_id)
        .bind(&item_code)
        .execute(&mut *connection)
        .await
        .expect("legacy request item");

        sqlx::raw_sql(&sql_0041)
            .execute(&mut *connection)
            .await
            .expect("apply 0041");
        sqlx::raw_sql(&sql_0041)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0041");

        // 0041 回填既有别名获得当时默认三协议；历史用量行默认空字符串。
        let legacy_protocols: Vec<String> =
            sqlx::query_scalar("SELECT entry_protocols FROM model_aliases WHERE id = $1")
                .bind(alias_id)
                .fetch_one(&mut *connection)
                .await
                .expect("legacy protocols");
        assert_eq!(legacy_protocols, legacy_entry_protocols());
        let (request_entry, request_protocol): (String, String) = sqlx::query_as(
            "SELECT entry_protocol, protocol FROM usage_requests WHERE request_id = 'legacy-request'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy request protocols");
        assert_eq!(request_entry, "");
        assert_eq!(request_protocol, "");
        let (item_entry, item_protocol): (String, String) = sqlx::query_as(
            "SELECT entry_protocol, protocol FROM usage_request_items \
             WHERE request_id = 'legacy-request'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("legacy item protocols");
        assert_eq!(item_entry, "");
        assert_eq!(item_protocol, "");

        // 新列支持写入显式协议快照。
        sqlx::query(
            "UPDATE usage_requests SET entry_protocol = 'openai_chat', protocol = 'anthropic_messages' \
             WHERE request_id = 'legacy-request'",
        )
        .execute(&mut *connection)
        .await
        .expect("update request protocols");
        let (entry, protocol): (String, String) = sqlx::query_as(
            "SELECT entry_protocol, protocol FROM usage_requests WHERE request_id = 'legacy-request'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("updated request protocols");
        assert_eq!(entry, "openai_chat");
        assert_eq!(protocol, "anthropic_messages");

        // CHECK 拒绝空数组、NULL 元素、未知协议；合法子集可写入。
        for (label, array_sql) in [
            ("empty", "ARRAY[]::text[]"),
            ("unknown", "ARRAY['openai_chat', 'openai_realtime']::text[]"),
            ("null-element", "ARRAY['openai_chat', NULL]::text[]"),
        ] {
            let statement = format!(
                "UPDATE model_aliases SET entry_protocols = {array_sql} WHERE id = '{alias_id}'"
            );
            let error = sqlx::raw_sql(&statement)
                .execute(&mut *connection)
                .await
                .expect_err(label);
            assert!(
                error
                    .to_string()
                    .contains("model_aliases_entry_protocols_check"),
                "{label}: {error}"
            );
        }
        sqlx::query(
            "UPDATE model_aliases SET entry_protocols = ARRAY['openai_responses', 'openai_chat']::text[] \
             WHERE id = $1",
        )
        .bind(alias_id)
        .execute(&mut *connection)
        .await
        .expect("valid subset update");

        // 列类型/非空/默认值。
        assert_eq!(
            entry_protocols_column(&mut connection).await,
            Some(("_text".to_owned(), "NO".to_owned()))
        );
        let column_default: Option<String> = sqlx::query_scalar(
            "SELECT column_default FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_aliases' \
               AND column_name = 'entry_protocols'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column default");
        let column_default = column_default.expect("entry_protocols default");
        for protocol in ["openai_chat", "openai_responses", "anthropic_messages"] {
            assert!(column_default.contains(protocol), "{column_default}");
        }

        // usage 新列类型/非空/默认空字符串。
        for table in ["usage_requests", "usage_request_items"] {
            for column in ["entry_protocol", "protocol"] {
                let row: (String, String, Option<String>) = sqlx::query_as(
                    "SELECT data_type::text, is_nullable::text, column_default \
                     FROM information_schema.columns \
                     WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2",
                )
                .bind(table)
                .bind(column)
                .fetch_one(&mut *connection)
                .await
                .unwrap_or_else(|error| panic!("{table}.{column}: {error}"));
                assert_eq!(row.0, "text", "{table}.{column}");
                assert_eq!(row.1, "NO", "{table}.{column}");
                assert_eq!(row.2.as_deref(), Some("''::text"), "{table}.{column}");
                assert_column_comment(&mut connection, table, column).await;
            }
        }

        // 索引存在。
        for index in [
            "usage_requests_protocol_created_idx",
            "usage_requests_entry_protocol_created_idx",
        ] {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_indexes \
                 WHERE schemaname = 'public' AND indexname = $1)",
            )
            .bind(index)
            .fetch_one(&mut *connection)
            .await
            .expect("index exists");
            assert!(exists, "missing index {index}");
        }

        // 中文 COMMENT。
        assert_column_comment(&mut connection, "model_aliases", "entry_protocols").await;
        let comment: String = sqlx::query_scalar(
            "SELECT col_description(c.oid, a.attnum) \
             FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid \
             WHERE c.oid = 'public.model_aliases'::regclass AND a.attname = 'entry_protocols'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("comment");
        assert!(comment.contains("入口协议"), "{comment}");

        // config_revisions 触发器：更新 entry_protocols 仍写入 model_aliases 配置版本。
        let revision_count_before: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_aliases' \
             AND row_id = $1",
        )
        .bind(alias_id.to_string())
        .fetch_one(&mut *connection)
        .await
        .expect("revision count before");
        sqlx::query(
            "UPDATE model_aliases SET entry_protocols = ARRAY['anthropic_messages']::text[] \
             WHERE id = $1",
        )
        .bind(alias_id)
        .execute(&mut *connection)
        .await
        .expect("trigger update");
        let revision_count_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'model_aliases' \
             AND row_id = $1",
        )
        .bind(alias_id.to_string())
        .fetch_one(&mut *connection)
        .await
        .expect("revision count after");
        assert_eq!(revision_count_after, revision_count_before + 1);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：全新库 1..41 两次幂等，新行默认三协议 ----------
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
    assert_eq!(latest_version, 55);
    let fresh_default: Option<String> = sqlx::query_scalar(
        "SELECT column_default FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'model_aliases' \
           AND column_name = 'entry_protocols'",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh column default");
    let fresh_default = fresh_default.expect("fresh entry_protocols default");
    for protocol in [
        "openai_chat",
        "openai_responses",
        "anthropic_messages",
        "gemini_generate_content",
    ] {
        assert!(fresh_default.contains(protocol), "{fresh_default}");
    }
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, owned_by) VALUES ('fresh-model', 'Fresh') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh alias");
    let protocols: Vec<String> =
        sqlx::query_scalar("SELECT entry_protocols FROM model_aliases WHERE id = $1")
            .bind(alias_id)
            .fetch_one(&pool)
            .await
            .expect("fresh protocols");
    assert_eq!(protocols, default_entry_protocols());

    // 0055 回填：旧三协议行追加 gemini_generate_content（保持原顺序），重复执行幂等。
    sqlx::query(
        "UPDATE model_aliases SET entry_protocols = ARRAY['openai_chat','openai_responses','anthropic_messages']::text[] WHERE id = $1",
    )
    .bind(alias_id)
    .execute(&pool)
    .await
    .expect("simulate legacy row");
    let sql_0055 =
        std::fs::read_to_string(migrations_dir().join("0055_gemini_entry_protocol_backfill.sql"))
            .expect("read 0055");
    for _ in 0..2 {
        sqlx::raw_sql(&sql_0055)
            .execute(&pool)
            .await
            .expect("apply 0055");
    }
    let backfilled: Vec<String> =
        sqlx::query_scalar("SELECT entry_protocols FROM model_aliases WHERE id = $1")
            .bind(alias_id)
            .fetch_one(&pool)
            .await
            .expect("backfilled protocols");
    assert_eq!(backfilled, default_entry_protocols());
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req041_model_entry_protocols_api_portal_and_audit() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-041 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin041").await;
    let provider_id: String = {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/providers",
            &token,
            Some(json!({"code": "openai", "name": "OpenAI"})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["id"].as_str().expect("provider id").to_owned()
    };
    let channel_id: String = {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/channels",
            &token,
            Some(json!({"name": "channel-a", "base_url": "https://a.example.test"})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["id"].as_str().expect("channel id").to_owned()
    };
    let create_model = |payload: Value| {
        let app = app.clone();
        let token = token.clone();
        let provider_id = provider_id.clone();
        async move {
            let mut payload = payload;
            payload["provider_id"] = json!(provider_id);
            send_json(
                &app,
                Method::POST,
                "/api/admin/v1/models",
                &token,
                Some(payload),
            )
            .await
        }
    };

    // create 缺省：默认三入口全开。
    let (status, created) = create_model(json!({"name": "Default-Entry-Protocols"})).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["entry_protocols"], json!(default_entry_protocols()));
    let alias_id = created["id"].as_str().expect("alias id").to_owned();

    // create 显式子集：原样保存（保持输入顺序）。
    let (status, subset_created) = create_model(json!({
        "name": "Subset-Entry-Protocols",
        "entry_protocols": ["anthropic_messages", "openai_chat"]
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{subset_created}");
    assert_eq!(
        subset_created["entry_protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );
    let subset_id = subset_created["id"].as_str().expect("subset id").to_owned();

    // create 非法：空数组/未知值/重复值/非数组 → 400 invalid_request。
    for (index, extra) in [
        json!({"entry_protocols": []}),
        json!({"entry_protocols": ["openai_realtime"]}),
        json!({"entry_protocols": ["openai_chat", "openai_chat"]}),
        json!({"entry_protocols": ["OPENAI_CHAT"]}),
        json!({"entry_protocols": "openai_chat"}),
    ]
    .iter()
    .enumerate()
    {
        let mut payload = json!({"name": format!("bad-entry-{index}")});
        for (key, value) in extra.as_object().expect("extra object") {
            payload[key] = value.clone();
        }
        let (status, body) = create_model(payload).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{extra}");
        assert_eq!(body["error"]["code"], "invalid_request", "{extra}");
    }

    // PATCH 收窄：仅保留 openai_chat。
    let (status, narrowed) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"entry_protocols": ["openai_chat"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{narrowed}");
    assert_eq!(narrowed["entry_protocols"], json!(["openai_chat"]));

    // PATCH 非法：空/未知/重复/null（含与其他合法字段同传）→ 400 且不更新任何字段。
    for payload in [
        json!({"entry_protocols": []}),
        json!({"entry_protocols": ["openai_realtime"]}),
        json!({"entry_protocols": ["openai_chat", "openai_chat"]}),
        json!({"entry_protocols": ["openai_chat", "anthropic_messages", "openai_chat"]}),
        json!({"entry_protocols": null}),
        json!({"entry_protocols": null, "description": "null-with-other"}),
        json!({"entry_protocols": "openai_chat"}),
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
        assert_eq!(body["error"]["code"], "invalid_request", "{payload}");
    }

    // 详情：收窄后的集合保持；未传 entry_protocols 的部分更新保持原值。
    let (status, unchanged) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["description"], "");
    assert_eq!(unchanged["entry_protocols"], json!(["openai_chat"]));
    let (status, description_only) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"description": "keeps-protocols"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{description_only}");
    assert_eq!(description_only["description"], "keeps-protocols");
    assert_eq!(description_only["entry_protocols"], json!(["openai_chat"]));

    // 列表：每一项都返回 entry_protocols。
    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=entry-protocols",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 2);
    for item in list["items"].as_array().expect("items") {
        assert!(item.get("entry_protocols").is_some(), "{item}");
    }
    let subset_item = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == subset_id.as_str())
        .expect("subset item");
    assert_eq!(
        subset_item["entry_protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );

    // 审计：create 记录 entry_protocols，update 记录 entry_protocols 与 changed_fields。
    let created_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_created' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&subset_id)
    .fetch_one(&pool)
    .await
    .expect("created audit detail");
    assert_eq!(
        created_detail["entry_protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );
    let updated_details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_updated' AND target_id = $1",
    )
    .bind(&alias_id)
    .fetch_all(&pool)
    .await
    .expect("updated audit details");
    let protocol_update = updated_details
        .iter()
        .find(|detail| {
            detail["changed_fields"]
                .as_array()
                .is_some_and(|fields| fields.iter().any(|field| field == "entry_protocols"))
        })
        .expect("entry_protocols changed_fields audit");
    assert_eq!(protocol_update["entry_protocols"], json!(["openai_chat"]));

    // 门户模型广场：上架后返回 entry_protocols（默认三协议与收窄后的子集）。
    for (id, label) in [(&alias_id, "alias"), (&subset_id, "subset")] {
        let (status, target) = send_json(
            &app,
            Method::POST,
            &format!("/api/admin/v1/models/{id}/targets"),
            &token,
            Some(json!({
                "channel_id": channel_id,
                "upstream_model": format!("upstream-{label}")
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{target}");
    }
    let portal_token = issue_portal_token(&pool, "req041@example.local").await;
    let (status, portal) = send_portal(&app, "/api/portal/v1/models", &portal_token).await;
    assert_eq!(status, StatusCode::OK, "{portal}");
    let portal_item = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == "default-entry-protocols")
        .expect("portal default-entry-protocols");
    assert_eq!(portal_item["entry_protocols"], json!(["openai_chat"]));
    let portal_subset = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == "subset-entry-protocols")
        .expect("portal subset-entry-protocols");
    assert_eq!(
        portal_subset["entry_protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
