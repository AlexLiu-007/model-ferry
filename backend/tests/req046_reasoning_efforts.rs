//! REQ-046 后端集成测试：迁移 0035（删除 reasoning_effort、新增 reasoning_efforts text[] 默认全选、
//! 非空/取值子集 CHECK、既有行回填、中文 COMMENT、重跑幂等）与模型 API 推理强度多选
//! （create 默认全选/显式子集/非法 400、PATCH 子集/清空拒绝、列表/详情/门户/审计字段）。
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
    let db_name = format!("mf_req046_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0035_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0035_model_reasoning_efforts.sql"))
        .expect("read 0035")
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
        "INSERT INTO tenants (name, slug) VALUES ('REQ046', 'req046') RETURNING id",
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

async fn reasoning_efforts_column(connection: &mut PgConnection) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT udt_name::text, is_nullable::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'model_aliases' \
           AND column_name = 'reasoning_efforts'",
    )
    .fetch_optional(&mut *connection)
    .await
    .expect("reasoning_efforts column")
}

fn default_efforts() -> Vec<String> {
    vec![
        "low".to_owned(),
        "medium".to_owned(),
        "high".to_owned(),
        "xhigh".to_owned(),
        "max".to_owned(),
    ]
}

#[tokio::test]
async fn req046_migration_fresh_upgrade_check_comments_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-046 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let sql_0035 = migration_0035_sql();

    // 迁移目录版本连续 1..35，0035 顺延且未改 0001~0034。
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
    assert_eq!(versions, (1..=38).collect::<Vec<u32>>());

    // ---------- 场景 A：全新库 1..35 + CHECK/默认/注释/重跑×2 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 35).await;

        // 旧单值列已删除，新多选列类型/非空/默认全选。
        let old_column: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_aliases' \
               AND column_name = 'reasoning_effort'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old column count");
        assert_eq!(old_column, 0);
        assert_eq!(
            reasoning_efforts_column(&mut connection).await,
            Some(("_text".to_owned(), "NO".to_owned()))
        );
        let column_default: Option<String> = sqlx::query_scalar(
            "SELECT column_default FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_aliases' \
               AND column_name = 'reasoning_efforts'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column default");
        let column_default = column_default.expect("reasoning_efforts default");
        for effort in ["low", "medium", "high", "xhigh", "max"] {
            assert!(column_default.contains(effort), "{column_default}");
        }

        // 新行取默认全选。
        let alias: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('fresh-default') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("fresh alias");
        let efforts: Vec<String> =
            sqlx::query_scalar("SELECT reasoning_efforts FROM model_aliases WHERE id = $1")
                .bind(alias)
                .fetch_one(&mut *connection)
                .await
                .expect("default efforts");
        assert_eq!(efforts, default_efforts());

        // CHECK 拒绝空数组、未知值与 NULL 元素；合法子集可写入。
        for (label, array_sql) in [
            ("empty", "ARRAY[]::text[]"),
            ("unknown", "ARRAY['low', 'ultra']::text[]"),
            ("null-element", "ARRAY['low', NULL]::text[]"),
        ] {
            let statement = format!(
                "UPDATE model_aliases SET reasoning_efforts = {array_sql} WHERE id = '{alias}'"
            );
            let error = sqlx::raw_sql(&statement)
                .execute(&mut *connection)
                .await
                .expect_err(label);
            assert!(
                error
                    .to_string()
                    .contains("model_aliases_reasoning_efforts_check"),
                "{label}: {error}"
            );
        }

        let constraint_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint \
             WHERE conrelid = 'public.model_aliases'::regclass \
               AND conname = 'model_aliases_reasoning_efforts_check'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("constraint count");
        assert_eq!(constraint_count, 1);
        let constraint_def: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = 'public.model_aliases'::regclass \
               AND conname = 'model_aliases_reasoning_efforts_check'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("constraint def");
        assert!(constraint_def.contains("cardinality"), "{constraint_def}");
        assert!(constraint_def.contains("<@"), "{constraint_def}");

        sqlx::query(
            "UPDATE model_aliases SET reasoning_efforts = ARRAY['low', 'high']::text[] WHERE id = $1",
        )
        .bind(alias)
        .execute(&mut *connection)
        .await
        .expect("valid subset update");

        // 中文 COMMENT。
        assert_column_comment(&mut connection, "model_aliases", "reasoning_efforts").await;
        let comment: String = sqlx::query_scalar(
            "SELECT col_description(c.oid, a.attnum) \
             FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid \
             WHERE c.oid = 'public.model_aliases'::regclass AND a.attname = 'reasoning_efforts'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("comment");
        assert!(comment.contains("推理强度"), "{comment}");

        // 重跑 0035 两次幂等：不覆盖已保存子集、约束不重复、旧列保持删除。
        for _ in 0..2 {
            sqlx::raw_sql(&sql_0035)
                .execute(&mut *connection)
                .await
                .expect("re-apply 0035");
        }
        let preserved: Vec<String> =
            sqlx::query_scalar("SELECT reasoning_efforts FROM model_aliases WHERE id = $1")
                .bind(alias)
                .fetch_one(&mut *connection)
                .await
                .expect("preserved efforts");
        assert_eq!(preserved, vec!["low".to_owned(), "high".to_owned()]);
        let constraint_count_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint \
             WHERE conrelid = 'public.model_aliases'::regclass \
               AND conname = 'model_aliases_reasoning_efforts_check'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("constraint count after");
        assert_eq!(constraint_count_after, 1);
        let old_column_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_aliases' \
               AND column_name = 'reasoning_effort'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old column after");
        assert_eq!(old_column_after, 0);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：1..34 既有数据 → 0035 回填全选 + 保留思考开关 + 重跑×2 幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 34).await;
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
        sqlx::query(
            "UPDATE model_aliases SET thinking_enabled = false, reasoning_effort = 'xhigh' \
             WHERE id = $1",
        )
        .bind(alias_b)
        .execute(&mut *connection)
        .await
        .expect("legacy thinking config");

        sqlx::raw_sql(&sql_0035)
            .execute(&mut *connection)
            .await
            .expect("apply 0035 upgrade");
        sqlx::raw_sql(&sql_0035)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0035 upgrade 1");
        sqlx::raw_sql(&sql_0035)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0035 upgrade 2");

        for (alias_id, name) in [(alias_a, "legacy-a"), (alias_b, "legacy-b")] {
            let row: (bool, Vec<String>) = sqlx::query_as(
                "SELECT thinking_enabled, reasoning_efforts FROM model_aliases WHERE id = $1",
            )
            .bind(alias_id)
            .fetch_one(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                row,
                (name != "legacy-b", default_efforts()),
                "{name} backfill"
            );
        }
        let old_column: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_aliases' \
               AND column_name = 'reasoning_effort'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old column upgrade");
        assert_eq!(old_column, 0);
        assert_eq!(
            reasoning_efforts_column(&mut connection).await,
            Some(("_text".to_owned(), "NO".to_owned()))
        );
        let empty_error = sqlx::query(
            "UPDATE model_aliases SET reasoning_efforts = ARRAY[]::text[] WHERE id = $1",
        )
        .bind(alias_a)
        .execute(&mut *connection)
        .await
        .expect_err("upgrade CHECK rejects empty");
        assert!(empty_error
            .to_string()
            .contains("model_aliases_reasoning_efforts_check"));
        assert_column_comment(&mut connection, "model_aliases", "reasoning_efforts").await;
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req046_models_api_reasoning_efforts() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-046 API test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin046", "admin").await;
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

    // create 缺省：默认全选 5 档，且不再返回旧字段 reasoning_effort。
    let (status, created) = create_model(json!({"name": "Default-Efforts"})).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["reasoning_efforts"], json!(default_efforts()));
    assert!(created.get("reasoning_effort").is_none());
    let alias_id = created["id"].as_str().expect("alias id").to_owned();

    // create 显式子集：原样保存（保持输入顺序）。
    let (status, subset_created) = create_model(json!({
        "name": "Subset-Efforts",
        "reasoning_efforts": ["high", "low"],
        "thinking_enabled": false
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{subset_created}");
    assert_eq!(subset_created["reasoning_efforts"], json!(["high", "low"]));
    assert_eq!(subset_created["thinking_enabled"], false);
    let subset_id = subset_created["id"].as_str().expect("subset id").to_owned();

    // create 非法：空数组/未知值/重复值/旧单值字段 → 400 invalid_request。
    for (index, extra) in [
        json!({"reasoning_efforts": []}),
        json!({"reasoning_efforts": ["low", "low"]}),
        json!({"reasoning_efforts": ["ultra"]}),
        json!({"reasoning_efforts": ["HIGH"]}),
        json!({"reasoning_effort": "high"}),
    ]
    .iter()
    .enumerate()
    {
        let mut payload = json!({"name": format!("bad-create-{index}")});
        for (key, value) in extra.as_object().expect("extra object") {
            payload[key] = value.clone();
        }
        let (status, body) = create_model(payload).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{extra}");
        assert_eq!(body["error"]["code"], "invalid_request", "{extra}");
    }

    // PATCH 子集更新返回新集合；thinking_enabled 部分更新保留集合。
    let (status, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"reasoning_efforts": ["low", "medium", "max"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(
        patched["reasoning_efforts"],
        json!(["low", "medium", "max"])
    );
    assert!(patched.get("reasoning_effort").is_none());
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
        json!(["low", "medium", "max"])
    );

    // PATCH 清空/非法 → 400 invalid_request，集合保持原值。
    for payload in [
        json!({"reasoning_efforts": []}),
        json!({"reasoning_efforts": ["low", "low"]}),
        json!({"reasoning_efforts": ["ultra"]}),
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
        assert_eq!(body["error"]["code"], "invalid_request", "{payload}");
    }

    // BUG-049 回归：显式 null 即使与其他合法字段同传也整体 400 invalid_request，且不更新任何字段。
    for payload in [
        json!({"reasoning_efforts": null, "description": "null-with-other"}),
        json!({"reasoning_efforts": null, "name": "DEFAULT-EFFORTS"}),
        json!({"reasoning_efforts": null, "thinking_enabled": true}),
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
    let (status, unchanged) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["name"], "default-efforts");
    assert_eq!(unchanged["description"], "");
    assert_eq!(unchanged["thinking_enabled"], false);
    assert_eq!(
        unchanged["reasoning_efforts"],
        json!(["low", "medium", "max"])
    );

    // 省略 reasoning_efforts 仍为部分更新：其他字段生效，集合保持不变。
    let (status, description_only) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        Some(json!({"description": "omitted-keeps"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{description_only}");
    assert_eq!(description_only["description"], "omitted-keeps");
    assert_eq!(
        description_only["reasoning_efforts"],
        json!(["low", "medium", "max"])
    );

    // 详情与列表：返回 reasoning_efforts 且不再含 reasoning_effort。
    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["description"], "omitted-keeps");
    assert_eq!(detail["reasoning_efforts"], json!(["low", "medium", "max"]));
    assert!(detail.get("reasoning_effort").is_none());
    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/admin/v1/models?keyword=efforts",
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 2);
    for item in list["items"].as_array().expect("items") {
        assert!(item.get("reasoning_efforts").is_some(), "{item}");
        assert!(item.get("reasoning_effort").is_none(), "{item}");
    }
    let subset_item = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == subset_id.as_str())
        .expect("subset item");
    assert_eq!(subset_item["reasoning_efforts"], json!(["high", "low"]));

    // 审计 payload 含 reasoning_efforts、不含旧字段，changed_fields 记录 reasoning_efforts。
    let created_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_created' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&subset_id)
    .fetch_one(&pool)
    .await
    .expect("created audit detail");
    assert_eq!(created_detail["reasoning_efforts"], json!(["high", "low"]));
    assert!(created_detail.get("reasoning_effort").is_none());
    let updated_details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_alias_updated' AND target_id = $1",
    )
    .bind(&alias_id)
    .fetch_all(&pool)
    .await
    .expect("updated audit details");
    let reasoning_update = updated_details
        .iter()
        .find(|detail| {
            detail["changed_fields"]
                .as_array()
                .is_some_and(|fields| fields.iter().any(|field| field == "reasoning_efforts"))
        })
        .expect("reasoning_efforts changed_fields audit");
    assert_eq!(
        reasoning_update["reasoning_efforts"],
        json!(["low", "medium", "max"])
    );
    assert!(reasoning_update.get("reasoning_effort").is_none());

    // 门户模型广场：加路由后可见，返回 reasoning_efforts 且不含旧字段。
    let (status, target) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        &token,
        Some(json!({"channel_id": channel_id, "upstream_model": "upstream-model"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let portal_token = issue_portal_token(&pool, "req046@example.local").await;
    let (status, portal) = send_portal(&app, "/api/portal/v1/models", &portal_token).await;
    assert_eq!(status, StatusCode::OK, "{portal}");
    let portal_item = portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == "default-efforts")
        .expect("portal default-efforts");
    assert_eq!(portal_item["thinking_enabled"], false);
    assert_eq!(
        portal_item["reasoning_efforts"],
        json!(["low", "medium", "max"])
    );
    assert!(portal_item.get("reasoning_effort").is_none());

    let audits: i64 = count(
        &pool,
        "SELECT count(*) FROM audit_logs WHERE target_id IN ( \
            SELECT id::text FROM model_aliases WHERE name IN ('default-efforts', 'subset-efforts'))",
    )
    .await;
    assert!(audits >= 3);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
