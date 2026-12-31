//! REQ-037 后端集成测试：迁移 0037（config_revisions 白名单/触发器补全/fresh/upgrade/重跑幂等）、
//! 内部网关快照端点（鉴权矩阵、快照内容完整性、密文无明文、snapshot_hash 稳定、
//! since_revision 304 与配置/汇率变化刷新）与节点心跳端点。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use chrono::{DateTime, Utc};
use mf_admin::build_app;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use tower::ServiceExt;
use uuid::Uuid;

const JWT_SECRET: &str = "test-only-jwt-secret-0123456789abcdef";
const GATEWAY_TOKEN: &str = "test-gateway-internal-token-0123456789";
const SNAPSHOT_URI: &str = "/internal/gateway/v1/snapshot";
const HEARTBEAT_URI: &str = "/internal/gateway/v1/nodes/heartbeat";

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

fn migration_0037_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0037_gateway_config_revisions.sql"))
        .expect("read 0037")
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req037_{label}_{}", Uuid::new_v4().simple());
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

fn isolated_state(maintenance: &str, db_name: &str, token: Option<&str>) -> AppState {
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
        .with_gateway_internal_token(token.map(str::to_owned))
}

async fn setup(token: Option<&str>) -> (PgPool, axum::Router, AppState, String, String) {
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let (pool, db_name) = create_isolated_pool(&maintenance, "api").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name, token);
    let app = build_app(state.clone());
    (pool, app, state, maintenance, db_name)
}

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header("x-gateway-token", token);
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

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

async fn body_empty(response: axum::response::Response) -> Vec<u8> {
    to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body")
        .to_vec()
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

fn find_by<'a>(items: &'a Value, field: &str, value: &str) -> &'a Value {
    items
        .as_array()
        .expect("array")
        .iter()
        .find(|item| item[field] == value)
        .unwrap_or_else(|| panic!("missing {field}={value} in {items}"))
}

async fn latest_config_revision(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT COALESCE(MAX(id), 0)::bigint FROM config_revisions")
        .fetch_one(pool)
        .await
        .expect("config revision")
}

async fn latest_fx_revision(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT COALESCE((SELECT revision FROM fx_state WHERE id = 1), 0)")
        .fetch_one(pool)
        .await
        .expect("fx revision")
}

async fn assert_trigger(connection: &mut PgConnection, table: &str, trigger: &str) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_trigger WHERE tgrelid = $1::regclass \
         AND tgname = $2 AND NOT tgisinternal",
    )
    .bind(format!("public.{table}"))
    .bind(trigger)
    .fetch_one(&mut *connection)
    .await
    .expect("trigger query");
    assert_eq!(count, 1, "missing trigger {trigger} on {table}");
}

