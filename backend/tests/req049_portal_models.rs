//! REQ-049 后端集成测试：门户模型接口扩展（provider_id/provider_name/protocols）与 provider_id 过滤。
//! 覆盖协议并集去重与白名单稳定顺序、多路由、仅统计 active 版本路由、供应商字段与改名同步、
//! provider_id 过滤命中/空/非法 UUID 400、不存在的供应商 200 空列表、门户鉴权不变。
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
use sqlx::PgPool;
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

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req049_{label}_{}", Uuid::new_v4().simple());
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

async fn issue_portal_token_for_role(
    pool: &PgPool,
    tenant_id: Uuid,
    email: &str,
    role: &str,
) -> String {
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

async fn create_provider(app: &axum::Router, token: &str, code: &str, name: &str) -> String {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/providers",
        token,
        Some(json!({"code": code, "name": name})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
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
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().expect("channel id").to_owned()
}

async fn create_model(app: &axum::Router, token: &str, provider_id: &str, body: Value) -> Value {
    let mut payload = body;
    payload["provider_id"] = json!(provider_id);
    let (status, created) = send_json(
        app,
        Method::POST,
        "/api/admin/v1/models",
        token,
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

async fn create_target(app: &axum::Router, token: &str, alias_id: &str, payload: Value) -> Value {
    let (status, created) = send_json(
        app,
        Method::POST,
        &format!("/api/admin/v1/models/{alias_id}/targets"),
        token,
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

fn portal_names(portal: &Value) -> Vec<&str> {
    portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect()
}

fn find_portal_item<'a>(portal: &'a Value, name: &str) -> &'a Value {
    portal["items"]
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("missing portal model {name}"))
}

#[tokio::test]
async fn req049_portal_models_provider_protocols_and_filter() {
    let Some(_maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-049 portal model test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, app, maintenance, db_name) = setup().await;
    let token = issue_admin_token(&pool, "admin049").await;
    let openai_id = create_provider(&app, &token, "openai", "OpenAI").await;
    let anthropic_id = create_provider(&app, &token, "anthropic", "Anthropic").await;
    let channel_id = create_channel(&app, &token, "channel-a", "https://a.example.test").await;

    // 模型 A（OpenAI）：两条路由，协议并集跨路由去重。
    let alpha = create_model(
        &app,
        &token,
        &openai_id,
        json!({
            "name": "alpha-model",
            "description": "Alpha desc",
            "input_modalities": ["text", "image"],
            "output_modalities": ["text"],
            "supports_structured_output": true,
            "supports_tools": true,
            "max_context_tokens": 128000,
            "max_output_tokens": 8192,
            "thinking_enabled": true,
        }),
    )
    .await;
    let alpha_id = alpha["id"].as_str().expect("alpha id").to_owned();
    create_target(
        &app,
        &token,
        &alpha_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "alpha-upstream-1",
            "protocols": ["anthropic_messages", "openai_chat"],
        }),
    )
    .await;
    create_target(
        &app,
        &token,
        &alpha_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "alpha-upstream-2",
            "protocols": ["openai_chat", "openai_responses", "anthropic_messages"],
        }),
    )
    .await;

    // 模型 B（Anthropic）：单路由，验证按白名单顺序而非输入顺序输出。
    let beta = create_model(&app, &token, &anthropic_id, json!({"name": "beta-model"})).await;
    let beta_id = beta["id"].as_str().expect("beta id").to_owned();
    create_target(
        &app,
        &token,
        &beta_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "beta-upstream",
            "protocols": ["deepseek_chat", "gemini_generate_content"],
        }),
    )
    .await;

    // 模型 C（OpenAI）：无路由，不上架。
    let _gamma = create_model(&app, &token, &openai_id, json!({"name": "gamma-model"})).await;

    // 模型 D（OpenAI）：disabled，即使有路由也不上架。
    let delta = create_model(
        &app,
        &token,
        &openai_id,
        json!({"name": "delta-model", "status": "disabled"}),
    )
    .await;
    let delta_id = delta["id"].as_str().expect("delta id").to_owned();
    create_target(
        &app,
        &token,
        &delta_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "delta-upstream",
            "protocols": ["openai_images"],
        }),
    )
    .await;

    // 模型 E（OpenAI）：v1 active 有路由，v2 inactive 也有路由；仅统计 active 版本。
    let epsilon = create_model(&app, &token, &openai_id, json!({"name": "epsilon-model"})).await;
    let epsilon_id = epsilon["id"].as_str().expect("epsilon id").to_owned();
    create_target(
        &app,
        &token,
        &epsilon_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "epsilon-v1",
            "protocols": ["openai_chat"],
        }),
    )
    .await;
    let (status, eps_v2) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{epsilon_id}/versions"),
        &token,
        Some(json!({"version": "v2", "copy_from_version_id": null})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{eps_v2}");
    let eps_v2_id = eps_v2["id"].as_str().expect("eps v2 id").to_owned();
    create_target(
        &app,
        &token,
        &epsilon_id,
        json!({
            "channel_id": channel_id,
            "upstream_model": "epsilon-v2",
            "version_id": eps_v2_id,
            "protocols": ["anthropic_messages", "openai_realtime"],
        }),
    )
    .await;

    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('REQ049', 'req049') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant");
    let owner_token =
        issue_portal_token_for_role(&pool, tenant_id, "owner049@example.local", "owner").await;
    let member_token =
        issue_portal_token_for_role(&pool, tenant_id, "member049@example.local", "member").await;

    // 门户鉴权不变：未登录 401（非法 query 也先 401），owner/member 均可访问。
    let response = send(&app, Method::GET, "/api/portal/v1/models", None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models?provider_id=not-a-uuid",
        None,
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let (status, member_portal) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        &member_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{member_portal}");
    assert_eq!(
        portal_names(&member_portal),
        vec!["alpha-model", "beta-model", "epsilon-model"]
    );

    // 不传 provider_id：返回全部已上架模型，按 name 升序；未上架/disabled 不出现。
    let response = send(
        &app,
        Method::GET,
        "/api/portal/v1/models",
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let portal = body_json(response).await;
    let items = portal["items"].as_array().expect("portal items");
    assert_eq!(
        portal_names(&portal),
        vec!["alpha-model", "beta-model", "epsilon-model"],
        "{portal}"
    );

    // 模型 A：既有字段保持 + provider_id/provider_name + 跨路由并集去重且白名单稳定顺序。
    let alpha_item = find_portal_item(&portal, "alpha-model");
    assert_eq!(alpha_item["id"], alpha_id.as_str());
    assert_eq!(alpha_item["provider_id"], openai_id.as_str());
    assert_eq!(alpha_item["provider_name"], "OpenAI");
    assert_eq!(alpha_item["owned_by"], "OpenAI");
    assert_eq!(alpha_item["description"], "Alpha desc");
    assert_eq!(alpha_item["input_modalities"], json!(["text", "image"]));
    assert_eq!(alpha_item["output_modalities"], json!(["text"]));
    assert_eq!(alpha_item["supports_structured_output"], true);
    assert_eq!(alpha_item["supports_tools"], true);
    assert_eq!(alpha_item["max_context_tokens"], 128000);
    assert_eq!(alpha_item["max_output_tokens"], 8192);
    assert_eq!(alpha_item["thinking_enabled"], true);
    assert_eq!(
        alpha_item["reasoning_efforts"],
        json!(["low", "medium", "high", "xhigh", "max"])
    );
    assert!(alpha_item.get("reasoning_effort").is_none());
    assert_eq!(
        alpha_item["entry_protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );
    assert_eq!(
        alpha_item["protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );
    for item in items {
        assert!(item.get("provider_id").is_some(), "{item}");
        assert!(item.get("provider_name").is_some(), "{item}");
        assert!(item.get("protocols").is_some(), "{item}");
    }
    let beta_item = find_portal_item(&portal, "beta-model");
    assert_eq!(beta_item["provider_id"], anthropic_id.as_str());
    assert_eq!(beta_item["provider_name"], "Anthropic");
    // 对外支持协议取模型 entry_protocols（默认三协议），不随上游路由协议变化。
    assert_eq!(
        beta_item["protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );
    let eps_item = find_portal_item(&portal, "epsilon-model");
    assert_eq!(eps_item["provider_id"], openai_id.as_str());
    assert_eq!(
        eps_item["protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );

    // provider_id 过滤：命中仅返回该供应商已上架模型。
    let (status, openai_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={openai_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{openai_portal}");
    assert_eq!(
        portal_names(&openai_portal),
        vec!["alpha-model", "epsilon-model"]
    );
    for item in openai_portal["items"].as_array().expect("items") {
        assert_eq!(item["provider_id"], openai_id.as_str());
    }
    let (status, anthropic_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={anthropic_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{anthropic_portal}");
    assert_eq!(portal_names(&anthropic_portal), vec!["beta-model"]);

    // 不存在的 provider_id → 200 空列表。
    let unknown_provider = Uuid::new_v4();
    let (status, empty_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={unknown_provider}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{empty_portal}");
    assert_eq!(empty_portal["items"], json!([]));

    // 非法 UUID → 400 invalid_request（API 错误格式）。
    let (status, invalid) = send_json(
        &app,
        Method::GET,
        "/api/portal/v1/models?provider_id=not-a-uuid",
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    assert_eq!(invalid["error"]["code"], "invalid_request");
    assert!(invalid["error"]["message"].is_string(), "{invalid}");
    assert!(invalid["error"]["request_id"].is_string(), "{invalid}");

    // 供应商改名后门户 provider_name/owned_by 同步。
    let (status, renamed) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/providers/{anthropic_id}"),
        &token,
        Some(json!({"name": "Anthropic Renamed"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let (status, anthropic_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={anthropic_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{anthropic_portal}");
    let beta_item = find_portal_item(&anthropic_portal, "beta-model");
    assert_eq!(beta_item["provider_id"], anthropic_id.as_str());
    assert_eq!(beta_item["provider_name"], "Anthropic Renamed");
    assert_eq!(beta_item["owned_by"], "Anthropic Renamed");

    // 激活 v2 后路由协议变化不影响对外支持协议（仍为模型 entry_protocols 默认三协议）。
    let (status, activated) = send_json(
        &app,
        Method::POST,
        &format!("/api/admin/v1/models/{epsilon_id}/versions/{eps_v2_id}/activate"),
        &token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{activated}");
    let (status, openai_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={openai_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{openai_portal}");
    let eps_item = find_portal_item(&openai_portal, "epsilon-model");
    assert_eq!(
        eps_item["protocols"],
        json!([
            "openai_chat",
            "openai_responses",
            "anthropic_messages",
            "gemini_generate_content"
        ])
    );

    // 收窄模型对外协议后，门户 protocols 按白名单顺序返回收窄后的子集。
    let (status, narrowed) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/admin/v1/models/{epsilon_id}"),
        &token,
        Some(json!({"entry_protocols": ["anthropic_messages", "openai_chat"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{narrowed}");
    let (status, openai_portal) = send_json(
        &app,
        Method::GET,
        &format!("/api/portal/v1/models?provider_id={openai_id}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{openai_portal}");
    let eps_item = find_portal_item(&openai_portal, "epsilon-model");
    assert_eq!(
        eps_item["entry_protocols"],
        json!(["anthropic_messages", "openai_chat"])
    );
    assert_eq!(
        eps_item["protocols"],
        json!(["openai_chat", "anthropic_messages"])
    );

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
