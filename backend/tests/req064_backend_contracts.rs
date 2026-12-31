//! 后端契约集成测试：门户公共配置与充值收款设置、充值备注、路由目标批量替换、
//! 渠道连通性测试、账单报表 CSV 导出。需要 PostgreSQL（MF_TEST_DATABASE_URL），未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use chrono::{Duration, SecondsFormat, Utc};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::str::FromStr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tower::ServiceExt;
use uuid::Uuid;

const JWT_SECRET: &str = "test-only-jwt-secret-0123456789abcdef";

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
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

async fn setup() -> Option<(PgPool, axum::Router, String, String)> {
    let maintenance = maintenance_url()?;
    let db_name = format!("mf_req064_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&maintenance)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(&maintenance)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    let state = isolated_state(&maintenance, &db_name);
    let app = build_app(state);
    Some((pool, app, maintenance, db_name))
}

async fn cleanup(maintenance: &str, pool: PgPool, db_name: &str) {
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

async fn create_tenant(pool: &PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ($1, $2) RETURNING id")
        .bind(format!("REQ064 {slug}"))
        .bind(slug)
        .fetch_one(pool)
        .await
        .expect("tenant")
}

async fn create_portal_user(
    pool: &PgPool,
    tenant_id: Uuid,
    email: &str,
    role: &str,
) -> (Uuid, String) {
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
    (user_id, issued.token)
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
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
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

async fn send_csv(app: &axum::Router, uri: &str, token: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    let builder = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let response = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("build request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body");
    (status, headers, bytes.to_vec())
}

fn rfc3339(value: chrono::DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[tokio::test]
async fn req064_recharge_settings_and_public_config() {
    let Some((pool, app, maintenance, db_name)) = setup().await else {
        eprintln!("skipping REQ-064 settings test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let token = issue_admin_token(&pool, "super064", "super_admin").await;

    let (status, config) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/auth/public-config",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{config}");
    assert_eq!(config["platform_name"], "模渡");
    assert_eq!(config["registration_enabled"], true);
    assert_eq!(config["invite_enabled"], true);
    assert_eq!(config["recharge_account_name"], "");
    assert_eq!(config["recharge_bank_name"], "");
    assert_eq!(config["recharge_account_number"], "");
    assert_eq!(config["recharge_instructions"], "");
    assert_eq!(config.as_object().expect("object").len(), 7);

    let (status, response) = send_json(
        &app,
        Method::PATCH,
        "/api/admin/v1/settings",
        Some(&token),
        Some(json!({
            "values": {
                "platform_name": "模渡测试",
                "portal_registration_enabled": false,
                "portal_invite_enabled": false,
                "recharge_account_name": "  模渡科技  ",
                "recharge_bank_name": "招商银行深圳分行",
                "recharge_account_number": "6225 0000 0000 0000",
                "recharge_instructions": "请转账后上传凭证"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let keys: Vec<&str> = response["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["key"].as_str().expect("key"))
        .collect();
    for key in [
        "recharge_account_name",
        "recharge_bank_name",
        "recharge_account_number",
        "recharge_instructions",
    ] {
        assert!(keys.contains(&key), "missing settings key {key}");
    }

    let (status, config) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/auth/public-config",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{config}");
    assert_eq!(config["platform_name"], "模渡测试");
    assert_eq!(config["registration_enabled"], false);
    assert_eq!(config["invite_enabled"], false);
    assert_eq!(config["recharge_account_name"], "模渡科技");
    assert_eq!(config["recharge_bank_name"], "招商银行深圳分行");
    assert_eq!(config["recharge_account_number"], "6225 0000 0000 0000");
    assert_eq!(config["recharge_instructions"], "请转账后上传凭证");
    assert_eq!(config.as_object().expect("object").len(), 7);

    let (status, body) = send_json(
        &app,
        Method::PATCH,
        "/api/admin/v1/settings",
        Some(&token),
        Some(json!({"values": {"recharge_bank_name": "行".repeat(129)}})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "invalid_request");

    cleanup(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req064_portal_recharge_remark_in_list_and_detail() {
    let Some((pool, app, maintenance, db_name)) = setup().await else {
        eprintln!("skipping REQ-064 recharge test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let tenant = create_tenant(&pool, "req064-recharge").await;
    let (_user, token) = create_portal_user(&pool, tenant, "owner064@example.local", "owner").await;

    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/portal/v1/recharge-orders",
        Some(&token),
        Some(json!({
            "amount": 100_000_000_i64,
            "transfer_ref": "TR-064",
            "remark": "  对公转账备注  ",
            "attachments": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let order_id = created["id"].as_str().expect("order id").to_owned();

    let (status, list) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/recharge-orders",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let item = &list["items"][0];
    assert_eq!(item["id"], order_id.as_str());
    assert_eq!(item["remark"], "对公转账备注");

    let (status, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/recharge-orders/{order_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["order"]["remark"], "对公转账备注");
    assert!(detail["attachments"]
        .as_array()
        .expect("attachments")
        .is_empty());

    cleanup(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req064_route_targets_batch_replace_diff_rollback_and_audit() {
    let Some((pool, app, maintenance, db_name)) = setup().await else {
        eprintln!("skipping REQ-064 route target batch test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let token = issue_admin_token(&pool, "admin064", "admin").await;
    let provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name) VALUES ('p064', 'P064') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("provider");
    let channel_a: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) VALUES ('c064-a', 'https://a.example.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel a");
    let channel_b: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) VALUES ('c064-b', 'https://b.example.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel b");
    let channel_c: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) VALUES ('c064-c', 'https://c.example.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel c");
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id) VALUES ('m064', $1) RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(&pool)
    .await
    .expect("alias");
    let version_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(&pool)
    .await
    .expect("version");

    let batch_uri = format!("/api/admin/v1/models/{alias_id}/targets/batch");
    let (status, body) = send_json(
        &app,
        Method::PUT,
        &batch_uri,
        Some(&token),
        Some(json!({
            "targets": [
                {
                    "channel_id": channel_a,
                    "upstream_model": "up-a",
                    "priority": 10,
                    "weight": 2,
                    "protocols": ["openai_chat"],
                    "normalize_targets": {"openai_chat": "openai_chat"}
                },
                {
                    "channel_id": channel_b,
                    "upstream_model": "up-b",
                    "priority": 20,
                    "weight": 1,
                    "protocols": ["openai_chat", "openai_responses"]
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    let target_a = items
        .iter()
        .find(|item| item["channel_id"] == channel_a.to_string())
        .expect("target a");
    let target_b = items
        .iter()
        .find(|item| item["channel_id"] == channel_b.to_string())
        .expect("target b");
    assert_eq!(target_a["version_id"], version_id.to_string());
    assert_eq!(
        target_a["normalize_targets"],
        json!({"openai_chat": "openai_chat"})
    );
    assert_eq!(target_b["normalize_targets"], json!({}));
    let target_a_id = target_a["id"].as_str().expect("target a id").to_owned();
    let target_b_id = target_b["id"].as_str().expect("target b id").to_owned();

    let audit_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_batch_replaced' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(alias_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("batch audit");
    assert_eq!(audit_detail["total"], 2);
    assert_eq!(
        audit_detail["created_ids"].as_array().map(Vec::len),
        Some(2)
    );

    // 差量替换：更新 A、保留并新增 C、删除 B；normalize_targets 省略按空对象处理。
    let (status, body) = send_json(
        &app,
        Method::PUT,
        &batch_uri,
        Some(&token),
        Some(json!({
            "version_id": version_id,
            "targets": [
                {
                    "id": target_a_id,
                    "channel_id": channel_a,
                    "upstream_model": "up-a2",
                    "priority": 5,
                    "weight": 3,
                    "protocols": ["openai_chat"]
                },
                {
                    "channel_id": channel_c,
                    "upstream_model": "up-c",
                    "priority": 15,
                    "weight": 1,
                    "protocols": ["openai_chat"]
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|item| item["id"] != target_b_id));
    let updated_a = items
        .iter()
        .find(|item| item["id"] == target_a_id)
        .expect("updated a");
    assert_eq!(updated_a["upstream_model"], "up-a2");
    assert_eq!(updated_a["priority"], 5);
    assert_eq!(updated_a["normalize_targets"], json!({}));
    assert!(items
        .iter()
        .any(|item| item["channel_id"] == channel_c.to_string()));

    let audit_detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_logs WHERE action = 'route_target_batch_replaced' \
         AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(alias_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("diff audit");
    assert_eq!(audit_detail["deleted_ids"], json!([target_b_id.clone()]));
    assert_eq!(audit_detail["updated_ids"], json!([target_a_id.clone()]));
    assert_eq!(
        audit_detail["created_ids"].as_array().map(Vec::len),
        Some(1)
    );

    // 重复目标 → 409 conflict，事务回滚不改写现有集合。
    let (status, body) = send_json(
        &app,
        Method::PUT,
        &batch_uri,
        Some(&token),
        Some(json!({
            "targets": [
                {"channel_id": channel_a, "upstream_model": "same", "priority": 1, "weight": 1, "protocols": ["openai_chat"]},
                {"channel_id": channel_a, "upstream_model": "SAME", "priority": 2, "weight": 1, "protocols": ["openai_chat"]}
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "conflict");

    // 目标 id 不属于该 alias/version → 404，并回滚同一事务里的删除/新增。
    let foreign_id = Uuid::new_v4();
    let (status, body) = send_json(
        &app,
        Method::PUT,
        &batch_uri,
        Some(&token),
        Some(json!({
            "targets": [
                {"id": target_a_id, "channel_id": channel_a, "upstream_model": "up-a3", "priority": 5, "weight": 3, "protocols": ["openai_chat"]},
                {"id": foreign_id, "channel_id": channel_b, "upstream_model": "up-x", "priority": 1, "weight": 1, "protocols": ["openai_chat"]}
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");

    let (status, listed) = send_json(
        &app,
        Method::GET,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let current = listed["items"].as_array().expect("current items");
    assert_eq!(current.len(), 2);
    let current_a = current
        .iter()
        .find(|item| item["id"] == target_a_id)
        .expect("current a");
    assert_eq!(current_a["upstream_model"], "up-a2");

    cleanup(&maintenance, pool, &db_name).await;
}

async fn spawn_mock_upstream() -> (String, Arc<Mutex<Vec<(String, Option<String>)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
    let addr = listener.local_addr().expect("local addr");
    let captured: Arc<Mutex<Vec<(String, Option<String>)>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let captured = Arc::clone(&captured_clone);
            tokio::spawn(async move {
                let mut buffer = vec![0u8; 4096];
                let Ok(read) = socket.read(&mut buffer).await else {
                    return;
                };
                let raw = String::from_utf8_lossy(&buffer[..read]).into_owned();
                let first_line = raw.lines().next().unwrap_or_default().to_owned();
                let authorization = raw.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("authorization")
                        .then(|| value.trim().to_owned())
                });
                let path = first_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_owned();
                captured.lock().await.push((path.clone(), authorization));
                let status_line = if path.starts_with("/auth") {
                    "HTTP/1.1 401 Unauthorized"
                } else if path.starts_with("/forbidden") {
                    "HTTP/1.1 403 Forbidden"
                } else {
                    "HTTP/1.1 200 OK"
                };
                let response =
                    format!("{status_line}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), captured)
}

#[tokio::test]
async fn req064_channel_connectivity_test_contract() {
    let Some((pool, app, maintenance, db_name)) = setup().await else {
        eprintln!("skipping REQ-064 channel test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let token = issue_admin_token(&pool, "admin064c", "admin").await;
    let (base_url, captured) = spawn_mock_upstream().await;

    let create_channel =
        |name: String, url: String, secret: Option<&'static str>, auth_type: &'static str| {
            let app = app.clone();
            let token = token.clone();
            async move {
                let mut auth_config = json!({"auth_type": auth_type});
                if auth_type == "service_account" {
                    auth_config["service_account_email"] =
                        json!("svc@example.iam.gserviceaccount.com");
                }
                let mut payload = json!({
                    "name": name,
                    "base_url": url,
                    "auth_config": auth_config
                });
                if let Some(secret) = secret {
                    payload["initial_secret"] = json!(secret);
                }
                let (status, body) = send_json(
                    &app,
                    Method::POST,
                    "/api/admin/v1/channels",
                    Some(&token),
                    Some(payload),
                )
                .await;
                assert_eq!(status, StatusCode::CREATED, "{body}");
                body["id"].as_str().expect("channel id").to_owned()
            }
        };

    let ok_id = create_channel(
        "mock-ok".to_owned(),
        format!("{base_url}/ok"),
        Some("sk-test-064-secret"),
        "bearer",
    )
    .await;
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{ok_id}/test"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["channel_id"], ok_id);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["http_status"], 200);
    assert!(body["latency_ms"].as_i64().is_some_and(|ms| ms >= 0));
    assert!(body["message"].as_str().expect("message").contains("200"));
    assert!(body.get("secret").is_none() && body.get("secret_ciphertext").is_none());
    {
        let requests = captured.lock().await;
        let initial = requests
            .iter()
            .find(|(path, _)| path == "/ok/models")
            .expect("ok models request captured");
        assert_eq!(
            initial.1.as_deref(),
            Some("Bearer sk-test-064-secret"),
            "bearer auth header must be sent"
        );
    }

    let auth_id = create_channel(
        "mock-auth".to_owned(),
        format!("{base_url}/auth"),
        Some("sk-test-064-bad"),
        "bearer",
    )
    .await;
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{auth_id}/test"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "auth_failed");
    assert_eq!(body["http_status"], 401);
    assert!(body["message"].as_str().expect("message").contains("401"));
    {
        let requests = captured.lock().await;
        assert!(
            requests
                .iter()
                .any(|(path, _)| path.as_str() == "/auth/models"),
            "connectivity test must GET /auth/models: {requests:?}"
        );
    }

    let no_key_id = create_channel(
        "mock-nokey".to_owned(),
        format!("{base_url}/ok"),
        None,
        "bearer",
    )
    .await;
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{no_key_id}/test"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "no_key");
    assert!(body["http_status"].is_null(), "{body}");
    assert_eq!(body["latency_ms"], 0);

    let service_account_id = create_channel(
        "mock-sa".to_owned(),
        format!("{base_url}/ok"),
        Some("sk-test-064-sa"),
        "service_account",
    )
    .await;
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{service_account_id}/test"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ok");
    assert_eq!(body["http_status"], 200);
    assert!(
        body["message"]
            .as_str()
            .expect("message")
            .contains("service_account"),
        "{body}"
    );
    {
        let requests = captured.lock().await;
        let service_requests: Vec<_> = requests
            .iter()
            .filter(|(path, _)| path == "/ok/models")
            .collect();
        assert!(service_requests
            .iter()
            .any(|(_, authorization)| authorization.is_none()));
    }

    let closed_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind closed");
    let closed_addr = closed_listener.local_addr().expect("closed addr");
    drop(closed_listener);
    let unreachable_id = create_channel(
        "mock-unreachable".to_owned(),
        format!("http://{closed_addr}/ok"),
        Some("sk-test-064-unreachable"),
        "bearer",
    )
    .await;
    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{unreachable_id}/test"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "unreachable");
    assert!(body["http_status"].is_null(), "{body}");
    assert!(!body["message"].as_str().expect("message").is_empty());

    let (status, body) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/channels/{}/test", Uuid::new_v4()),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    cleanup(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn req064_usage_report_csv_export_admin_and_portal() {
    let Some((pool, app, maintenance, db_name)) = setup().await else {
        eprintln!("skipping REQ-064 csv export test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let admin_token = issue_admin_token(&pool, "admin064u", "admin").await;
    let operations_token = issue_admin_token(&pool, "ops064u", "operations").await;
    let tenant = create_tenant(&pool, "req064-export").await;
    let (_owner, portal_token) =
        create_portal_user(&pool, tenant, "owner064u@example.local", "owner").await;
    let other_tenant = create_tenant(&pool, "req064-export-other").await;

    sqlx::query(
        "INSERT INTO usage_requests \
             (request_id, tenant_id, key_prefix, key_name, model, status, prompt_tokens, \
              completion_tokens, total_tokens, cost_micro, upstream_cost_micro, created_at) \
         VALUES ('req-064-a', $1, 'sk-a', 'Key A', 'gpt-4o', 'success', 100, 20, 120, 1500000, 500000, now()), \
                ('req-064-b', $1, 'sk-a', 'Key A', 'gpt-4o', 'success', 300, 60, 360, 2500000, 1000000, now()), \
                ('req-064-c', $2, 'sk-b', 'Key B', 'gpt-4o', 'success', 10, 2, 12, 9999999, 9999999, now())",
    )
    .bind(tenant)
    .bind(other_tenant)
    .execute(&pool)
    .await
    .expect("seed usage");

    let from = rfc3339(Utc::now() - Duration::hours(1));
    let to = rfc3339(Utc::now() + Duration::hours(1));

    let admin_uri = format!("/api/admin/v1/usage/report/export?group_by=model&from={from}&to={to}");
    let (status, headers, bytes) = send_csv(&app, &admin_uri, &admin_token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(
        headers
            .get("content-disposition")
            .and_then(|value| value.to_str().ok()),
        Some("attachment; filename=\"usage-report.csv\"")
    );
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "missing UTF-8 BOM");
    let text = String::from_utf8(bytes[3..].to_vec()).expect("utf8 csv");
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("租户,维度,请求数,输入Token,输出Token,总Token,消费金额(元),上游成本(元),毛利(元)")
    );
    let admin_rows: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    assert_eq!(admin_rows.len(), 1, "{admin_rows:?}");
    let admin_row = admin_rows[0];
    assert!(
        admin_row.contains(",gpt-4o,3,410,82,492,4.000000,1.500000,2.500000"),
        "{admin_row}"
    );

    let (status, _, bytes) = send_csv(
        &app,
        &format!("/api/admin/v1/usage/report/export?group_by=key&model=gpt-4o&from={from}&to={to}"),
        &admin_token,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(bytes[3..].to_vec()).expect("utf8 csv");
    let mut lines = text.lines();
    lines.next();
    let key_rows: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    assert_eq!(key_rows.len(), 2, "{key_rows:?}");
    assert!(key_rows
        .iter()
        .any(|row| row.contains(",Key A,2,400,80,480,4.000000")));
    assert!(key_rows
        .iter()
        .any(|row| row.contains(",Key B,1,10,2,12,9.999999")));

    // operations 无 billing_report:read，导出返回 403。
    let (status, body) =
        send_json(&app, Method::GET, &admin_uri, Some(&operations_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let portal_uri =
        format!("/api/portal/v1/usage/report/export?group_by=model&from={from}&to={to}");
    let (status, headers, bytes) = send_csv(&app, &portal_uri, &portal_token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(
        headers
            .get("content-disposition")
            .and_then(|value| value.to_str().ok()),
        Some("attachment; filename=\"usage-report.csv\"")
    );
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "missing UTF-8 BOM");
    let text = String::from_utf8(bytes[3..].to_vec()).expect("utf8 csv");
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("维度,请求数,输入Token,输出Token,总Token,消费金额(元)")
    );
    let portal_rows: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    assert_eq!(portal_rows, vec!["gpt-4o,2,400,80,480,4.000000"]);

    cleanup(&maintenance, pool, &db_name).await;
}