async fn revision_row(
    connection: &mut PgConnection,
    table: &str,
    row_id: &str,
) -> (String, String, Value) {
    sqlx::query_as(
        "SELECT op, summary, detail FROM config_revisions \
         WHERE table_name = $1 AND row_id = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(table)
    .bind(row_id)
    .fetch_one(&mut *connection)
    .await
    .unwrap_or_else(|error| panic!("revision row for {table}/{row_id}: {error}"))
}

#[tokio::test]
async fn migration_0037_fresh_upgrade_rerun_idempotent() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-037 migration test: MF_TEST_DATABASE_URL not set");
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
    assert_eq!(versions, (1..=55).collect::<Vec<u32>>());

    // ---------- 全新库：内嵌迁移 1..41 重复执行幂等 ----------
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

    {
        let mut connection = pool.acquire().await.expect("acquire");
        for (table, trigger) in [
            ("virtual_keys", "trg_virtual_keys_config_revision"),
            ("tenants", "trg_tenants_config_revision"),
            ("users", "trg_users_config_revision"),
            ("holiday_calendar", "trg_holiday_calendar_config_revision"),
            ("system_settings", "trg_system_settings_config_revision"),
            (
                "tenant_rate_limits",
                "trg_tenant_rate_limits_config_revision",
            ),
        ] {
            assert_trigger(&mut connection, table, trigger).await;
        }
        // 既有 12 表触发器保留。
        assert_trigger(
            &mut connection,
            "providers",
            "trg_providers_config_revision",
        )
        .await;
        assert_trigger(
            &mut connection,
            "model_prices",
            "trg_model_prices_config_revision",
        )
        .await;
        assert_trigger(
            &mut connection,
            "billing_schedules",
            "trg_billing_schedules_config_revision",
        )
        .await;

        let table_comment: Option<String> = sqlx::query_scalar(
            "SELECT obj_description('public.config_revisions'::regclass, 'pg_class')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("table comment");
        assert!(table_comment
            .as_deref()
            .is_some_and(|value| value.contains("18 张配置表")));
        let column_comment: Option<String> = sqlx::query_scalar(
            "SELECT col_description(c.oid, a.attnum) FROM pg_class c \
             JOIN pg_attribute a ON a.attrelid = c.oid \
             WHERE c.oid = 'public.config_revisions'::regclass AND a.attname = 'table_name'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column comment");
        let column_comment = column_comment.expect("table_name comment");
        for name in ["virtual_keys", "tenants", "users", "holiday_calendar"] {
            assert!(column_comment.contains(name), "comment missing {name}");
        }
        let function_comment: Option<String> = sqlx::query_scalar(
            "SELECT obj_description('public.mf_bump_config_revision()'::regprocedure, 'pg_proc')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("function comment");
        assert!(function_comment
            .as_deref()
            .is_some_and(|value| value.contains("18 张配置表")));

        // 白名单拒绝未知表。
        let rejected = sqlx::query(
            "INSERT INTO config_revisions (table_name, op, summary) \
             VALUES ('usage_requests', 'insert', 'x')",
        )
        .execute(&mut *connection)
        .await;
        assert!(rejected.is_err(), "unknown table_name must be rejected");

        // 新触发器写入 config_revisions：tenants / users / virtual_keys / holiday_calendar。
        let tenant_id: Uuid =
            sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ('T1', 't1') RETURNING id")
                .fetch_one(&mut *connection)
                .await
                .expect("tenant");
        let (op, summary, detail) =
            revision_row(&mut connection, "tenants", &tenant_id.to_string()).await;
        assert_eq!(op, "insert");
        assert_eq!(summary, format!("tenants created {tenant_id}"));
        assert_eq!(detail, json!({"new_id": tenant_id.to_string()}));

        let user_id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, display_name, role) \
             VALUES ($1, 'u1@test.local', 'U1', 'owner') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(&mut *connection)
        .await
        .expect("user");
        let (op, _, detail) = revision_row(&mut connection, "users", &user_id.to_string()).await;
        assert_eq!(op, "insert");
        assert_eq!(detail, json!({"new_id": user_id.to_string()}));

        let key_id: Uuid = sqlx::query_scalar(
            "INSERT INTO virtual_keys \
             (tenant_id, created_by, name, key_hash, key_prefix, status, approval_status, allowed_models) \
             VALUES ($1, $2, 'k1', $3, 'sk-mf-123456', 'active', 'approved', ARRAY['m1']) \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(vec![0u8, 1, 2, 3])
        .fetch_one(&mut *connection)
        .await
        .expect("virtual key");
        let (op, _, detail) =
            revision_row(&mut connection, "virtual_keys", &key_id.to_string()).await;
        assert_eq!(op, "insert");
        // detail 不含 key_hash/明文。
        assert_eq!(detail, json!({"new_id": key_id.to_string()}));
        assert!(!detail.to_string().contains("sk-mf"));

        sqlx::query("UPDATE virtual_keys SET status = 'disabled' WHERE id = $1")
            .bind(key_id)
            .execute(&mut *connection)
            .await
            .expect("disable key");
        let (op, summary, _) =
            revision_row(&mut connection, "virtual_keys", &key_id.to_string()).await;
        assert_eq!(op, "update");
        assert_eq!(summary, format!("virtual_keys updated {key_id}"));

        sqlx::query("INSERT INTO holiday_calendar (date, name, timezone) VALUES ('2026-01-01', '元旦', 'Asia/Shanghai')")
            .execute(&mut *connection)
            .await
            .expect("holiday");
        let (op, _, detail) = revision_row(&mut connection, "holiday_calendar", "2026-01-01").await;
        assert_eq!(op, "insert");
        assert_eq!(detail, json!({"new_id": "2026-01-01"}));

        sqlx::query("UPDATE holiday_calendar SET name = '元旦改' WHERE date = '2026-01-01'")
            .execute(&mut *connection)
            .await
            .expect("update holiday");
        let (op, _, detail) = revision_row(&mut connection, "holiday_calendar", "2026-01-01").await;
        assert_eq!(op, "update");
        assert_eq!(detail, json!({"new_id": "2026-01-01"}));

        sqlx::query("DELETE FROM holiday_calendar WHERE date = '2026-01-01'")
            .execute(&mut *connection)
            .await
            .expect("delete holiday");
        let (op, _, detail) = revision_row(&mut connection, "holiday_calendar", "2026-01-01").await;
        assert_eq!(op, "delete");
        assert_eq!(detail, json!({"old_id": "2026-01-01"}));

        // 重跑 0037 两次幂等：不新增 revision，触发器仍各 1 个。
        let revisions_before = latest_config_revision(&pool).await;
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0037_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0037 idempotent");
        }
        assert_eq!(latest_config_revision(&pool).await, revisions_before);
        for (table, trigger) in [
            ("virtual_keys", "trg_virtual_keys_config_revision"),
            ("tenants", "trg_tenants_config_revision"),
            ("users", "trg_users_config_revision"),
            ("holiday_calendar", "trg_holiday_calendar_config_revision"),
        ] {
            assert_trigger(&mut connection, table, trigger).await;
        }
        // 重新应用 0051 后验证 system_settings 以 key 作为行标识写入 revision；
        // 再重跑 0052 验证最新迁移幂等并恢复 tenant_rate_limits 白名单/触发器。
        apply_migration_files(&mut connection, 51, 51).await;
        apply_migration_files(&mut connection, 52, 52).await;
        apply_migration_files(&mut connection, 52, 52).await;
        sqlx::query(
            "INSERT INTO system_settings (key, value) VALUES ('platform_rate_limit_enabled', 'true'::jsonb)",
        )
        .execute(&mut *connection)
        .await
        .expect("insert system setting");
        let (op, _, detail) = revision_row(
            &mut connection,
            "system_settings",
            "platform_rate_limit_enabled",
        )
        .await;
        assert_eq!(op, "insert");
        assert_eq!(detail, json!({"new_id": "platform_rate_limit_enabled"}));
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- upgrade：0001..0036 既有库 → 0037 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire");
        apply_migration_files(&mut connection, 1, 36).await;
        let tenant_id: Uuid = sqlx::query_scalar(
            "INSERT INTO tenants (name, slug) VALUES ('Old', 'old') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("tenant");
        let user_id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, display_name, role) \
             VALUES ($1, 'old@test.local', 'Old', 'owner') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(&mut *connection)
        .await
        .expect("user");
        let key_id: Uuid = sqlx::query_scalar(
            "INSERT INTO virtual_keys \
             (tenant_id, created_by, name, key_hash, key_prefix) \
             VALUES ($1, $2, 'old-key', $3, 'sk-mf-oldkey') RETURNING id",
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(vec![9u8; 32])
        .fetch_one(&mut *connection)
        .await
        .expect("key");
        let revisions_before: i64 = sqlx::query_scalar("SELECT count(*) FROM config_revisions")
            .fetch_one(&mut *connection)
            .await
            .expect("count before");

        sqlx::raw_sql(&migration_0037_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0037");
        for (table, trigger) in [
            ("virtual_keys", "trg_virtual_keys_config_revision"),
            ("tenants", "trg_tenants_config_revision"),
            ("users", "trg_users_config_revision"),
            ("holiday_calendar", "trg_holiday_calendar_config_revision"),
        ] {
            assert_trigger(&mut connection, table, trigger).await;
        }
        let revisions_after_upgrade: i64 =
            sqlx::query_scalar("SELECT count(*) FROM config_revisions")
                .fetch_one(&mut *connection)
                .await
                .expect("count after upgrade");
        assert_eq!(
            revisions_after_upgrade, revisions_before,
            "DDL only must not bump revision"
        );

        sqlx::query("UPDATE tenants SET status = 'disabled' WHERE id = $1")
            .bind(tenant_id)
            .execute(&mut *connection)
            .await
            .expect("update tenant");
        let (op, _, detail) =
            revision_row(&mut connection, "tenants", &tenant_id.to_string()).await;
        assert_eq!(op, "update");
        assert_eq!(detail, json!({"new_id": tenant_id.to_string()}));

        sqlx::query("UPDATE virtual_keys SET approval_status = 'pending' WHERE id = $1")
            .bind(key_id)
            .execute(&mut *connection)
            .await
            .expect("update key");
        let (op, _, _) = revision_row(&mut connection, "virtual_keys", &key_id.to_string()).await;
        assert_eq!(op, "update");

        let revisions_before_rerun: i64 =
            sqlx::query_scalar("SELECT count(*) FROM config_revisions")
                .fetch_one(&mut *connection)
                .await
                .expect("count before rerun");
        sqlx::raw_sql(&migration_0037_sql())
            .execute(&mut *connection)
            .await
            .expect("re-apply 0037");
        sqlx::raw_sql(&migration_0037_sql())
            .execute(&mut *connection)
            .await
            .expect("re-apply 0037 again");
        let revisions_after_rerun: i64 =
            sqlx::query_scalar("SELECT count(*) FROM config_revisions")
                .fetch_one(&mut *connection)
                .await
                .expect("count after rerun");
        assert_eq!(revisions_before_rerun, revisions_after_rerun);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn gateway_snapshot_auth_matrix_and_node_heartbeat() {
    let Some(_) = maintenance_url() else {
        eprintln!("skipping REQ-037 auth/heartbeat test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, state, maintenance, db_name) = setup(Some(GATEWAY_TOKEN)).await;
    let unconfigured = isolated_state(&maintenance, &db_name, None);
    let unconfigured_app = build_app(unconfigured.clone());

    // ---------- 快照鉴权矩阵 ----------
    let response = send(
        &unconfigured_app,
        Method::GET,
        SNAPSHOT_URI,
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "gateway_internal_unavailable");
    assert!(!body.to_string().contains(GATEWAY_TOKEN));

    let response = send(&app, Method::GET, SNAPSHOT_URI, None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(body_json(response).await["error"]["code"], "unauthorized");

    let response = send(&app, Method::GET, SNAPSHOT_URI, Some("wrong-token"), None).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(response).await["error"]["code"], "forbidden");

    let response = send(&app, Method::GET, SNAPSHOT_URI, Some(GATEWAY_TOKEN), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let snapshot = body_json(response).await;
    assert_eq!(snapshot["schema_version"], 1);
    assert_eq!(snapshot["aliases"], json!([]));

    // ---------- 心跳鉴权矩阵 ----------
    let heartbeat = json!({
        "node_id": "gw-node-1",
        "config_revision": 12,
        "fx_revision": 34,
        "started_at": "2026-12-26T00:00:00Z",
    });
    let response = send(
        &unconfigured_app,
        Method::POST,
        HEARTBEAT_URI,
        Some(GATEWAY_TOKEN),
        Some(&heartbeat),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(!body_json(response)
        .await
        .to_string()
        .contains(GATEWAY_TOKEN));

    let response = send(&app, Method::POST, HEARTBEAT_URI, None, Some(&heartbeat)).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = send(
        &app,
        Method::POST,
        HEARTBEAT_URI,
        Some("wrong-token"),
        Some(&heartbeat),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = send(
        &app,
        Method::POST,
        HEARTBEAT_URI,
        Some(GATEWAY_TOKEN),
        Some(&heartbeat),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["node_id"], "gw-node-1");
    assert_eq!(body["config_revision"], 12);
    assert_eq!(body["fx_revision"], 34);
    {
        let nodes = state
            .gateway_nodes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(nodes.len(), 1);
        let record = nodes.get("gw-node-1").expect("recorded node");
        assert_eq!(record.config_revision, 12);
        assert_eq!(record.fx_revision, 34);
        assert_eq!(record.started_at, json!("2026-12-26T00:00:00Z"));
    }

    // 同 node_id 更新覆盖，不累积。
    let updated = json!({
        "node_id": "gw-node-1",
        "config_revision": 13,
        "fx_revision": 35,
        "started_at": 1700000000,
    });
    let response = send(
        &app,
        Method::POST,
        HEARTBEAT_URI,
        Some(GATEWAY_TOKEN),
        Some(&updated),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    {
        let nodes = state
            .gateway_nodes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(nodes.len(), 1);
        let record = nodes.get("gw-node-1").expect("recorded node");
        assert_eq!(record.config_revision, 13);
        assert_eq!(record.fx_revision, 35);
        assert_eq!(record.started_at, json!(1700000000));
    }

    // 非法心跳体。
    for invalid in [
        json!({"node_id": "   ", "config_revision": 1, "fx_revision": 1}),
        json!({"node_id": "node", "config_revision": -1, "fx_revision": 1}),
        json!({"node_id": "node", "config_revision": 1, "fx_revision": -1}),
        json!({"config_revision": 1}),
    ] {
        let response = send(
            &app,
            Method::POST,
            HEARTBEAT_URI,
            Some(GATEWAY_TOKEN),
            Some(&invalid),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "body={invalid}");
    }

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

struct SeedIds {
    provider_id: Uuid,
    disabled_provider_id: Uuid,
    tenant_id: Uuid,
    tenant_rate_limit_id: Uuid,
    disabled_tenant_id: Uuid,
    user_id: Uuid,
    disabled_user_id: Uuid,
    key_id: Uuid,
    pending_key_id: Uuid,
    channel_id: Uuid,
    disabled_channel_id: Uuid,
    channel_key_id: Uuid,
    disabled_channel_key_id: Uuid,
    alias_id: Uuid,
    model_rate_limit_id: Uuid,
    version_id: Uuid,
    route_id: Uuid,
    schedule_id: Uuid,
    old_fx_id: Uuid,
    new_fx_id: Uuid,
    key_hash: Vec<u8>,
}

async fn seed_snapshot_fixtures(pool: &PgPool) -> SeedIds {
    let provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name, status) VALUES ('acme', 'Acme', 'active') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("provider");
    let disabled_provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name, status) VALUES ('other', 'Other', 'disabled') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("disabled provider");
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) \
         VALUES ('Tenant A', 'tenant-a') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("tenant");
    let tenant_rate_limit_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenant_rate_limits (tenant_id, rpm_limit, tpm_limit) \
         VALUES ($1, 120, 50000) RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(pool)
    .await
    .expect("tenant rate limit");
    let disabled_tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug, status) VALUES ('Tenant B', 'tenant-b', 'disabled') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("disabled tenant");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, 'alice@test.local', 'Alice', 'owner') RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(pool)
    .await
    .expect("user");
    let disabled_user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role, status) \
         VALUES ($1, 'bob@test.local', 'Bob', 'member', 'disabled') RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(pool)
    .await
    .expect("disabled user");

    let key_hash = Sha256::digest(b"sk-mf-secret-1").to_vec();
    let key_id: Uuid = sqlx::query_scalar(
        "INSERT INTO virtual_keys \
         (tenant_id, created_by, assigned_user_id, name, key_hash, key_prefix, status, \
          approval_status, allowed_models, rpm_limit, tpm_limit) \
         VALUES ($1, $2, $3, 'key-a', $4, 'sk-mf-abc123', 'active', 'approved', $5, 60, 100000) \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(disabled_user_id)
    .bind(&key_hash)
    .bind(vec!["gpt-a".to_owned()])
    .fetch_one(pool)
    .await
    .expect("virtual key");
    let pending_key_id: Uuid = sqlx::query_scalar(
        "INSERT INTO virtual_keys \
         (tenant_id, created_by, name, key_hash, key_prefix, status, approval_status, allowed_models) \
         VALUES ($1, $2, 'key-pending', $3, 'sk-mf-pending', 'active', 'pending', ARRAY[]::text[]) \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(disabled_user_id)
    .bind(vec![7u8; 32])
    .fetch_one(pool)
    .await
    .expect("pending key");

    let channel_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channels \
         (name, base_url, protocol_base_urls, weight, status, \
          auth_type, auth_header_name, auth_value_prefix, extra_headers) \
         VALUES ('Upstream A', 'https://up.example/v1', \
                 '{\"openai_chat\":\"https://up.example/v1\",\"anthropic_messages\":\"https://up.example/anthropic\"}'::jsonb, \
                 5, 'active', 'bearer', 'X-Upstream-Key', 'Token ', \
                 '[{\"name\":\"x-custom\",\"value\":\"1\"}]'::jsonb) \
         RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("channel");
    let disabled_channel_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url, weight, status) \
         VALUES ('Upstream B', 'https://down.example/v1', 1, 'disabled') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("disabled channel");
    let channel_key_expires = DateTime::parse_from_rfc3339("2026-12-31T00:00:00Z")
        .expect("expires")
        .with_timezone(&Utc);
    let channel_key_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channel_keys \
         (channel_id, label, secret_ciphertext, secret_last4, weight, status, expires_at) \
         VALUES ($1, 'primary', 'v1:Y2lwaGVydGV4dA==', 'wxyz', 7, 'active', $2) RETURNING id",
    )
    .bind(channel_id)
    .bind(channel_key_expires)
    .fetch_one(pool)
    .await
    .expect("channel key");
    let disabled_channel_key_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channel_keys \
         (channel_id, label, secret_ciphertext, secret_last4, status) \
         VALUES ($1, 'backup', 'v1:ZGlzYWJsZWQ=', '0000', 'disabled') RETURNING id",
    )
    .bind(channel_id)
    .fetch_one(pool)
    .await
    .expect("disabled channel key");

    let schedule_id: Uuid = sqlx::query_scalar(
        "INSERT INTO billing_schedules (name, timezone, holiday_calendar, rules) \
         VALUES ('Test Schedule', 'Asia/Shanghai', '', \
                 '[{\"key\":\"peak\",\"when\":{\"days\":\"mon-fri\",\"time\":[\"09:00-12:00\"]},\"multiplier_bp\":20000}, \
                   {\"key\":\"off\",\"when\":{},\"multiplier_bp\":10000}]'::jsonb) \
         RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("schedule");

    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases \
         (name, provider_id, owned_by, status, thinking_enabled, reasoning_efforts) \
         VALUES ('alias-a', $1, 'Acme', 'active', false, ARRAY['low','max']) RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(pool)
    .await
    .expect("alias");
    let model_rate_limit_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenant_rate_limits (tenant_id, alias_id, rpm_limit, tpm_limit) \
         VALUES ($1, $2, 30, 30000) RETURNING id",
    )
    .bind(tenant_id)
    .bind(alias_id)
    .fetch_one(pool)
    .await
    .expect("model rate limit");
    let version_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(pool)
    .await
    .expect("version");
    let route_id: Uuid = sqlx::query_scalar(
        "INSERT INTO route_targets \
         (alias_id, version_id, channel_id, upstream_model, protocols, priority, weight) \
         VALUES ($1, $2, $3, 'upstream-a', \
                 ARRAY['openai_chat','anthropic_messages','deepseek_chat'], 10, 20) RETURNING id",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(channel_id)
    .fetch_one(pool)
    .await
    .expect("route");
    let price_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme, schedule_id) \
         VALUES ($1, $2, 'USD', '{\"levels\":[{\"key\":\"base\",\"when\":{}}]}'::jsonb, $3) \
         RETURNING id",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(schedule_id)
    .fetch_one(pool)
    .await
    .expect("price");
    sqlx::query(
        "INSERT INTO model_price_items \
         (price_id, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, status) \
         VALUES ($1, 'text_input', 1000000, '{\"base\":1500000}'::jsonb, \
                 '{\"base\":750000}'::jsonb, 'computed', '{}'::jsonb, 'active')",
    )
    .bind(price_id)
    .execute(pool)
    .await
    .expect("text_input item");
    sqlx::query(
        "INSERT INTO model_price_items \
         (price_id, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, status) \
         VALUES ($1, 'text_output', 1000000, '{\"base\":3000000}'::jsonb, \
                 '{\"base\":1500000}'::jsonb, 'computed', '{}'::jsonb, 'active')",
    )
    .bind(price_id)
    .execute(pool)
    .await
    .expect("text_output item");
    sqlx::query(
        "INSERT INTO model_price_items \
         (price_id, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, status) \
         VALUES ($1, 'cache_read', 1000000, '{\"base\":0}'::jsonb, \
                 '{\"base\":0}'::jsonb, 'computed', '{}'::jsonb, 'disabled')",
    )
    .bind(price_id)
    .execute(pool)
    .await
    .expect("disabled item");
    // alias 覆盖：text_output 覆盖协议模板。
    sqlx::query(
        "INSERT INTO usage_mappings (alias_id, item_code, config, status) \
         VALUES ($1, 'text_output', '{\"constant\":7}'::jsonb, 'active')",
    )
    .bind(alias_id)
    .execute(pool)
    .await
    .expect("alias mapping override");

    // 被过滤的模型：disabled 别名 / 无路由 / 无 active 版本。
    let disabled_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by, status) \
         VALUES ('alias-disabled', $1, 'Acme', 'disabled') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(pool)
    .await
    .expect("disabled alias");
    let disabled_alias_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(disabled_alias)
    .fetch_one(pool)
    .await
    .expect("disabled alias version");
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
         VALUES ($1, $2, $3, 'up-disabled')",
    )
    .bind(disabled_alias)
    .bind(disabled_alias_version)
    .bind(channel_id)
    .execute(pool)
    .await
    .expect("disabled alias route");

    let no_route_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('alias-no-route', $1, 'Acme') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(pool)
    .await
    .expect("no-route alias");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(no_route_alias)
    .execute(pool)
    .await
    .expect("no-route version");

    let inactive_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('alias-inactive-version', $1, 'Acme') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(pool)
    .await
    .expect("inactive alias");
    let inactive_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status) \
         VALUES ($1, 'v1', 'inactive') RETURNING id",
    )
    .bind(inactive_alias)
    .fetch_one(pool)
    .await
    .expect("inactive version");
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
         VALUES ($1, $2, $3, 'up-inactive')",
    )
    .bind(inactive_alias)
    .bind(inactive_version)
    .bind(channel_id)
    .execute(pool)
    .await
    .expect("inactive alias route");

    // 已上架但无价格表：仍进快照（空价格表回退）。
    let no_price_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('alias-no-price', $1, 'Acme') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(pool)
    .await
    .expect("no-price alias");
    let no_price_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(no_price_alias)
    .fetch_one(pool)
    .await
    .expect("no-price version");
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model) \
         VALUES ($1, $2, $3, 'up-no-price')",
    )
    .bind(no_price_alias)
    .bind(no_price_version)
    .bind(channel_id)
    .execute(pool)
    .await
    .expect("no-price route");

    // 汇率：同币种两条历史，最新生效。
    let old_fx_id = Uuid::new_v4();
    let new_fx_id = Uuid::new_v4();
    sqlx::raw_sql(&format!(
        "INSERT INTO fx_rates \
         (id, base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at, created_at) \
         VALUES \
         ('{old_fx_id}', 'USD', 'CNY', 7.1000000000, 200, 7.2420000000, 'provider', \
          '2026-12-25T00:00:00Z', '2026-12-25T00:00:00Z'), \
         ('{new_fx_id}', 'USD', 'CNY', 7.2000000000, 300, 7.4160000000, 'manual', \
          '2026-12-26T00:00:00Z', '2026-12-26T00:00:00Z')"
    ))
    .execute(pool)
    .await
    .expect("fx rows");
    sqlx::query(
        "UPDATE fx_state SET revision = EXTRACT(EPOCH FROM TIMESTAMPTZ '2026-12-26T00:00:00Z')::bigint, \
                updated_at = now() WHERE id = 1",
    )
    .execute(pool)
    .await
    .expect("fx state revision");

    sqlx::query(
        "INSERT INTO holiday_calendar (date, name, timezone) VALUES \
         ('2026-01-01', '元旦', 'Asia/Shanghai'), ('2026-10-01', '国庆', 'Asia/Shanghai')",
    )
    .execute(pool)
    .await
    .expect("holidays");
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES \
         ('fx_markup', '{\"default_bp\":300,\"by_currency\":{\"USD\":250}}'::jsonb), \
         ('fx_refresh_seconds', '300'::jsonb)",
    )
    .execute(pool)
    .await
    .expect("settings");

    SeedIds {
        provider_id,
        disabled_provider_id,
        tenant_id,
        tenant_rate_limit_id,
        disabled_tenant_id,
        user_id,
        disabled_user_id,
        key_id,
        pending_key_id,
        channel_id,
        disabled_channel_id,
        channel_key_id,
        disabled_channel_key_id,
        alias_id,
        model_rate_limit_id,
        version_id,
        route_id,
        schedule_id,
        old_fx_id,
        new_fx_id,
        key_hash,
    }
}

