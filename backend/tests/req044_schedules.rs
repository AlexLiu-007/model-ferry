//! REQ-044 后端集成测试：迁移 0032（时段规则库/种子/回填/去重/删除内嵌列/触发器/幂等）、
//! 时段规则 CRUD 与权限/审计/config_revisions、模型价格 schedule_id 引用与试算等价。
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
    let db_name = format!("mf_req044_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0032_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0032_billing_schedules.sql")).expect("read 0032")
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

async fn issue_token(pool: &PgPool, username: &str, role: &str) -> String {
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

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> axum::response::Response {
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

async fn body_json(response: axum::response::Response) -> Value {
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

fn find_line<'a>(charge: &'a Value, item_code: &str) -> &'a Value {
    charge["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .find(|line| line["item_code"] == item_code)
        .unwrap_or_else(|| panic!("missing line {item_code}"))
}

#[tokio::test]
async fn req044_migration_fresh_and_upgrade_backfill_idempotence() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-044 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };

    // ---------- 场景 A：1..31 旧数据 → 0032 升级回填 + 重跑幂等 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    let sql_0032 = migration_0032_sql();
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 31).await;

        sqlx::raw_sql(
            r#"
            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('deepseek-chat') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{"timezone":"Asia/Shanghai","rules":[
                {"key":"peak-am","when":{"days":"mon-fri","time":"09:00-12:00"},"multiplier_bp":10000},
                {"key":"off-peak","when":{},"multiplier_bp":5000}
            ]}'::jsonb FROM a;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('empty-sched') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{}'::jsonb FROM a;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('empty-rules') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{"rules":[]}'::jsonb FROM a;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('dup-a') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{"timezone":"Asia/Shanghai","rules":[
                {"key":"peak","when":{"days":"mon-fri","time":"09:00-12:00"},"multiplier_bp":10000},
                {"key":"off-peak","when":{},"multiplier_bp":5000}
            ]}'::jsonb FROM a;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('dup-b') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{"rules":[
                {"multiplier_bp":10000,"when":{"time":"09:00-12:00","days":"mon-fri"},"key":"peak"},
                {"multiplier_bp":5000,"when":{},"key":"off-peak"}
            ],"timezone":"Asia/Shanghai"}'::jsonb FROM a;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('tz-diff') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency, schedule)
            SELECT id, 'USD', '{"timezone":"UTC","rules":[
                {"key":"peak","when":{"days":"mon-fri","time":"09:00-12:00"},"multiplier_bp":10000},
                {"key":"off-peak","when":{},"multiplier_bp":5000}
            ]}'::jsonb FROM a;
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed legacy prices");

        sqlx::raw_sql(&sql_0032)
            .execute(&mut *connection)
            .await
            .expect("apply 0032");
        // 重跑 0032 必须幂等（不重复种子/回填、不报错）
        sqlx::raw_sql(&sql_0032)
            .execute(&mut *connection)
            .await
            .expect("re-apply 0032 is idempotent");

        // 表/列/索引/注释
        let schedule_column_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_prices' \
               AND column_name IN ('schedule', 'schedule_id')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("column count");
        assert_eq!(
            schedule_column_count, 1,
            "schedule dropped, schedule_id kept"
        );
        let schedule_nullable: String = sqlx::query_scalar(
            "SELECT is_nullable FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = 'model_prices' \
               AND column_name = 'schedule_id'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("schedule_id nullable");
        assert_eq!(schedule_nullable, "YES");
        let fk_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint \
             WHERE conrelid = 'public.model_prices'::regclass AND contype = 'f' \
               AND confrelid = 'public.billing_schedules'::regclass",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("fk count");
        assert_eq!(fk_count, 1);
        let unique_index: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_indexes \
             WHERE schemaname = 'public' AND tablename = 'billing_schedules' \
               AND indexname = 'billing_schedules_name_lower_key'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("unique index");
        assert_eq!(unique_index, 1);

        let table_comment: Option<String> = sqlx::query_scalar(
            "SELECT obj_description('public.billing_schedules'::regclass, 'pg_class')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("table comment");
        assert!(table_comment.is_some_and(|value| !value.is_empty()));
        for column in [
            "id",
            "name",
            "description",
            "timezone",
            "holiday_calendar",
            "rules",
            "created_by",
            "updated_by",
            "created_at",
            "updated_at",
        ] {
            assert_column_comment(&mut connection, "billing_schedules", column).await;
        }
        assert_column_comment(&mut connection, "model_prices", "schedule_id").await;

        // 种子：DeepSeek 分时（工作日高峰），规则 3 条且无 holiday 条件
        let seed_rules: Value = sqlx::query_scalar(
            "SELECT rules FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("seed rules");
        let rules = seed_rules.as_array().expect("seed rules array");
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0]["key"], "peak-am");
        assert_eq!(rules[0]["when"]["days"], "mon-fri");
        assert_eq!(rules[0]["when"]["time"], json!(["09:00-12:00"]));
        assert_eq!(rules[0]["multiplier_bp"], 10000);
        assert_eq!(rules[1]["key"], "peak-pm");
        assert_eq!(rules[1]["when"]["time"], json!(["14:00-18:00"]));
        assert_eq!(rules[1]["multiplier_bp"], 10000);
        assert_eq!(rules[2]["key"], "off-peak");
        assert_eq!(rules[2]["when"], json!({}));
        assert_eq!(rules[2]["multiplier_bp"], 5000);
        assert!(rules
            .iter()
            .all(|rule| rule["when"].get("holiday").is_none()));
        let seed_meta: (String, String) = sqlx::query_as(
            "SELECT timezone, holiday_calendar FROM billing_schedules \
             WHERE name = 'DeepSeek 分时（工作日高峰）'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("seed meta");
        assert_eq!(seed_meta.0, "Asia/Shanghai");
        assert_eq!(seed_meta.1, "");

        // 回填：种子 + 3 条去重规则（deepseek-chat / dup-a(合并 dup-b) / tz-diff）
        let total_schedules: i64 = sqlx::query_scalar("SELECT count(*) FROM billing_schedules")
            .fetch_one(&mut *connection)
            .await
            .expect("schedule count");
        assert_eq!(total_schedules, 4);
        let seed_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM billing_schedules WHERE lower(name) = lower('DeepSeek 分时（工作日高峰）')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("seed count");
        assert_eq!(seed_count, 1);

        let rows: Vec<(String, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT a.name, p.schedule_id, s.name \
             FROM model_prices p \
             JOIN model_aliases a ON a.id = p.alias_id \
             LEFT JOIN billing_schedules s ON s.id = p.schedule_id \
             ORDER BY a.name",
        )
        .fetch_all(&mut *connection)
        .await
        .expect("backfilled prices");
        let by_alias = |alias: &str| {
            rows.iter()
                .find(|row| row.0 == alias)
                .unwrap_or_else(|| panic!("missing alias {alias}"))
        };
        let deepseek = by_alias("deepseek-chat");
        assert!(deepseek.1.is_some());
        assert_eq!(deepseek.2.as_deref(), Some("模型 deepseek-chat 时段规则"));
        let dup_a = by_alias("dup-a");
        let dup_b = by_alias("dup-b");
        assert!(dup_a.1.is_some());
        assert_eq!(dup_a.1, dup_b.1, "identical schedules must be deduplicated");
        assert_eq!(dup_a.2.as_deref(), Some("模型 dup-a 时段规则"));
        let tz_diff = by_alias("tz-diff");
        assert!(tz_diff.1.is_some());
        assert_ne!(tz_diff.1, dup_a.1, "different timezone must not merge");
        assert_eq!(tz_diff.2.as_deref(), Some("模型 tz-diff 时段规则"));
        assert_eq!(by_alias("empty-sched").1, None);
        assert_eq!(by_alias("empty-rules").1, None);

        let tz_diff_rows: (String, String, Value) = sqlx::query_as(
            "SELECT timezone, holiday_calendar, rules FROM billing_schedules WHERE id = $1",
        )
        .bind(tz_diff.1.expect("tz diff schedule id"))
        .fetch_one(&mut *connection)
        .await
        .expect("tz diff schedule");
        assert_eq!(tz_diff_rows.0, "UTC");
        assert_eq!(tz_diff_rows.1, "");
        assert_eq!(tz_diff_rows.2.as_array().unwrap().len(), 2);

        // lower(name) 唯一
        let duplicate_name = sqlx::query(
            "INSERT INTO billing_schedules (name) VALUES ('deepseek 分时（工作日高峰）')",
        )
        .execute(&mut *connection)
        .await;
        assert!(duplicate_name.is_err());

        // config_revisions 触发器：白名单允许 billing_schedules
        let created_id: Uuid = sqlx::query_scalar(
            "INSERT INTO billing_schedules (name, rules) \
             VALUES ('触发器探测', '[{\"when\":{},\"multiplier_bp\":10000}]'::jsonb) RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("insert probe schedule");
        let revision: (String, String) = sqlx::query_as(
            "SELECT table_name, op FROM config_revisions \
             WHERE table_name = 'billing_schedules' AND row_id = $1",
        )
        .bind(created_id.to_string())
        .fetch_one(&mut *connection)
        .await
        .expect("billing_schedules revision");
        assert_eq!(
            revision,
            ("billing_schedules".to_owned(), "insert".to_owned())
        );
        sqlx::query("UPDATE billing_schedules SET description = '改' WHERE id = $1")
            .bind(created_id)
            .execute(&mut *connection)
            .await
            .expect("update probe");
        sqlx::query("DELETE FROM billing_schedules WHERE id = $1")
            .bind(created_id)
            .execute(&mut *connection)
            .await
            .expect("delete probe");
        let ops: Vec<String> = sqlx::query_scalar(
            "SELECT op FROM config_revisions \
             WHERE table_name = 'billing_schedules' ORDER BY id ASC",
        )
        .fetch_all(&mut *connection)
        .await
        .expect("probe revisions");
        assert_eq!(ops, vec!["insert", "update", "delete"]);

        // 既有 model_prices 触发器保留
        let trigger_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_trigger \
             WHERE tgrelid = 'public.model_prices'::regclass AND NOT tgisinternal \
               AND tgname = 'trg_model_prices_config_revision'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("model_prices trigger");
        assert_eq!(trigger_count, 1);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- 场景 B：全新库内嵌迁移器 1..32 连续执行 + 重复执行幂等 ----------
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
    assert_eq!(latest_version, 34);
    let seed_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh seed count");
    assert_eq!(seed_count, 1);
    // 0033 更新后的种子：仅高峰 2 条 ×2，无 off-peak。
    let seed_rules: Value = sqlx::query_scalar(
        "SELECT rules FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh seed rules");
    let fresh_rules = seed_rules.as_array().expect("fresh seed rules array");
    assert_eq!(fresh_rules.len(), 2);
    assert_eq!(fresh_rules[0]["key"], "peak-am");
    assert_eq!(fresh_rules[0]["multiplier_bp"], 20000);
    assert_eq!(fresh_rules[1]["key"], "peak-pm");
    assert_eq!(fresh_rules[1]["multiplier_bp"], 20000);
    assert!(fresh_rules.iter().all(|rule| rule["key"] != "off-peak"));
    let schedule_column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'model_prices' AND column_name = 'schedule'",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh schedule column");
    assert_eq!(schedule_column, 0);
    let schedule_id_column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'model_prices' AND column_name = 'schedule_id'",
    )
    .fetch_one(&pool)
    .await
    .expect("fresh schedule_id column");
    assert_eq!(schedule_id_column, 1);
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req044_billing_schedules_crud_permissions_audit_and_references() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-044 schedules API test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let super_token = issue_token(&pool, "super044", "super_admin").await;
    let admin_token = issue_token(&pool, "admin044", "admin").await;
    let base = "/api/admin/v1/billing-schedules";

    // 未登录 401
    let response = send(&app, Method::GET, base, None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // GET 列表（任意 admin）：含种子规则
    let response = send(&app, Method::GET, base, Some(&admin_token), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let list = body_json(response).await;
    let items = list["items"].as_array().expect("items");
    let seed = items
        .iter()
        .find(|item| item["name"] == "DeepSeek 分时（工作日高峰）")
        .expect("seed schedule in list");
    assert_eq!(seed["timezone"], "Asia/Shanghai");
    assert_eq!(seed["holiday_calendar"], "");
    assert_eq!(seed["used_by_count"], 0);
    assert_eq!(seed["rules"].as_array().unwrap().len(), 2);
    assert_eq!(seed["rules"][0]["key"], "peak-am");
    assert_eq!(seed["rules"][0]["multiplier_bp"], 20000);
    assert_eq!(seed["rules"][1]["key"], "peak-pm");
    assert_eq!(seed["rules"][1]["multiplier_bp"], 20000);
    assert!(seed["rules"]
        .as_array()
        .unwrap()
        .iter()
        .all(|rule| rule["key"] != "off-peak"));
    let seed_id = seed["id"].as_str().expect("seed id").to_owned();
    let names: Vec<&str> = items
        .iter()
        .map(|item| item["name"].as_str().unwrap_or(""))
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "list ordered by name");

    // 普通 admin 写操作 403
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&admin_token),
        Some(&json!({"name": "x", "rules": [{"when": {}, "multiplier_bp": 10000}]})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{seed_id}"),
        Some(&admin_token),
        Some(&json!({"description": "x"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = send(
        &app,
        Method::DELETE,
        &format!("{base}/{seed_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // POST 校验失败矩阵
    for (label, payload, expected_code) in [
        (
            "empty_rules",
            json!({"name": "规则", "rules": []}),
            "invalid_schedule",
        ),
        (
            "rules_not_array",
            json!({"name": "规则", "rules": {"when": {}}}),
            "invalid_schedule",
        ),
        (
            "multiplier_too_big",
            json!({"name": "规则", "rules": [{"when": {}, "multiplier_bp": 1000001}]}),
            "invalid_schedule",
        ),
        (
            "multiplier_negative",
            json!({"name": "规则", "rules": [{"when": {}, "multiplier_bp": -1}]}),
            "invalid_schedule",
        ),
        (
            "bad_days",
            json!({"name": "规则", "rules": [{"when": {"days": "mon-funday"}, "multiplier_bp": 10000}, {"when": {}, "multiplier_bp": 10000}]}),
            "invalid_schedule",
        ),
        (
            "bad_time",
            json!({"name": "规则", "rules": [{"when": {"time": "25:00-01:00"}, "multiplier_bp": 10000}, {"when": {}, "multiplier_bp": 10000}]}),
            "invalid_schedule",
        ),
        (
            "bad_holiday",
            json!({"name": "规则", "rules": [{"when": {"holiday": "always"}, "multiplier_bp": 10000}, {"when": {}, "multiplier_bp": 10000}]}),
            "invalid_schedule",
        ),
        (
            "unknown_when_key",
            json!({"name": "规则", "rules": [{"when": {"foo": 1}, "multiplier_bp": 10000}, {"when": {}, "multiplier_bp": 10000}]}),
            "invalid_schedule",
        ),
    ] {
        let response = send(&app, Method::POST, base, Some(&super_token), Some(&payload)).await;
        let status = response.status();
        let body = body_json(response).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}");
        assert_eq!(body["error"]["code"], expected_code, "{label}");
    }
    // 重名（忽略大小写）409
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&json!({"name": "deepseek 分时（工作日高峰）", "rules": [{"when": {}, "multiplier_bp": 10000}]})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "schedule_name_exists"
    );
    for payload in [
        json!({"name": "   ", "rules": [{"when": {}, "multiplier_bp": 10000}]}),
        json!({"name": "名".repeat(65), "rules": [{"when": {}, "multiplier_bp": 10000}]}),
        json!({"name": "时区空", "timezone": "", "rules": [{"when": {}, "multiplier_bp": 10000}]}),
        json!({"name": "时区空白", "timezone": "Asia Shanghai", "rules": [{"when": {}, "multiplier_bp": 10000}]}),
        json!({"name": "时区长", "timezone": "a/".repeat(33), "rules": [{"when": {}, "multiplier_bp": 10000}]}),
        json!({"name": "节假日长", "holiday_calendar": "c".repeat(33), "rules": [{"when": {}, "multiplier_bp": 10000}]}),
    ] {
        let response = send(&app, Method::POST, base, Some(&super_token), Some(&payload)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            body_json(response).await["error"]["code"],
            "invalid_request"
        );
    }

    // POST 创建成功
    let revisions_before = count(
        &pool,
        "SELECT count(*) FROM config_revisions WHERE table_name = 'billing_schedules'",
    )
    .await;
    let create_body = json!({
        "name": "夜间折扣",
        "description": "工作日夜间 8 折",
        "timezone": "Asia/Shanghai",
        "holiday_calendar": "CN",
        "rules": [
            {"key": "night", "when": {"days": "mon-fri", "time": "22:00-06:00"}, "multiplier_bp": 8000},
            {"key": "default", "when": {}, "multiplier_bp": 10000}
        ]
    });
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&create_body),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = body_json(response).await;
    let created_id = created["id"].as_str().expect("created id").to_owned();
    assert_eq!(created["name"], "夜间折扣");
    assert_eq!(created["description"], "工作日夜间 8 折");
    assert_eq!(created["timezone"], "Asia/Shanghai");
    assert_eq!(created["holiday_calendar"], "CN");
    assert_eq!(created["used_by_count"], 0);
    assert_eq!(created["rules"].as_array().unwrap().len(), 2);
    assert!(created["created_at"].is_string());
    assert!(created["updated_at"].is_string());

    // 重名（trim 后相同）409
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&json!({"name": " 夜间折扣 ", "rules": [{"when": {}, "multiplier_bp": 10000}]})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "schedule_name_exists"
    );

    // 审计 + config_revisions
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE target_type = 'billing_schedule' ORDER BY id ASC",
    )
    .fetch_all(&pool)
    .await
    .expect("audit actions");
    assert_eq!(audit_actions, vec!["billing_schedule.create"]);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM config_revisions WHERE table_name = 'billing_schedules'"
        )
        .await,
        revisions_before + 1
    );

    // PATCH 成功：改名/规则/时区/节假日/描述
    let patch_body = json!({
        "name": "夜间折扣-改",
        "description": "改后描述",
        "timezone": "UTC",
        "holiday_calendar": "",
        "rules": [
            {"key": "night", "when": {"time": ["22:00-06:00"]}, "multiplier_bp": 7000},
            {"key": "peak-b", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 12000}
        ]
    });
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&patch_body),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let patched = body_json(response).await;
    assert_eq!(patched["name"], "夜间折扣-改");
    assert_eq!(patched["description"], "改后描述");
    assert_eq!(patched["timezone"], "UTC");
    assert_eq!(patched["holiday_calendar"], "");
    assert_eq!(patched["rules"].as_array().unwrap().len(), 2);
    assert_eq!(patched["rules"][0]["multiplier_bp"], 7000);
    assert_eq!(patched["rules"][1]["when"]["days"], "mon-fri");

    // PATCH 改成已有名称（忽略大小写）409
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&json!({"name": "deepseek 分时（工作日高峰）"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "schedule_name_exists"
    );

    // PATCH 非法 rules / 时区 / 空 body / 未知字段 / 不存在
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&json!({"rules": [{"when": {}, "multiplier_bp": 1000001}]})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_schedule"
    );
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&json!({"timezone": ""})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&json!({})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        Some(&json!({"unknown": 1})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/{}", Uuid::new_v4()),
        Some(&super_token),
        Some(&json!({"description": "x"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = send(
        &app,
        Method::PATCH,
        &format!("{base}/not-a-uuid"),
        Some(&super_token),
        Some(&json!({"description": "x"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // DELETE 不存在 404
    let response = send(
        &app,
        Method::DELETE,
        &format!("{base}/{}", Uuid::new_v4()),
        Some(&super_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // 被 model_prices 引用 → 409 schedule_in_use（message 含数量）
    let alias_id: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('sched-ref') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("alias");
    let alias_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(&pool)
    .await
    .expect("alias version");
    sqlx::query(
        "INSERT INTO model_prices (alias_id, version_id, currency, schedule_id) \
         VALUES ($1, $2, 'USD', $3)",
    )
    .bind(alias_id)
    .bind(alias_version)
    .bind(Uuid::parse_str(&created_id).expect("uuid"))
    .execute(&pool)
    .await
    .expect("referencing price");
    let response = send(
        &app,
        Method::DELETE,
        &format!("{base}/{created_id}"),
        Some(&super_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "schedule_in_use");
    let message = body["error"]["message"].as_str().expect("message");
    assert!(
        message.contains('1'),
        "message should contain count: {message}"
    );
    let still_there: i64 =
        sqlx::query_scalar("SELECT count(*) FROM billing_schedules WHERE id = $1")
            .bind(Uuid::parse_str(&created_id).expect("uuid"))
            .fetch_one(&pool)
            .await
            .expect("still there");
    assert_eq!(still_there, 1);

    // 无兜底规则：仅高峰 2 条（最后一条带条件）与仅 1 条高峰均可创建。
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&json!({
            "name": "仅高峰两条",
            "rules": [
                {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000},
                {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
            ]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let peak_only = body_json(response).await;
    assert_eq!(peak_only["rules"].as_array().unwrap().len(), 2);
    assert_eq!(
        peak_only["rules"][1]["when"]["time"],
        json!(["14:00-18:00"])
    );
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&json!({
            "name": "仅高峰一条",
            "rules": [
                {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000}
            ]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        body_json(response).await["rules"].as_array().unwrap().len(),
        1
    );

    // 未被引用的规则可删除 → 204，并写审计/配置版本
    let response = send(
        &app,
        Method::POST,
        base,
        Some(&super_token),
        Some(&json!({"name": "待删除规则", "rules": [{"when": {}, "multiplier_bp": 10000}]})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let removable_id = body_json(response).await["id"]
        .as_str()
        .expect("removable id")
        .to_owned();
    let response = send(
        &app,
        Method::DELETE,
        &format!("{base}/{removable_id}"),
        Some(&super_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM billing_schedules WHERE id = $1")
        .bind(Uuid::parse_str(&removable_id).expect("uuid"))
        .fetch_one(&pool)
        .await
        .expect("remaining");
    assert_eq!(remaining, 0);
    let delete_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'billing_schedule.delete'",
    )
    .fetch_one(&pool)
    .await
    .expect("delete audit");
    assert_eq!(delete_audit, 1);
    let delete_revision: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM config_revisions \
         WHERE table_name = 'billing_schedules' AND op = 'delete' AND row_id = $1",
    )
    .bind(&removable_id)
    .fetch_one(&pool)
    .await
    .expect("delete revision");
    assert_eq!(delete_revision, 1);
    let update_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'billing_schedule.update'",
    )
    .fetch_one(&pool)
    .await
    .expect("update audit");
    assert_eq!(update_audit, 1);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req044_price_schedule_reference_and_preview_equivalence() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-044 price schedule test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, app, maintenance, db_name) = setup().await;
    let super_token = issue_token(&pool, "super044p", "super_admin").await;
    let admin_token = issue_token(&pool, "admin044p", "admin").await;

    // 种子规则 id
    let seed_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
    )
    .fetch_one(&pool)
    .await
    .expect("seed schedule");
    // 自定义规则 B
    let response = send(
        &app,
        Method::POST,
        "/api/admin/v1/billing-schedules",
        Some(&super_token),
        Some(&json!({
            "name": "统一八折",
            "timezone": "Asia/Shanghai",
            "rules": [{"key": "all-day", "when": {}, "multiplier_bp": 8000}]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let schedule_b_id = body_json(response).await["id"]
        .as_str()
        .expect("b id")
        .to_owned();

    // 别名 + 汇率（用于试算）
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name) VALUES ('sched-preview') RETURNING id",
    )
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
    .expect("sched-preview v1");
    sqlx::query(
        "INSERT INTO fx_rates (base_currency, quote_currency, market_rate, markup_bp, effective_rate, source) \
         VALUES ('USD', 'CNY', 7.0000000000, 0, 7.0000000000, 'provider')",
    )
    .execute(&pool)
    .await
    .expect("fx rate");

    // 创建价格引用种子规则
    let response = send(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        Some(&super_token),
        Some(&json!({
            "alias_id": alias_id,
            "currency": "USD",
            "schedule_id": seed_id,
            "items": [
                {"item_code": "text_input", "per_units": 1000000,
                 "prices": {"default": 1000000}, "cost_prices": {"default": 0}}
            ]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = body_json(response).await;
    let price_id = created["id"].as_str().expect("price id").to_owned();
    assert_eq!(created["schedule_id"], seed_id.to_string());
    assert_eq!(created["schedule_name"], "DeepSeek 分时（工作日高峰）");
    assert_eq!(created["schedule"]["timezone"], "Asia/Shanghai");
    assert_eq!(created["schedule"]["holiday_calendar"], "");
    assert_eq!(created["schedule"]["rules"].as_array().unwrap().len(), 2);

    // GET 列表 / 详情返回规则名与解析 schedule
    let response = send(
        &app,
        Method::GET,
        "/api/admin/v1/models/prices?keyword=sched-preview",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let listed = body_json(response).await;
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["items"][0]["schedule_id"], seed_id.to_string());
    assert_eq!(
        listed["items"][0]["schedule_name"],
        "DeepSeek 分时（工作日高峰）"
    );
    assert_eq!(listed["items"][0]["schedule"]["rules"][0]["key"], "peak-am");
    let response = send(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let found = body_json(response).await;
    assert_eq!(found["schedule_id"], seed_id.to_string());
    assert_eq!(found["schedule_name"], "DeepSeek 分时（工作日高峰）");

    // PATCH 切换到规则 B
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&super_token),
        Some(&json!({"schedule_id": schedule_b_id})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let switched = body_json(response).await;
    assert_eq!(switched["schedule_id"], schedule_b_id);
    assert_eq!(switched["schedule_name"], "统一八折");
    assert_eq!(switched["schedule"]["rules"][0]["key"], "all-day");

    // PATCH schedule_id: null 清除
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&super_token),
        Some(&json!({"schedule_id": null})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let cleared = body_json(response).await;
    assert_eq!(cleared["schedule_id"], Value::Null);
    assert_eq!(cleared["schedule_name"], Value::Null);
    assert_eq!(cleared["schedule"], json!({}));

    // PATCH 缺省 schedule_id 保持不变；再切回种子规则
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&super_token),
        Some(&json!({"schedule_id": seed_id})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body_json(response).await["schedule_id"],
        seed_id.to_string()
    );
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&super_token),
        Some(&json!({"currency": "USD"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let kept = body_json(response).await;
    assert_eq!(kept["schedule_id"], seed_id.to_string());
    assert_eq!(kept["schedule_name"], "DeepSeek 分时（工作日高峰）");

    // PATCH 不存在的 schedule_id → 400 schedule_not_found，原值不变
    let missing = Uuid::new_v4();
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&super_token),
        Some(&json!({"schedule_id": missing})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "schedule_not_found"
    );
    let response = send(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/prices/{price_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(
        body_json(response).await["schedule_id"],
        seed_id.to_string()
    );

    // 内嵌 schedule 请求 → 400 invalid_request（含迁移提示）；不存在的 schedule_id 创建 → schedule_not_found
    let alias_embedded: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name) VALUES ('embedded-sched') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("alias embedded");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(alias_embedded)
    .execute(&pool)
    .await
    .expect("embedded-sched v1");
    let response = send(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        Some(&super_token),
        Some(&json!({
            "alias_id": alias_embedded,
            "schedule": {"rules": [{"when": {}, "multiplier_bp": 5000}]},
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "invalid_request");
    assert!(body["error"]["message"]
        .as_str()
        .expect("message")
        .contains("schedule_id"));
    let response = send(
        &app,
        Method::POST,
        "/api/admin/v1/models/prices",
        Some(&super_token),
        Some(&json!({
            "alias_id": alias_embedded,
            "schedule_id": missing,
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "schedule_not_found"
    );

    // 审计 payload 含 schedule_id / schedule_name
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'model_price_created' AND target_id = $1",
    )
    .bind(&price_id)
    .fetch_one(&pool)
    .await
    .expect("created audit detail");
    assert_eq!(detail["schedule_id"], seed_id.to_string());
    assert_eq!(detail["schedule_name"], "DeepSeek 分时（工作日高峰）");
    let kept_seed_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action = 'model_price_updated' AND target_id = $1 \
           AND detail->>'schedule_id' = $2 AND detail->>'schedule_name' = 'DeepSeek 分时（工作日高峰）'",
    )
    .bind(&price_id)
    .bind(seed_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("updated audit seed count");
    assert!(kept_seed_audits >= 2);
    let switched_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action = 'model_price_updated' AND target_id = $1 \
           AND detail->>'schedule_id' = $2 AND detail->>'schedule_name' = '统一八折'",
    )
    .bind(&price_id)
    .bind(&schedule_b_id)
    .fetch_one(&pool)
    .await
    .expect("updated audit b count");
    assert!(switched_audits >= 1);
    let cleared_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action = 'model_price_updated' AND target_id = $1 \
           AND detail->'schedule_id' = 'null'::jsonb",
    )
    .bind(&price_id)
    .fetch_one(&pool)
    .await
    .expect("updated audit cleared count");
    assert!(cleared_audits >= 1);

    // 试算：高峰/空闲/周末倍率来自规则库
    let usage = json!({
        "prompt_tokens": 1000,
        "prompt_tokens_details": {
            "text_tokens": 1000,
            "cached_tokens": 0,
            "image_tokens": 0,
            "audio_tokens": 0
        }
    });
    let preview = |requested_at: &'static str| {
        let app = app.clone();
        let admin_token = admin_token.clone();
        let usage = usage.clone();
        async move {
            let response = send(
                &app,
                Method::POST,
                "/api/admin/v1/billing/preview",
                Some(&admin_token),
                Some(&json!({
                    "alias_id": alias_id,
                    "usage": usage,
                    "requested_at": requested_at
                })),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            body_json(response).await
        }
    };
    let peak_am = preview("2026-01-05T10:00:00+08:00").await;
    assert_eq!(peak_am["schedule_rule_key"], "peak-am");
    assert_eq!(
        find_line(&peak_am["charge"], "text_input")["time_multiplier_bp"],
        20000
    );
    assert_eq!(
        find_line(&peak_am["charge"], "text_input")["amount_pricing_micro"],
        2000
    );
    let peak_pm = preview("2026-01-05T15:00:00+08:00").await;
    assert_eq!(peak_pm["schedule_rule_key"], "peak-pm");
    assert_eq!(
        find_line(&peak_pm["charge"], "text_input")["time_multiplier_bp"],
        20000
    );
    assert_eq!(
        find_line(&peak_pm["charge"], "text_input")["amount_pricing_micro"],
        2000
    );
    // 非高峰/周末未命中任何规则 → 基础价 1×。
    let off_peak = preview("2026-01-05T13:00:00+08:00").await;
    assert_eq!(off_peak["schedule_rule_key"], Value::Null);
    assert_eq!(
        find_line(&off_peak["charge"], "text_input")["time_multiplier_bp"],
        10000
    );
    assert_eq!(
        find_line(&off_peak["charge"], "text_input")["amount_pricing_micro"],
        1000
    );
    let weekend = preview("2026-01-03T10:00:00+08:00").await;
    assert_eq!(weekend["schedule_rule_key"], Value::Null);
    assert_eq!(
        find_line(&weekend["charge"], "text_input")["time_multiplier_bp"],
        10000
    );
    assert_eq!(
        find_line(&weekend["charge"], "text_input")["amount_pricing_micro"],
        1000
    );

    // 被引用规则删除 → 409 schedule_in_use（含数量）
    let response = send(
        &app,
        Method::DELETE,
        &format!("/api/admin/v1/billing-schedules/{seed_id}"),
        Some(&super_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "schedule_in_use");
    assert!(body["error"]["message"]
        .as_str()
        .expect("message")
        .contains('1'));

    // 修改被引用规则立即影响试算（无兜底仅 2 条高峰：peak-am 上调为 30000bp）
    let response = send(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/billing-schedules/{seed_id}"),
        Some(&super_token),
        Some(&json!({
            "rules": [
                {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 30000},
                {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
            ]
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let peak_updated = preview("2026-01-05T10:00:00+08:00").await;
    assert_eq!(peak_updated["schedule_rule_key"], "peak-am");
    assert_eq!(
        find_line(&peak_updated["charge"], "text_input")["time_multiplier_bp"],
        30000
    );
    assert_eq!(
        find_line(&peak_updated["charge"], "text_input")["amount_pricing_micro"],
        3000
    );
    let off_peak_updated = preview("2026-01-05T13:00:00+08:00").await;
    assert_eq!(off_peak_updated["schedule_rule_key"], Value::Null);
    assert_eq!(
        find_line(&off_peak_updated["charge"], "text_input")["amount_pricing_micro"],
        1000
    );

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