#[tokio::test]
async fn gateway_snapshot_content_hash_and_revision_semantics() {
    let Some(_) = maintenance_url() else {
        eprintln!("skipping REQ-037 snapshot content test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, _state, maintenance, db_name) = setup(Some(GATEWAY_TOKEN)).await;
    let ids = seed_snapshot_fixtures(&pool).await;

    let expected_config = latest_config_revision(&pool).await;
    let expected_fx = latest_fx_revision(&pool).await;
    let new_fx_fetched = DateTime::parse_from_rfc3339("2026-12-26T00:00:00Z")
        .expect("ts")
        .timestamp();

    // ---------- 首次快照 ----------
    let response = send(&app, Method::GET, SNAPSHOT_URI, Some(GATEWAY_TOKEN), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["schema_version"], 1);
    assert_eq!(body["config_revision"], expected_config);
    assert_eq!(body["fx_revision"], expected_fx);
    assert_eq!(expected_fx, new_fx_fetched);

    // ---------- snapshot_hash：不含 hash 的主体 sha256，稳定 ----------
    let hash = body["snapshot_hash"].as_str().expect("snapshot_hash");
    assert_eq!(hash.len(), 64);
    assert!(hash
        .chars()
        .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()));
    let mut without_hash = body.clone();
    without_hash
        .as_object_mut()
        .expect("object")
        .remove("snapshot_hash");
    let canonical = serde_json::to_vec(&without_hash).expect("serialize body");
    assert_eq!(sha256_hex(&canonical), hash);

    let response = send(&app, Method::GET, SNAPSHOT_URI, Some(GATEWAY_TOKEN), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let again = body_json(response).await;
    assert_eq!(again, body, "snapshot body and hash must stay stable");
    assert_eq!(again["snapshot_hash"], hash);

    // ---------- aliases：仅 active + active 版本 + 有路由 ----------
    let alias_names: Vec<String> = body["aliases"]
        .as_array()
        .expect("aliases")
        .iter()
        .map(|item| item["name"].as_str().expect("name").to_owned())
        .collect();
    assert_eq!(
        alias_names,
        vec!["alias-a".to_owned(), "alias-no-price".to_owned()]
    );

    let alias_a = find_by(&body["aliases"], "name", "alias-a");
    assert_eq!(alias_a["alias_id"], ids.alias_id.to_string());
    assert_eq!(alias_a["status"], "active");
    assert_eq!(alias_a["provider_id"], ids.provider_id.to_string());
    assert_eq!(alias_a["provider_code"], "acme");
    assert_eq!(alias_a["provider_name"], "Acme");
    assert_eq!(alias_a["owned_by"], "Acme");
    assert_eq!(alias_a["active_version_id"], ids.version_id.to_string());
    assert_eq!(alias_a["active_version"], "v1");
    assert_eq!(alias_a["thinking_enabled"], false);
    assert_eq!(alias_a["reasoning_efforts"], json!(["low", "max"]));
    assert_eq!(alias_a["reasoning_effort"], "max");
    assert_eq!(
        alias_a["entry_protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );
    assert_eq!(alias_a["currency"], "USD");
    assert_eq!(
        alias_a["tier_scheme"],
        json!({"levels": [{"key": "base", "when": {}}]})
    );
    let schedule = &alias_a["schedule"];
    assert_eq!(schedule["timezone"], "Asia/Shanghai");
    assert_eq!(schedule["rules"].as_array().expect("rules").len(), 2);
    assert!(schedule.get("holiday_calendar").is_none());

    let items = alias_a["items"].as_array().expect("items");
    assert_eq!(items.len(), 3);
    let text_input = find_by(&alias_a["items"], "item_code", "text_input");
    assert_eq!(text_input["unit"], "token");
    assert_eq!(text_input["category"], "input");
    assert_eq!(text_input["per_units"], 1_000_000);
    assert_eq!(text_input["prices"], json!({"base": 1_500_000}));
    assert_eq!(text_input["cost_prices"], json!({"base": 750_000}));
    assert_eq!(text_input["cost_mode"], "computed");
    assert_eq!(text_input["cost_mapping"], json!({}));
    assert_eq!(text_input["status"], "active");
    assert_eq!(text_input["mapping"]["always_missing"], false);
    assert!(!text_input["mapping"]["terms"]
        .as_array()
        .expect("mapping terms")
        .is_empty());

    let text_output = find_by(&alias_a["items"], "item_code", "text_output");
    assert_eq!(text_output["status"], "active");
    let constant_term = &text_output["mapping"]["terms"][0];
    assert_eq!(constant_term["value"]["kind"], "constant");
    assert_eq!(constant_term["value"]["numerator"], 7);

    let cache_read = find_by(&alias_a["items"], "item_code", "cache_read");
    assert_eq!(cache_read["status"], "disabled");

    let routes = alias_a["routes"].as_array().expect("routes");
    assert_eq!(routes.len(), 1);
    let route = &routes[0];
    assert_eq!(route["route_target_id"], ids.route_id.to_string());
    assert_eq!(route["version_id"], ids.version_id.to_string());
    assert_eq!(route["channel_id"], ids.channel_id.to_string());
    assert_eq!(route["upstream_model"], "upstream-a");
    assert_eq!(
        route["protocols"],
        json!(["openai_chat", "anthropic_messages", "deepseek_chat"])
    );
    assert_eq!(route["priority"], 10);
    assert_eq!(route["weight"], 20);
    assert_eq!(route["normalize_targets"], json!({}));
    assert!(route.get("transform").is_none());
    assert!(route.get("capabilities").is_none());

    // 映射：alias 覆盖 > 协议模板；vendor 协议回退到标准模板；7 标准协议键齐全。
    let mappings = alias_a["mappings_by_protocol"]
        .as_object()
        .expect("mappings_by_protocol");
    for protocol in [
        "openai_chat",
        "openai_responses",
        "anthropic_messages",
        "gemini_generate_content",
        "bedrock_converse",
        "openai_images",
        "openai_audio",
        "deepseek_chat",
    ] {
        assert!(
            mappings.contains_key(protocol),
            "missing mapping key {protocol}"
        );
    }
    let openai_chat = &mappings["openai_chat"];
    assert_eq!(openai_chat["text_output"], json!({"constant": 7}));
    let openai_template_input: Value = sqlx::query_scalar(
        "SELECT config FROM usage_mappings \
         WHERE protocol_code = 'openai_chat' AND alias_id IS NULL AND item_code = 'text_input'",
    )
    .fetch_one(&pool)
    .await
    .expect("openai template");
    assert_eq!(openai_chat["text_input"], openai_template_input);
    let anthropic = &mappings["anthropic_messages"];
    assert_eq!(anthropic["text_output"], json!({"constant": 7}));
    assert_eq!(anthropic["text_input"], json!("usage.input_tokens"));
    let deepseek = &mappings["deepseek_chat"];
    assert_eq!(deepseek["text_output"], json!({"constant": 7}));
    assert_eq!(deepseek["text_input"], openai_template_input);

    // 无价格表模型回退为空价格表。
    let no_price = find_by(&body["aliases"], "name", "alias-no-price");
    assert_eq!(no_price["currency"], "CNY");
    assert_eq!(no_price["tier_scheme"], json!({"levels": []}));
    assert_eq!(no_price["schedule"], json!({}));
    assert_eq!(no_price["items"], json!([]));

    // ---------- providers / channels / channel_keys ----------
    let acme = find_by(&body["providers"], "code", "acme");
    assert_eq!(acme["id"], ids.provider_id.to_string());
    assert_eq!(acme["name"], "Acme");
    assert_eq!(acme["status"], "active");
    let other = find_by(&body["providers"], "code", "other");
    assert_eq!(other["id"], ids.disabled_provider_id.to_string());
    assert_eq!(other["status"], "disabled");

    let channel = find_by(&body["channels"], "name", "Upstream A");
    assert_eq!(channel["id"], ids.channel_id.to_string());
    assert_eq!(channel["base_url"], "https://up.example/v1");
    assert_eq!(channel["weight"], 5);
    assert_eq!(channel["status"], "active");
    assert_eq!(
        channel["protocol_base_urls"],
        json!({
            "openai_chat": "https://up.example/v1",
            "anthropic_messages": "https://up.example/anthropic"
        })
    );
    assert_eq!(channel["auth_type"], "bearer");
    assert_eq!(channel["auth_header_name"], "X-Upstream-Key");
    assert_eq!(channel["auth_value_prefix"], "Token ");
    assert_eq!(
        channel["extra_headers"],
        json!([{"name": "x-custom", "value": "1"}])
    );
    let disabled_channel = find_by(&body["channels"], "name", "Upstream B");
    assert_eq!(disabled_channel["status"], "disabled");
    assert_eq!(disabled_channel["id"], ids.disabled_channel_id.to_string());

    let channel_key = find_by(&body["channel_keys"], "id", &ids.channel_key_id.to_string());
    assert_eq!(channel_key["channel_id"], ids.channel_id.to_string());
    assert_eq!(channel_key["label"], "primary");
    assert_eq!(channel_key["secret_ciphertext"], "v1:Y2lwaGVydGV4dA==");
    assert_eq!(channel_key["secret_last4"], "wxyz");
    assert_eq!(channel_key["status"], "active");
    assert_eq!(channel_key["weight"], 7);
    assert_eq!(channel_key["expires_at"], "2026-12-31T00:00:00Z");
    let disabled_channel_key = find_by(
        &body["channel_keys"],
        "id",
        &ids.disabled_channel_key_id.to_string(),
    );
    assert_eq!(disabled_channel_key["status"], "disabled");

    // ---------- virtual_keys（哈希 hex，无明文） ----------
    let key = find_by(&body["virtual_keys"], "id", &ids.key_id.to_string());
    assert_eq!(key["tenant_id"], ids.tenant_id.to_string());
    assert_eq!(key["created_by"], ids.user_id.to_string());
    assert_eq!(key["assigned_user_id"], ids.disabled_user_id.to_string());
    assert_eq!(key["name"], "key-a");
    assert_eq!(key["key_hash"], hex_lower(&ids.key_hash));
    assert_eq!(key["key_prefix"], "sk-mf-abc123");
    assert_eq!(key["prefix"], "sk-mf-abc123");
    assert_eq!(key["status"], "active");
    assert_eq!(key["approval_status"], "approved");
    assert_eq!(key["allowed_models"], json!(["gpt-a"]));
    assert_eq!(key["rpm_limit"], 60);
    assert_eq!(key["tpm_limit"], 100_000);
    assert!(key["expires_at"].is_null());
    let pending = find_by(&body["virtual_keys"], "id", &ids.pending_key_id.to_string());
    assert_eq!(pending["approval_status"], "pending");
    assert_eq!(pending["allowed_models"], json!([]));

    // ---------- tenants / users / billing_items / fx / holidays / settings ----------
    let tenant = find_by(&body["tenants"], "id", &ids.tenant_id.to_string());
    assert_eq!(tenant["status"], "active");
    let disabled_tenant = find_by(&body["tenants"], "id", &ids.disabled_tenant_id.to_string());
    assert_eq!(disabled_tenant["status"], "disabled");
    let tenant_rate_limits = body["tenant_rate_limits"]
        .as_array()
        .expect("tenant_rate_limits");
    assert_eq!(tenant_rate_limits.len(), 2);
    let tenant_rate = find_by(
        &body["tenant_rate_limits"],
        "id",
        &ids.tenant_rate_limit_id.to_string(),
    );
    assert_eq!(tenant_rate["tenant_id"], ids.tenant_id.to_string());
    assert_eq!(tenant_rate["alias_id"], Value::Null);
    assert_eq!(tenant_rate["rpm_limit"], 120);
    assert_eq!(tenant_rate["tpm_limit"], 50_000);
    let model_rate = find_by(
        &body["tenant_rate_limits"],
        "id",
        &ids.model_rate_limit_id.to_string(),
    );
    assert_eq!(model_rate["tenant_id"], ids.tenant_id.to_string());
    assert_eq!(model_rate["alias_id"], ids.alias_id.to_string());
    assert_eq!(model_rate["rpm_limit"], 30);
    assert_eq!(model_rate["tpm_limit"], 30_000);

    let user = find_by(&body["users"], "id", &ids.user_id.to_string());
    assert_eq!(user["tenant_id"], ids.tenant_id.to_string());
    assert_eq!(user["status"], "active");
    let disabled_user = find_by(&body["users"], "id", &ids.disabled_user_id.to_string());
    assert_eq!(disabled_user["status"], "disabled");

    let billing_items = body["billing_items"].as_array().expect("billing_items");
    assert_eq!(billing_items.len(), 19);
    let video = find_by(&body["billing_items"], "code", "video_output_tokens");
    assert_eq!(video["name"], "视频输出");
    assert_eq!(video["unit"], "token");
    assert_eq!(video["category"], "output");
    assert_eq!(video["status"], "active");

    let fx = &body["fx"];
    assert_eq!(fx.as_object().expect("fx object").len(), 1);
    let usd = &fx["USD"];
    assert_eq!(usd["base_currency"], "USD");
    assert_eq!(usd["quote_currency"], "CNY");
    assert_eq!(usd["market_rate"], "7.2000000000");
    assert_eq!(usd["markup_bp"], 300);
    assert_eq!(usd["effective_rate"], "7.4160000000");
    assert_eq!(usd["rate_id"], ids.new_fx_id.to_string());
    assert_ne!(usd["rate_id"], ids.old_fx_id.to_string());
    assert_eq!(usd["source"], "manual");
    assert_eq!(usd["fetched_at"], "2026-12-26T00:00:00Z");

    assert_eq!(
        body["holidays"],
        json!({"calendar": ["2026-01-01", "2026-10-01"]})
    );
    assert_eq!(
        body["settings"],
        json!({
            "fx_markup": {"default_bp": 300, "by_currency": {"USD": 250}},
            "fx_provider_url": "https://open.er-api.com/v6/latest/USD",
            "fx_refresh_seconds": 300,
            "fx_stale_seconds": 3600,
            "fx_manual_rates": {},
            "platform_rate_limit_enabled": true,
            "platform_default_rpm_limit": 100,
            "platform_default_tpm_limit": 1_000_000,
        })
    );

    // 不含任何明文密钥或哈希泄漏。
    let raw = serde_json::to_string(&body).expect("raw body");
    for forbidden in ["sk-mf-secret-1", "plain-secret"] {
        assert!(!raw.contains(forbidden), "body leaked {forbidden}");
    }

    // ---------- since_revision：304 语义 ----------
    let current_uri =
        format!("{SNAPSHOT_URI}?since_revision={expected_config}&since_fx_revision={expected_fx}");
    let response = send(&app, Method::GET, &current_uri, Some(GATEWAY_TOKEN), None).await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert!(body_empty(response).await.is_empty());

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={expected_config}:{expected_fx}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={expected_config}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

    let response = send(
        &app,
        Method::GET,
        &format!(
            "{SNAPSHOT_URI}?since_revision={expected_config}&since_fx_revision={}",
            expected_fx - 1
        ),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    for invalid in [
        format!("{SNAPSHOT_URI}?since_revision=abc"),
        format!("{SNAPSHOT_URI}?since_revision=-1"),
        format!("{SNAPSHOT_URI}?since_revision={expected_config}:bad"),
    ] {
        let response = send(&app, Method::GET, &invalid, Some(GATEWAY_TOKEN), None).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "uri={invalid}");
        assert_eq!(
            body_json(response).await["error"]["code"],
            "invalid_request"
        );
    }

    // ---------- 配置变更 → config_revision 递增（含 virtual_keys/tenants/users/holiday 触发器） ----------
    sqlx::query("UPDATE model_aliases SET description = 'changed' WHERE id = $1")
        .bind(ids.alias_id)
        .execute(&pool)
        .await
        .expect("update alias");
    let after_alias_change = latest_config_revision(&pool).await;
    assert!(after_alias_change > expected_config);

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={expected_config}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let changed = body_json(response).await;
    assert_eq!(changed["config_revision"], after_alias_change);
    assert_ne!(changed["snapshot_hash"], hash);
    assert_eq!(
        find_by(&changed["aliases"], "name", "alias-a")["description"],
        "changed"
    );

    // virtual_keys 更新触发 revision。
    sqlx::query("UPDATE virtual_keys SET status = 'disabled' WHERE id = $1")
        .bind(ids.key_id)
        .execute(&pool)
        .await
        .expect("disable key");
    let after_key = latest_config_revision(&pool).await;
    assert!(after_key > after_alias_change);
    // tenants 更新触发 revision。
    sqlx::query("UPDATE tenants SET contact_phone = '13800000000' WHERE id = $1")
        .bind(ids.tenant_id)
        .execute(&pool)
        .await
        .expect("update tenant");
    let after_tenant = latest_config_revision(&pool).await;
    assert!(after_tenant > after_key);
    // users 更新触发 revision。
    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = $1")
        .bind(ids.user_id)
        .execute(&pool)
        .await
        .expect("update user");
    let after_user = latest_config_revision(&pool).await;
    assert!(after_user > after_tenant);
    // holiday_calendar 更新触发 revision。
    sqlx::query("INSERT INTO holiday_calendar (date, name, timezone) VALUES ('2027-01-01', '元旦', 'Asia/Shanghai')")
        .execute(&pool)
        .await
        .expect("insert holiday");
    let after_holiday = latest_config_revision(&pool).await;
    assert!(after_holiday > after_user);

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={after_alias_change}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let after_triggers = body_json(response).await;
    assert_eq!(after_triggers["config_revision"], after_holiday);
    assert_eq!(
        after_triggers["holidays"]["calendar"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // ---------- 汇率变更 → fx_revision 递增；组合 cursor 可感知 ----------
    let third_fx_id = Uuid::new_v4();
    sqlx::raw_sql(&format!(
        "INSERT INTO fx_rates \
         (id, base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at, created_at) \
         VALUES ('{third_fx_id}', 'USD', 'CNY', 7.3000000000, 0, 7.3000000000, 'provider', \
                 '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')"
    ))
    .execute(&pool)
    .await
    .expect("fx third");
    sqlx::query("UPDATE fx_state SET revision = revision + 1, updated_at = now() WHERE id = 1")
        .execute(&pool)
        .await
        .expect("bump fx state revision");

    let new_fx_revision = latest_fx_revision(&pool).await;
    assert!(new_fx_revision > expected_fx);

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={after_holiday}&since_fx_revision={expected_fx}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let fx_changed = body_json(response).await;
    assert_eq!(fx_changed["fx_revision"], new_fx_revision);
    assert_eq!(fx_changed["config_revision"], after_holiday);
    assert_eq!(fx_changed["fx"]["USD"]["rate_id"], third_fx_id.to_string());
    assert_eq!(fx_changed["fx"]["USD"]["market_rate"], "7.3000000000");
    assert_eq!(fx_changed["fx"]["USD"]["markup_bp"], 0);

    let response = send(
        &app,
        Method::GET,
        &format!(
            "{SNAPSHOT_URI}?since_revision={after_holiday}&since_fx_revision={new_fx_revision}"
        ),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

    let response = send(
        &app,
        Method::GET,
        &format!("{SNAPSHOT_URI}?since_revision={after_holiday}:{new_fx_revision}"),
        Some(GATEWAY_TOKEN),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

    // schedule_id 关联的时段规则已解析为快照（而非原始 schedule_id）。
    assert_eq!(
        find_by(&fx_changed["aliases"], "name", "alias-a")["schedule"]["rules"][0]["key"],
        "peak"
    );
    let _ = ids.schedule_id;

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
