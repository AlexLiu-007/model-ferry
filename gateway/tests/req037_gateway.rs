//! REQ-037 `mf-gateway` 集成测试：隔离 PG（迁移 1..N）+ 本地 Redis（隔离 UUID key）+ mock 上游 axum。
//!
//! 运行前提：
//! - `MF_TEST_DATABASE_URL` 指向可建库的 PostgreSQL 维护库（未设置时测试跳过并打印说明）；
//! - 本地 Redis：`MF_TEST_REDIS_URL` / `REDIS_URL`，默认 `redis://127.0.0.1:6380/0`（不可达时跳过）。

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use bytes::Bytes;
use futures_util::StreamExt;
use gateway::build_app;
use gateway::config::GatewayConfig;
use gateway::infra::redis::RedisHandle;
use gateway::ledger::{self, LedgerContext};
use gateway::snapshot::SnapshotPayload;
use gateway::state::AppState;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

const TEST_KEY: [u8; 32] = [9u8; 32];
const INTERNAL_TOKEN: &str = "internal-test-token";

// ---------- 基础工具 ----------

fn encrypt_secret(key: &[u8; 32], plaintext: &str) -> String {
    let unbound = UnboundKey::new(&AES_256_GCM, key).expect("key");
    let sealing_key = LessSafeKey::new(unbound);
    let mut nonce_bytes = [0u8; 12];
    SystemRandom::new().fill(&mut nonce_bytes).expect("nonce");
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut out = plaintext.as_bytes().to_vec();
    sealing_key
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut out)
        .expect("seal");
    let mut payload = nonce_bytes.to_vec();
    payload.extend_from_slice(&out);
    format!("v1:{}", STANDARD.encode(payload))
}

fn sha256_hex(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn test_redis_url() -> String {
    std::env::var("MF_TEST_REDIS_URL")
        .or_else(|_| std::env::var("REDIS_URL"))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "redis://127.0.0.1:6380/0".to_owned())
}

/// 基于测试 Redis URL 派生隔离 db（保留 host/port/认证，仅更换 db 序号）。
fn isolated_redis_url_with_db(base_url: &str, db: u32) -> String {
    let mut url = reqwest::Url::parse(base_url).expect("parse redis url");
    url.set_path(&format!("/{db}"));
    url.to_string()
}

/// 选取与 MF_TEST_REDIS_URL 当前 db 不同的隔离 db 序号（默认 0 → 15；若已是 15 则 14）。
fn isolated_spool_redis_url(base_url: &str) -> String {
    let current_db = reqwest::Url::parse(base_url)
        .ok()
        .and_then(|url| url.path().trim_start_matches('/').parse::<u32>().ok())
        .unwrap_or(0);
    let target_db = if current_db == 15 { 14 } else { 15 };
    isolated_redis_url_with_db(base_url, target_db)
}

async fn redis_reachable(url: &str) -> bool {
    tokio::time::timeout(Duration::from_secs(2), async {
        let Ok(handle) = RedisHandle::new(url) else {
            return false;
        };
        handle.ping().await
    })
    .await
    .unwrap_or(false)
}

async fn spawn_router(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn test_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("client")
}

async fn redis_get_i64(redis: &RedisHandle, key: &str) -> Option<i64> {
    let mut conn = redis.connection().await.ok()?;
    let value: Option<String> = redis::cmd("GET")
        .arg(key)
        .query_async(&mut conn)
        .await
        .ok()?;
    value.and_then(|text| text.parse::<i64>().ok())
}

async fn redis_exists(redis: &RedisHandle, key: &str) -> i64 {
    let Ok(mut conn) = redis.connection().await else {
        return 0;
    };
    redis::cmd("EXISTS")
        .arg(key)
        .query_async(&mut conn)
        .await
        .unwrap_or(0)
}

async fn redis_del(redis: &RedisHandle, keys: &[String]) {
    let Ok(mut conn) = redis.connection().await else {
        return;
    };
    let mut cmd = redis::cmd("DEL");
    for key in keys {
        cmd.arg(key);
    }
    let _: Result<i64, _> = cmd.query_async(&mut conn).await;
}

async fn redis_set(redis: &RedisHandle, key: &str, value: &str) {
    if let Ok(mut conn) = redis.connection().await {
        let _: Result<String, _> = redis::cmd("SET")
            .arg(key)
            .arg(value)
            .query_async(&mut conn)
            .await;
    }
}

async fn wait_for_spool_file(dir: &std::path::Path, timeout: Duration) -> std::path::PathBuf {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(mut entries) = tokio::fs::read_dir(dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("json") {
                    return entry.path();
                }
            }
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for spool file in {}", dir.display());
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

async fn redis_publish(redis: &RedisHandle, channel: &str, payload: &str) {
    if let Ok(mut conn) = redis.connection().await {
        let _: Result<i64, _> = redis::cmd("PUBLISH")
            .arg(channel)
            .arg(payload)
            .query_async(&mut conn)
            .await;
    }
}

fn value_string(value: &redis::Value) -> Option<String> {
    match value {
        redis::Value::BulkString(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        redis::Value::SimpleString(text) => Some(text.clone()),
        redis::Value::Int(value) => Some(value.to_string()),
        redis::Value::VerbatimString { text, .. } => Some(text.clone()),
        _ => None,
    }
}

fn parse_xrange(value: redis::Value) -> Vec<(String, HashMap<String, String>)> {
    let mut out = Vec::new();
    let redis::Value::Array(entries) = value else {
        return out;
    };
    for entry in entries {
        let redis::Value::Array(parts) = entry else {
            continue;
        };
        if parts.len() < 2 {
            continue;
        }
        let id = value_string(&parts[0]).unwrap_or_default();
        let mut fields = HashMap::new();
        match &parts[1] {
            redis::Value::Array(items) => {
                let mut index = 0;
                while index + 1 < items.len() {
                    if let (Some(key), Some(value)) =
                        (value_string(&items[index]), value_string(&items[index + 1]))
                    {
                        fields.insert(key, value);
                    }
                    index += 2;
                }
            }
            redis::Value::Map(pairs) => {
                for (key, value) in pairs {
                    if let (Some(key), Some(value)) = (value_string(key), value_string(value)) {
                        fields.insert(key, value);
                    }
                }
            }
            _ => {}
        }
        out.push((id, fields));
    }
    out
}

async fn xrange_all(redis: &RedisHandle) -> Vec<(String, HashMap<String, String>)> {
    let Ok(mut conn) = redis.connection().await else {
        return Vec::new();
    };
    let reply: Result<redis::Value, _> = redis::cmd("XRANGE")
        .arg("mf-usage:stream")
        .arg("-")
        .arg("+")
        .query_async(&mut conn)
        .await;
    match reply {
        Ok(value) => parse_xrange(value),
        Err(_) => Vec::new(),
    }
}

async fn events_for_trace(redis: &RedisHandle, trace: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for (id, fields) in xrange_all(redis).await {
        let Some(payload) = fields.get("payload") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(payload) else {
            continue;
        };
        if event.get("trace_id").and_then(Value::as_str) == Some(trace) {
            out.push((id, event));
        }
    }
    out
}

async fn wait_event(redis: &RedisHandle, trace: &str, timeout: Duration) -> (String, Value) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(found) = events_for_trace(redis, trace).await.into_iter().last() {
            return found;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for usage event with trace {trace}");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn wait_until<F: FnMut() -> bool>(mut predicate: F, timeout: Duration, what: &str) {
    let deadline = Instant::now() + timeout;
    loop {
        if predicate() {
            return;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {what}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ---------- 隔离 PG ----------

struct IsolatedDb {
    admin_url: String,
    db_name: String,
    db_url: String,
    pool: PgPool,
}

impl IsolatedDb {
    async fn create(admin_url: &str) -> Self {
        let db_name = format!("mf_gw_req037_{}", Uuid::new_v4().simple());
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(admin_url)
            .await
            .expect("connect maintenance PG");
        sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
            .execute(&admin)
            .await
            .expect("create isolated db");
        admin.close().await;

        let mut parsed = reqwest::Url::parse(admin_url).expect("parse admin url");
        parsed.set_path(&format!("/{db_name}"));
        let db_url = parsed.to_string();

        let options = PgConnectOptions::from_str(&db_url).expect("parse db url");
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .expect("connect isolated db");
        mf_store::run_migrations(&pool)
            .await
            .expect("run migrations");
        Self {
            admin_url: admin_url.to_owned(),
            db_name,
            db_url,
            pool,
        }
    }

    async fn drop_database(&self) {
        if let Ok(admin) = PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.admin_url)
            .await
        {
            let _ = sqlx::query(&format!(
                "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
                self.db_name
            ))
            .execute(&admin)
            .await;
            admin.close().await;
        }
    }
}

// ---------- Mock 上游 ----------

#[derive(Clone, Debug)]
enum Behavior {
    OkNonStream,
    OkStream,
    RoleOnlyThenHang,
    PartialThenHang,
    Status(u16, String),
    DelayOk(u64),
}

struct MockShared {
    behaviors: Mutex<HashMap<String, Behavior>>,
    calls: Mutex<HashMap<String, usize>>,
    requests: Mutex<HashMap<String, Vec<Value>>>,
    auth_headers: Mutex<HashMap<String, Vec<String>>>,
    dropped: AtomicUsize,
    counter: AtomicUsize,
}

#[derive(Clone)]
struct MockUpstream {
    base_url: String,
    shared: Arc<MockShared>,
}

impl MockUpstream {
    async fn start() -> Self {
        let shared = Arc::new(MockShared {
            behaviors: Mutex::new(HashMap::new()),
            calls: Mutex::new(HashMap::new()),
            requests: Mutex::new(HashMap::new()),
            auth_headers: Mutex::new(HashMap::new()),
            dropped: AtomicUsize::new(0),
            counter: AtomicUsize::new(0),
        });
        let app = Router::new()
            .route("/mock/{channel}/chat/completions", post(mock_handler))
            .with_state(Arc::clone(&shared));
        let base_url = spawn_router(app).await;
        Self { base_url, shared }
    }

    fn set_behavior(&self, channel: &str, behavior: Behavior) {
        self.shared
            .behaviors
            .lock()
            .unwrap()
            .insert(channel.to_owned(), behavior);
    }

    fn calls(&self, channel: &str) -> usize {
        self.shared
            .calls
            .lock()
            .unwrap()
            .get(channel)
            .copied()
            .unwrap_or(0)
    }

    fn requests(&self, channel: &str) -> Vec<Value> {
        self.shared
            .requests
            .lock()
            .unwrap()
            .get(channel)
            .cloned()
            .unwrap_or_default()
    }

    fn auth_headers(&self, channel: &str) -> Vec<String> {
        self.shared
            .auth_headers
            .lock()
            .unwrap()
            .get(channel)
            .cloned()
            .unwrap_or_default()
    }

    fn dropped(&self) -> usize {
        self.shared.dropped.load(Ordering::SeqCst)
    }
}

fn sse_chunk(payload: &str) -> Bytes {
    Bytes::from(format!("data: {payload}\n\n"))
}

async fn mock_handler(
    State(shared): State<Arc<MockShared>>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    {
        let mut calls = shared.calls.lock().unwrap();
        *calls.entry(channel.clone()).or_insert(0) += 1;
    }
    {
        let mut requests = shared.requests.lock().unwrap();
        requests
            .entry(channel.clone())
            .or_default()
            .push(body.clone());
    }
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    {
        let mut auth_headers = shared.auth_headers.lock().unwrap();
        auth_headers
            .entry(channel.clone())
            .or_default()
            .push(auth.to_owned());
    }
    let counter = shared.counter.fetch_add(1, Ordering::SeqCst) + 1;
    let behavior = shared
        .behaviors
        .lock()
        .unwrap()
        .get(&channel)
        .cloned()
        .unwrap_or(Behavior::OkNonStream);
    let upstream_model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned();

    match behavior {
        Behavior::OkNonStream => {
            let payload = json!({
                "id": format!("chatcmpl-{counter}"),
                "object": "chat.completion",
                "model": upstream_model,
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "hello"},
                    "finish_reason": "stop"
                }],
                "usage": {
                    "prompt_tokens": 1000,
                    "completion_tokens": 500,
                    "total_tokens": 1500,
                    "prompt_tokens_details": {"cached_tokens": 0},
                    "completion_tokens_details": {"reasoning_tokens": 0},
                    "custom": {"keep": true}
                }
            });
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-request-id", format!("up-req-{channel}"))
                .body(Body::from(payload.to_string()))
                .unwrap()
        }
        Behavior::OkStream => {
            let chunks = vec![
                sse_chunk(&json!({"id":"chatcmpl-s","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":"hello"},"finish_reason":null}]}).to_string()),
                sse_chunk(&json!({"id":"chatcmpl-s","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"content":" world"},"finish_reason":"stop"}]}).to_string()),
                sse_chunk(&json!({"id":"chatcmpl-s","object":"chat.completion.chunk","choices":[],"usage":{"prompt_tokens":1000,"completion_tokens":500,"total_tokens":1500,"custom":{"stream":"keep"}}}).to_string()),
                sse_chunk("[DONE]"),
            ];
            let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
            tokio::spawn(async move {
                for (index, chunk) in chunks.into_iter().enumerate() {
                    if index > 0 {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    if tx.send(Ok(chunk)).await.is_err() {
                        break;
                    }
                }
            });
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "text/event-stream")
                .header("x-request-id", "up-req-stream")
                .body(Body::from_stream(ReceiverStream::new(rx)))
                .unwrap()
        }
        Behavior::RoleOnlyThenHang | Behavior::PartialThenHang => {
            let first = if matches!(behavior, Behavior::RoleOnlyThenHang) {
                sse_chunk(&json!({"choices":[{"delta":{"role":"assistant"}}]}).to_string())
            } else {
                sse_chunk(&json!({"choices":[{"delta":{"content":"hello"}}]}).to_string())
            };
            let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(1);
            let shared_for_task = Arc::clone(&shared);
            tokio::spawn(async move {
                if tx.send(Ok(first)).await.is_err() {
                    return;
                }
                tokio::select! {
                    _ = tx.closed() => {
                        shared_for_task.dropped.fetch_add(1, Ordering::SeqCst);
                    }
                    _ = tokio::time::sleep(Duration::from_secs(10)) => {}
                }
            });
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "text/event-stream")
                .header("x-request-id", format!("up-req-{channel}"))
                .body(Body::from_stream(ReceiverStream::new(rx)))
                .unwrap()
        }
        Behavior::Status(status, body) => Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-request-id", format!("up-req-err-{counter}"))
            .body(Body::from(body))
            .unwrap(),
        Behavior::DelayOk(ms) => {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            let payload = json!({
                "id": format!("chatcmpl-{counter}"),
                "object": "chat.completion",
                "model": upstream_model,
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "delayed"}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 1000, "completion_tokens": 500, "total_tokens": 1500}
            });
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-request-id", format!("up-req-{channel}"))
                .body(Body::from(payload.to_string()))
                .unwrap()
        }
    }
}

// ---------- Mock Admin（快照 + 心跳） ----------

struct AdminShared {
    snapshot: Mutex<Value>,
    token: String,
    heartbeats: Mutex<Vec<Value>>,
    snapshot_requests: AtomicUsize,
}

#[derive(Clone)]
struct MockAdmin {
    base_url: String,
    shared: Arc<AdminShared>,
}

impl MockAdmin {
    async fn start(snapshot: Value) -> Self {
        let shared = Arc::new(AdminShared {
            snapshot: Mutex::new(snapshot),
            token: INTERNAL_TOKEN.to_owned(),
            heartbeats: Mutex::new(Vec::new()),
            snapshot_requests: AtomicUsize::new(0),
        });
        let app = Router::new()
            .route("/internal/gateway/v1/snapshot", get(admin_snapshot))
            .route(
                "/internal/gateway/v1/nodes/heartbeat",
                post(admin_heartbeat),
            )
            .with_state(Arc::clone(&shared));
        let base_url = spawn_router(app).await;
        Self { base_url, shared }
    }

    fn set_snapshot(&self, snapshot: Value) {
        *self.shared.snapshot.lock().unwrap() = snapshot;
    }

    fn heartbeats(&self) -> Vec<Value> {
        self.shared.heartbeats.lock().unwrap().clone()
    }
}

async fn admin_snapshot(
    State(shared): State<Arc<AdminShared>>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    shared.snapshot_requests.fetch_add(1, Ordering::SeqCst);
    let Some(token) = headers.get("x-gateway-token").and_then(|v| v.to_str().ok()) else {
        return ApiErr::new(StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    if token != shared.token {
        return ApiErr::new(StatusCode::FORBIDDEN, "invalid token").into_response();
    }
    let snapshot = shared.snapshot.lock().unwrap().clone();
    let current_config = snapshot
        .get("config_revision")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let current_fx = snapshot
        .get("fx_revision")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let since_config = query
        .get("since_revision")
        .and_then(|v| v.parse::<i64>().ok());
    let since_fx = query
        .get("since_fx_revision")
        .and_then(|v| v.parse::<i64>().ok());
    if since_config == Some(current_config) && since_fx == Some(current_fx) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    Json(snapshot).into_response()
}

async fn admin_heartbeat(
    State(shared): State<Arc<AdminShared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Some(token) = headers.get("x-gateway-token").and_then(|v| v.to_str().ok()) else {
        return ApiErr::new(StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    if token != shared.token {
        return ApiErr::new(StatusCode::FORBIDDEN, "invalid token").into_response();
    }
    shared.heartbeats.lock().unwrap().push(body.clone());
    Json(json!({"status": "ok", "node_id": body.get("node_id")})).into_response()
}

#[derive(Debug)]
struct ApiErr {
    status: StatusCode,
    message: String,
}

impl ApiErr {
    fn new(status: StatusCode, message: &str) -> Self {
        Self {
            status,
            message: message.to_owned(),
        }
    }
}

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}

// ---------- 快照构造 ----------

struct TestOptions {
    /// (channel_id, mock path segment, plaintext upstream secret)
    channels: Vec<(&'static str, &'static str, &'static str)>,
    /// (channel index, upstream_model, priority, weight, protocols)
    routes: Vec<(usize, &'static str, i32, i32, Vec<&'static str>)>,
    balance: i64,
    credit_limit: i64,
    frozen: i64,
    max_attempts: usize,
    strict_mode: bool,
    allowed_models: Option<Vec<String>>,
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
    tenant_rpm_limit: Option<i64>,
    tenant_tpm_limit: Option<i64>,
    price_input: i64,
    price_output: i64,
    fx_markup_bp: i32,
    config_revision: i64,
    fx_revision: i64,
    snapshot_hash: &'static str,
    extra_aliases: Vec<&'static str>,
    key_status: &'static str,
    approval_status: &'static str,
    with_admin: bool,
    spawn_background: bool,
    poll_interval_ms: u64,
    hot_key_ttl_secs: u64,
    reserve_ttl_secs: u64,
    redis_url_override: Option<String>,
}

impl Default for TestOptions {
    fn default() -> Self {
        Self {
            channels: vec![("ch-primary", "primary", "sk-upstream-primary-1234")],
            routes: vec![(0, "upstream-model", 10, 1, vec!["openai_chat"])],
            balance: 100_000_000,
            credit_limit: 0,
            frozen: 0,
            max_attempts: 3,
            strict_mode: true,
            allowed_models: Some(vec!["test-model".to_owned()]),
            rpm_limit: None,
            tpm_limit: None,
            tenant_rpm_limit: None,
            tenant_tpm_limit: None,
            price_input: 1_000_000,
            price_output: 2_000_000,
            fx_markup_bp: 200,
            config_revision: 1,
            fx_revision: 3,
            snapshot_hash: "hash-v1",
            extra_aliases: Vec::new(),
            key_status: "active",
            approval_status: "approved",
            with_admin: false,
            spawn_background: false,
            poll_interval_ms: 10_000,
            hot_key_ttl_secs: 300,
            reserve_ttl_secs: 900,
            redis_url_override: None,
        }
    }
}

fn build_snapshot(
    opts: &TestOptions,
    mock_base: &str,
    tenant_id: &str,
    user_id: &str,
    key_id: &str,
    key_token: &str,
) -> Value {
    let channels: Vec<Value> = opts
        .channels
        .iter()
        .map(|(id, path, _)| {
            json!({
                "id": id,
                "name": id,
                "base_url": format!("{mock_base}/mock/{path}"),
                "protocol_base_urls": {},
                "weight": 1,
                "status": "active",
                "auth_type": "bearer",
                "auth_header_name": "Authorization",
                "auth_value_prefix": "Bearer ",
                "extra_headers": []
            })
        })
        .collect();
    let channel_keys: Vec<Value> = opts
        .channels
        .iter()
        .map(|(id, _, plain)| {
            json!({
                "id": format!("ck-{id}"),
                "channel_id": id,
                "label": "primary",
                "secret_ciphertext": encrypt_secret(&TEST_KEY, plain),
                "secret_last4": &plain[plain.len().saturating_sub(4)..],
                "status": "active",
                "weight": 1,
                "expires_at": null
            })
        })
        .collect();
    let routes: Vec<Value> = opts
        .routes
        .iter()
        .enumerate()
        .map(
            |(index, (channel_index, upstream_model, priority, weight, protocols))| {
                let channel_id = opts.channels[*channel_index].0;
                json!({
                    "route_target_id": format!("rt-{index}"),
                    "version_id": "ver-1",
                    "channel_id": channel_id,
                    "upstream_model": upstream_model,
                    "protocols": protocols,
                    "priority": priority,
                    "weight": weight
                })
            },
        )
        .collect();
    let mappings = json!({
        "text_input": {
            "sources": [
                {"paths": ["usage.prompt_tokens"], "sign": 1},
                {"paths": ["usage.prompt_tokens_details.cached_tokens"], "sign": -1, "optional": true}
            ]
        },
        "text_output": {
            "sources": [
                {"paths": ["usage.completion_tokens"], "sign": 1},
                {"paths": ["usage.completion_tokens_details.reasoning_tokens"], "sign": -1, "optional": true}
            ]
        }
    });
    let items = json!([
        {
            "item_code": "text_input",
            "unit": "token",
            "category": "input",
            "per_units": 1_000_000,
            "prices": {"default": opts.price_input},
            "cost_prices": {"default": 0},
            "cost_mode": "computed",
            "cost_mapping": {},
            "status": "active"
        },
        {
            "item_code": "text_output",
            "unit": "token",
            "category": "output",
            "per_units": 1_000_000,
            "prices": {"default": opts.price_output},
            "cost_prices": {"default": 0},
            "cost_mode": "computed",
            "cost_mapping": {},
            "status": "active"
        }
    ]);
    let alias_entry = |name: &str, id: &str| -> Value {
        json!({
            "alias_id": id,
            "name": name,
            "owned_by": "tester",
            "description": "test alias",
            "status": "active",
            "provider_id": "prov-1",
            "provider_code": "prov",
            "provider_name": "Provider One",
            "active_version_id": "ver-1",
            "active_version": "v1",
            "thinking_enabled": true,
            "reasoning_effort": "high",
            "entry_protocols": ["openai_chat", "openai_responses", "anthropic_messages"],
            "currency": "USD",
            "tier_scheme": {"levels": []},
            "schedule": {},
            "items": items.clone(),
            "routes": routes.clone(),
            "mappings_by_protocol": {"openai_chat": mappings.clone()},
            "created_at": "2026-01-01T00:00:00Z"
        })
    };
    let mut aliases = vec![alias_entry("test-model", "alias-test-model")];
    for extra in &opts.extra_aliases {
        aliases.push(alias_entry(extra, &format!("alias-{extra}")));
    }

    let effective_fx = mf_billing::FxRate::new(
        mf_billing::Rate::parse_decimal("7.0").unwrap(),
        opts.fx_markup_bp,
    )
    .unwrap()
    .effective_rate
    .format_decimal();
    let tenant_rate_limits = if opts.tenant_rpm_limit.is_some() || opts.tenant_tpm_limit.is_some() {
        vec![json!({
            "id": "trl-tenant",
            "tenant_id": tenant_id,
            "alias_id": null,
            "rpm_limit": opts.tenant_rpm_limit,
            "tpm_limit": opts.tenant_tpm_limit
        })]
    } else {
        Vec::<Value>::new()
    };

    json!({
        "schema_version": 1,
        "config_revision": opts.config_revision,
        "fx_revision": opts.fx_revision,
        "snapshot_hash": opts.snapshot_hash,
        "aliases": aliases,
        "providers": [{"id": "prov-1", "code": "prov", "name": "Provider One", "status": "active"}],
        "channels": channels,
        "channel_keys": channel_keys,
        "virtual_keys": [{
            "id": key_id,
            "tenant_id": tenant_id,
            "created_by": user_id,
            "assigned_user_id": null,
            "name": "test key",
            "key_hash": sha256_hex(key_token),
            "key_prefix": &key_token[..key_token.len().min(12)],
            "status": opts.key_status,
            "approval_status": opts.approval_status,
            "allowed_models": opts.allowed_models.clone().unwrap_or_default(),
            "rpm_limit": opts.rpm_limit,
            "tpm_limit": opts.tpm_limit,
            "expires_at": null
        }],
        "tenants": [{
            "id": tenant_id,
            "status": "active",
            "group_id": null
        }],
        "tenant_rate_limits": tenant_rate_limits,
        "users": [{"id": user_id, "tenant_id": tenant_id, "status": "active"}],
        "groups": {},
        "fx": {
            "USD": {
                "base_currency": "USD",
                "quote_currency": "CNY",
                "market_rate": "7.0",
                "markup_bp": opts.fx_markup_bp,
                "effective_rate": effective_fx,
                "rate_id": "fx-usd",
                "source": "manual",
                "fetched_at": "2026-01-01T00:00:00Z"
            }
        },
        "holidays": {"calendar": []},
        "settings": {},
        "billing_items": []
    })
}

// ---------- TestEnv ----------

struct TestEnv {
    state: Arc<AppState>,
    gateway_url: String,
    client: reqwest::Client,
    redis: Arc<RedisHandle>,
    db: IsolatedDb,
    mock: MockUpstream,
    admin: Option<MockAdmin>,
    snapshot_value: Value,
    tenant_id: String,
    key_id: String,
    key_token: String,
    spool_dir: std::path::PathBuf,
    wallet_initial_available: i64,
}

struct EnvIds {
    tenant_id: String,
    user_id: String,
    key_id: String,
    key_token: String,
}

impl TestEnv {
    async fn start(opts: TestOptions) -> Option<Self> {
        let admin_db_url = std::env::var("MF_TEST_DATABASE_URL")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())?;
        let redis_url = opts
            .redis_url_override
            .clone()
            .unwrap_or_else(test_redis_url);
        if opts.redis_url_override.is_none() && !redis_reachable(&redis_url).await {
            eprintln!("skip integration test: Redis unreachable at {redis_url}");
            return None;
        }
        let db = IsolatedDb::create(&admin_db_url).await;
        let ids = EnvIds {
            tenant_id: Uuid::new_v4().to_string(),
            user_id: Uuid::new_v4().to_string(),
            key_id: format!("key-{}", Uuid::new_v4().simple()),
            key_token: format!("sk-mf-test{}", Uuid::new_v4().simple()),
        };
        seed_wallet(&db.pool, &ids, opts.balance, opts.frozen, opts.credit_limit).await;

        let mock = MockUpstream::start().await;
        let snapshot_value = build_snapshot(
            &opts,
            &mock.base_url,
            &ids.tenant_id,
            &ids.user_id,
            &ids.key_id,
            &ids.key_token,
        );
        let admin = if opts.with_admin {
            Some(MockAdmin::start(snapshot_value.clone()).await)
        } else {
            None
        };
        let spool_dir =
            std::env::temp_dir().join(format!("mf-gw-spool-{}", Uuid::new_v4().simple()));
        let mut config = GatewayConfig::for_tests(redis_url.clone(), TEST_KEY);
        config.database_url = Some(db.db_url.clone());
        config.max_attempts = opts.max_attempts;
        config.strict_mode = opts.strict_mode;
        config.node_id = "test-node".to_owned();
        config.spool_dir = spool_dir.clone();
        config.snapshot_poll_interval = Duration::from_millis(opts.poll_interval_ms);
        config.heartbeat_interval = Duration::from_millis(200);
        config.hot_key_ttl_secs = opts.hot_key_ttl_secs;
        config.reserve_ttl_secs = opts.reserve_ttl_secs;
        if let Some(admin) = &admin {
            config.internal_url = Some(admin.base_url.clone());
            config.internal_token = Some(INTERNAL_TOKEN.to_owned());
        }
        let state = AppState::new(config).await.expect("gateway state");
        if admin.is_some() {
            state.refresh_once().await.expect("initial admin snapshot");
        } else {
            let payload: SnapshotPayload =
                serde_json::from_value(snapshot_value.clone()).expect("snapshot payload");
            state.apply_payload(&payload).expect("apply snapshot");
        }
        if opts.spawn_background {
            state.spawn_background_tasks();
        }
        let gateway_url = spawn_router(build_app(Arc::clone(&state))).await;
        let redis = Arc::new(RedisHandle::new(&redis_url).expect("redis handle"));
        let wallet_initial_available = opts
            .balance
            .saturating_add(opts.credit_limit)
            .saturating_sub(opts.frozen);
        Some(Self {
            state,
            gateway_url,
            client: test_client(),
            redis,
            db,
            mock,
            admin,
            snapshot_value,
            tenant_id: ids.tenant_id,
            key_id: ids.key_id,
            key_token: ids.key_token,
            spool_dir,
            wallet_initial_available,
        })
    }

    fn apply_snapshot(&self, snapshot: Value) {
        let payload: SnapshotPayload = serde_json::from_value(snapshot).expect("snapshot payload");
        self.state.apply_payload(&payload).expect("apply snapshot");
    }

    async fn chat(&self, body: Value, trace: &str) -> reqwest::Response {
        self.client
            .post(format!("{}/v1/chat/completions", self.gateway_url))
            .bearer_auth(&self.key_token)
            .header("X-Trace-Id", trace)
            .json(&body)
            .send()
            .await
            .expect("send chat request")
    }

    async fn bal(&self) -> Option<i64> {
        redis_get_i64(&self.redis, &format!("mf-bal:{}", self.tenant_id)).await
    }

    async fn frozen(&self) -> Option<i64> {
        redis_get_i64(&self.redis, &format!("mf-frozen:{}", self.tenant_id)).await
    }

    async fn finish(&self) {
        let keys = vec![
            format!("mf-bal:{}", self.tenant_id),
            format!("mf-frozen:{}", self.tenant_id),
            format!("mf-gen:{}", self.tenant_id),
            format!("mf-gen-seq:{}", self.tenant_id),
            format!("mf-rl:{{{}}}:tenant:rpm", self.tenant_id),
            format!("mf-rl:{{{}}}:tenant:tpm", self.tenant_id),
            format!("mf-rl:{{{}}}:key:{}:rpm", self.tenant_id, self.key_id),
            format!("mf-rl:{{{}}}:key:{}:tpm", self.tenant_id, self.key_id),
        ];
        redis_del(&self.redis, &keys).await;
        if let Ok(mut conn) = self.redis.connection().await {
            for (id, fields) in xrange_all(&self.redis).await {
                let Some(payload) = fields.get("payload") else {
                    continue;
                };
                let Ok(event) = serde_json::from_str::<Value>(payload) else {
                    continue;
                };
                if event.get("tenant_id").and_then(Value::as_str) == Some(self.tenant_id.as_str()) {
                    let _: Result<i64, _> = redis::cmd("XDEL")
                        .arg("mf-usage:stream")
                        .arg(&id)
                        .query_async(&mut conn)
                        .await;
                }
            }
        }
        let _ = tokio::fs::remove_dir_all(&self.spool_dir).await;
        self.db.drop_database().await;
    }
}

async fn seed_wallet(pool: &PgPool, ids: &EnvIds, balance: i64, frozen: i64, credit_limit: i64) {
    let tenant_id = Uuid::parse_str(&ids.tenant_id).unwrap();
    let user_id = Uuid::parse_str(&ids.user_id).unwrap();
    sqlx::query("INSERT INTO tenants (id, name, slug, status) VALUES ($1, $2, $3, 'active')")
        .bind(tenant_id)
        .bind("GW Test Tenant")
        .bind(format!("gw-test-{}", tenant_id.simple()))
        .execute(pool)
        .await
        .expect("insert tenant");
    sqlx::query(
        "INSERT INTO users (id, tenant_id, email, display_name, status) VALUES ($1, $2, $3, 'Test User', 'active')",
    )
    .bind(user_id)
    .bind(tenant_id)
    .bind(format!("{}@example.test", user_id.simple()))
    .execute(pool)
    .await
    .expect("insert user");
    sqlx::query(
        "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit) VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant_id)
    .bind(balance)
    .bind(frozen)
    .bind(credit_limit)
    .execute(pool)
    .await
    .expect("insert wallet");
}

fn default_chat_body(stream: bool) -> Value {
    json!({
        "model": "test-model",
        "messages": [{"role": "user", "content": "hello"}],
        "max_tokens": 64,
        "stream": stream
    })
}

fn parse_metrics(text: &str) -> HashMap<String, f64> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.rsplitn(2, ' ');
        let value_text = parts.next().expect("value");
        let name = parts.next().expect("metric name");
        let value: f64 = value_text
            .parse()
            .unwrap_or_else(|_| panic!("invalid metric value in line: {line}"));
        map.insert(name.to_owned(), value);
    }
    map
}

/// 默认期望值（fx 7.0 + markup 200bp → 7.14）：
/// reserve = round(2*7.14) + round(64*2*7.14) = 14 + 914 = 928
/// actual  = 1000*1*7.14 + 500*2*7.14 = 7140 + 7140 = 14280
const EXPECTED_RESERVE: i64 = 928;
const EXPECTED_ACTUAL: i64 = 14280;

// ---------- 测试 ----------

#[tokio::test]
async fn non_stream_success_ledger_event_metrics_and_models() {
    let opts = TestOptions {
        extra_aliases: vec!["other-model"],
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["usage"]["custom"]["keep"], true);
    assert_eq!(ctx.mock.calls("primary"), 1);
    let upstream_requests = ctx.mock.requests("primary");
    assert_eq!(upstream_requests[0]["model"], "upstream-model");
    assert_eq!(
        ctx.mock.auth_headers("primary")[0],
        "Bearer sk-upstream-primary-1234"
    );

    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["schema_version"], 1);
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["status"], "success");
    assert_eq!(event["alias"], "test-model");
    assert_eq!(event["upstream_model"], "upstream-model");
    assert_eq!(event["provider_code"], "prov");
    assert_eq!(event["provider_name"], "Provider One");
    assert_eq!(event["channel_id"], "ch-primary");
    assert_eq!(event["channel_name"], "ch-primary");
    assert_eq!(event["trace_id"], trace);
    assert_eq!(event["upstream_request_id"], "up-req-primary");
    assert_eq!(event["context"]["trace_id"], trace);
    assert_eq!(event["context"]["alias"], "test-model");
    assert_eq!(event["stream"], false);
    assert_eq!(event["attempt_count"], 1);
    assert!(event["queue_ms"].as_i64().unwrap() >= 0);
    assert!(event["ttft_ms"].as_i64().is_some());
    assert!(event["duration_ms"].as_i64().unwrap() >= event["ttft_ms"].as_i64().unwrap());
    assert_eq!(event["estimated"], Value::Null);
    assert_eq!(event["raw_usage"]["custom"]["keep"], true);
    assert_eq!(event["usage"]["prompt_tokens"], 1000);
    assert_eq!(event["usage"]["completion_tokens"], 500);
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["charge"]["fx_cost_cny_micro"], 280);
    assert_eq!(event["charge"]["lines"].as_array().unwrap().len(), 2);
    for line in event["charge"]["lines"].as_array().unwrap() {
        assert_eq!(line["fx_effective_rate"], "7.1400000000");
        assert_eq!(line["fx_market_rate"], "7.0000000000");
        assert_eq!(line["fx_markup_bp"], 200);
        assert_eq!(line["context"]["model"], "test-model");
    }
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    assert_eq!(event["reserve_mode"], "strict");
    assert_eq!(event["config_revision"], 1);
    assert_eq!(event["fx_revision"], 3);
    assert_eq!(event["snapshot_hash"], "hash-v1");
    assert_eq!(event["entry_protocol"], "openai_chat");
    assert_eq!(event["protocol"], "openai_chat");
    assert_eq!(event["model_version"], "v1");
    assert_eq!(event["version_id"], "ver-1");
    assert_eq!(event["gateway_node"], "test-node");
    assert!(event["inflight_at_start"].as_i64().unwrap() >= 0);
    assert_eq!(event["perf"]["attempts"].as_array().unwrap().len(), 1);
    assert_eq!(event["perf"]["attempts"][0]["status"], "success");
    assert_eq!(event["perf"]["retry_count"], 0);

    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL)
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );

    // /metrics 可解析且计数一致
    let metrics_text = ctx
        .client
        .get(format!("{}/metrics", ctx.gateway_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let metrics = parse_metrics(&metrics_text);
    assert_eq!(
        metrics.get("mf_gateway_requests_total{status=\"success\",model=\"test-model\"}"),
        Some(&1.0)
    );
    assert_eq!(metrics.get("mf_gateway_inflight"), Some(&0.0));
    assert_eq!(metrics.get("mf_gateway_ttft_ms_count"), Some(&1.0));
    assert_eq!(metrics.get("mf_gateway_duration_ms_count"), Some(&1.0));
    assert_eq!(
        metrics.get("mf_gateway_tokens_total{direction=\"input\"}"),
        Some(&1000.0)
    );
    assert_eq!(
        metrics.get("mf_gateway_tokens_total{direction=\"output\"}"),
        Some(&500.0)
    );

    // /v1/models 过滤
    let unauthorized = ctx
        .client
        .get(format!("{}/v1/models", ctx.gateway_url))
        .send()
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), 401);
    let models: Value = ctx
        .client
        .get(format!("{}/v1/models", ctx.gateway_url))
        .bearer_auth(&ctx.key_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(models["object"], "list");
    let ids: Vec<&str> = models["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["test-model"]);

    // XADD fields 包含 schema_version / request_id / payload
    let raw = xrange_all(&ctx.redis).await;
    let entry = raw
        .iter()
        .find(|(_, fields)| fields.get("request_id") == Some(&request_id.to_owned()))
        .expect("xadd entry");
    assert_eq!(entry.1.get("schema_version").map(String::as_str), Some("1"));
    assert!(entry.1.contains_key("payload"));

    ctx.finish().await;
}

#[tokio::test]
async fn stream_success_usage_ttft_and_include_usage_injection() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    ctx.mock.set_behavior("primary", Behavior::OkStream);
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace).await;
    assert_eq!(response.status(), 200);
    assert!(response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .contains("text/event-stream"));
    let mut body = String::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.push_str(&String::from_utf8_lossy(&chunk.unwrap()));
    }
    assert!(body.contains("hello"));
    assert!(body.contains(" world"));
    assert!(body.contains("\"completion_tokens\":500"));
    assert!(body.contains("[DONE]"));

    let upstream_requests = ctx.mock.requests("primary");
    assert_eq!(upstream_requests[0]["model"], "upstream-model");
    assert_eq!(
        upstream_requests[0]["stream_options"]["include_usage"],
        true
    );

    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["stream"], true);
    assert_eq!(event["raw_usage"]["prompt_tokens"], 1000);
    assert_eq!(event["raw_usage"]["completion_tokens"], 500);
    assert_eq!(event["raw_usage"]["custom"]["stream"], "keep");
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    let ttft = event["ttft_ms"].as_i64().expect("ttft");
    let duration = event["duration_ms"].as_i64().expect("duration");
    assert!(ttft <= duration, "ttft {ttft} <= duration {duration}");
    assert!(event["upstream_ttft_ms"].as_i64().is_some());
    assert!(event["output_tps"].as_f64().is_some());
    assert!(event["perf"]["chunk_count"].as_u64().unwrap() >= 3);
    assert!(event["perf"]["bytes_out"].as_u64().unwrap() > 0);
    assert_eq!(event["perf"]["attempts"][0]["status"], "success");
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL)
    );
    assert_eq!(ctx.frozen().await, Some(0));
    ctx.finish().await;
}

#[tokio::test]
async fn fallback_429_and_500_then_success_bills_only_final_attempt() {
    let opts = TestOptions {
        channels: vec![
            ("ch-429", "fail429", "sk-up-429"),
            ("ch-500", "fail500", "sk-up-500"),
            ("ch-ok", "backup", "sk-up-ok"),
        ],
        routes: vec![
            (0, "up-429", 10, 1, vec!["openai_chat"]),
            (1, "up-500", 20, 1, vec!["openai_chat"]),
            (2, "upstream-model", 30, 1, vec!["openai_chat"]),
        ],
        max_attempts: 3,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior(
        "fail429",
        Behavior::Status(
            429,
            r#"{"error":{"code":"rate_limit","type":"rate_limit_error","message":"slow down"}}"#
                .to_owned(),
        ),
    );
    ctx.mock.set_behavior(
        "fail500",
        Behavior::Status(
            500,
            r#"{"error":{"code":"server_error","type":"server_error","message":"boom"}}"#
                .to_owned(),
        ),
    );
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 200);
    assert_eq!(ctx.mock.calls("fail429"), 1);
    assert_eq!(ctx.mock.calls("fail500"), 1);
    assert_eq!(ctx.mock.calls("backup"), 1);

    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["attempt_count"], 3);
    assert_eq!(event["channel_id"], "ch-ok");
    assert_eq!(event["upstream_request_id"], "up-req-backup");
    let attempts = event["perf"]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[0]["status"], "error");
    assert_eq!(attempts[0]["error_class"], "rate_limited");
    assert_eq!(attempts[0]["http_status"], 429);
    assert_eq!(attempts[1]["status"], "error");
    assert_eq!(attempts[1]["error_class"], "upstream_unavailable");
    assert_eq!(attempts[1]["http_status"], 500);
    assert_eq!(attempts[2]["status"], "success");
    assert_eq!(event["perf"]["retry_count"], 2);
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["charge"]["lines"][0]["item_code"], "text_input");
    // 仅最终成功计费一次
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL)
    );
    assert_eq!(ctx.frozen().await, Some(0));
    ctx.finish().await;
}

#[tokio::test]
async fn upstream_4xx_does_not_fallback_and_redacts_error() {
    let opts = TestOptions {
        channels: vec![
            ("ch-bad", "bad400", "sk-up-bad"),
            ("ch-backup", "backup", "sk-up-backup"),
        ],
        routes: vec![
            (0, "up-bad", 10, 1, vec!["openai_chat"]),
            (1, "upstream-model", 20, 1, vec!["openai_chat"]),
        ],
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior(
        "bad400",
        Behavior::Status(
            400,
            r#"{"error":{"code":"bad_request","type":"invalid_request_error","message":"bad key sk-secret1234567890 and Bearer topsecret"}}"#.to_owned(),
        ),
    );
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(ctx.mock.calls("bad400"), 1);
    assert_eq!(ctx.mock.calls("backup"), 0, "4xx must not fallback");

    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "invalid_request");
    assert_eq!(event["http_status"], 400);
    assert_eq!(event["attempt_count"], 1);
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    let upstream_error = &event["upstream_error"];
    assert_eq!(upstream_error["code"], "bad_request");
    let message = upstream_error["message"].as_str().unwrap();
    let excerpt = upstream_error["raw_excerpt"].as_str().unwrap();
    assert!(!message.contains("sk-secret1234567890"));
    assert!(!message.contains("topsecret"));
    assert!(!excerpt.contains("sk-secret1234567890"));
    assert!(!excerpt.contains("topsecret"));
    assert!(excerpt.len() <= 2048);
    assert_eq!(
        event["perf"]["attempts"][0]["error_class"],
        "invalid_request"
    );
    // 失败不扣费、冻结释放
    assert_eq!(ctx.bal().await, Some(ctx.wallet_initial_available));
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn all_attempts_failed_refunds_and_emits_error_event() {
    let opts = TestOptions {
        channels: vec![
            ("ch-a", "fail500", "sk-up-a"),
            ("ch-b", "fail503", "sk-up-b"),
            ("ch-c", "failc", "sk-up-c"),
        ],
        routes: vec![
            (0, "up-a", 10, 1, vec!["openai_chat"]),
            (1, "up-b", 20, 1, vec!["openai_chat"]),
            (2, "up-c", 30, 1, vec!["openai_chat"]),
        ],
        max_attempts: 2,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior(
        "fail500",
        Behavior::Status(
            500,
            r#"{"error":{"code":"server_error","type":"server_error","message":"boom"}}"#
                .to_owned(),
        ),
    );
    ctx.mock.set_behavior(
        "fail503",
        Behavior::Status(
            503,
            r#"{"error":{"code":"overloaded","type":"server_error","message":"busy"}}"#.to_owned(),
        ),
    );
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "overloaded");
    assert_eq!(ctx.mock.calls("fail500"), 1);
    assert_eq!(ctx.mock.calls("fail503"), 1);
    assert_eq!(
        ctx.mock.calls("failc"),
        0,
        "GATEWAY_MAX_ATTEMPTS caps attempts"
    );

    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "upstream_unavailable");
    assert_eq!(event["http_status"], 503);
    assert_eq!(event["attempt_count"], 2);
    assert_eq!(event["perf"]["attempts"].as_array().unwrap().len(), 2);
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(ctx.bal().await, Some(ctx.wallet_initial_available));
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn quota_exhausted_returns_402_without_calling_upstream() {
    let opts = TestOptions {
        balance: 0,
        credit_limit: 0,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 402);
    assert!(response.headers().get(header::RETRY_AFTER).is_none());
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "quota_exhausted");
    assert_eq!(body["error"]["type"], "insufficient_quota");
    assert_eq!(ctx.mock.calls("primary"), 0);
    let events = events_for_trace(&ctx.redis, &trace).await;
    assert!(
        events.is_empty(),
        "quota rejected request should not emit billed event"
    );
    ctx.finish().await;
}

#[tokio::test]
async fn rpm_and_tpm_rate_limits_return_429_with_retry_after() {
    let opts = TestOptions {
        rpm_limit: Some(2),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    for index in 0..2 {
        let trace = format!("trace-rpm-{index}-{}", Uuid::new_v4().simple());
        let response = ctx.chat(default_chat_body(false), &trace).await;
        assert_eq!(response.status(), 200);
    }
    let trace = format!("trace-rpm-3-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 429);
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .expect("retry-after header");
    assert!((1..=60).contains(&retry_after), "retry-after={retry_after}");
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|v| v.to_str().ok()),
        Some("key")
    );
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("rpm")
    );
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "rate_limit_exceeded");
    assert_eq!(
        ctx.mock.calls("primary"),
        2,
        "rate-limited request must not hit upstream"
    );

    // 切换为 TPM 限额：清空 rpm 键后，估算 2+64=66 > 10 → 429
    redis_del(
        &ctx.redis,
        &[format!(
            "mf-rl:{{{}}}:key:{}:rpm",
            ctx.tenant_id, ctx.key_id
        )],
    )
    .await;
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["virtual_keys"][0]["rpm_limit"] = Value::Null;
    snapshot["virtual_keys"][0]["tpm_limit"] = json!(10);
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-tpm-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 429);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "rate_limit_exceeded");
    assert_eq!(ctx.mock.calls("primary"), 2);
    ctx.finish().await;
}

#[tokio::test]
async fn tenant_and_key_rate_limits_are_atomic_together() {
    let opts = TestOptions {
        tenant_rpm_limit: Some(1),
        tenant_tpm_limit: Some(10),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    // TPM 拒绝（66 > 10）时，RPM 令牌不得被部分消耗。
    let response = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-tenant-tpm-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(response.status(), 429);
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|v| v.to_str().ok()),
        Some("tenant")
    );
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("tpm")
    );
    assert_eq!(ctx.mock.calls("primary"), 0);

    // 仅放开 TPM，保留 tenant RPM=1；若上一步原子性正确，RPM 仍可放行一次。
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["tenant_rate_limits"][0]["tpm_limit"] = Value::Null;
    ctx.apply_snapshot(snapshot);
    let response = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-tenant-rpm-1-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(ctx.mock.calls("primary"), 1);

    // 第二次触发租户 RPM 上限。
    let response = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-tenant-rpm-2-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(response.status(), 429);
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|v| v.to_str().ok()),
        Some("tenant")
    );
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("rpm")
    );
    assert_eq!(ctx.mock.calls("primary"), 1);

    // 同时配置租户 RPM=2 与 Key TPM=10：Key TPM 拒绝时租户 RPM 不能被部分消耗。
    redis_del(
        &ctx.redis,
        &[
            format!("mf-rl:{{{}}}:tenant:rpm", ctx.tenant_id),
            format!("mf-rl:{{{}}}:tenant:tpm", ctx.tenant_id),
            format!("mf-rl:{{{}}}:key:{}:rpm", ctx.tenant_id, ctx.key_id),
            format!("mf-rl:{{{}}}:key:{}:tpm", ctx.tenant_id, ctx.key_id),
        ],
    )
    .await;
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["tenant_rate_limits"][0]["rpm_limit"] = json!(2);
    snapshot["tenant_rate_limits"][0]["tpm_limit"] = Value::Null;
    snapshot["virtual_keys"][0]["tpm_limit"] = json!(10);
    ctx.apply_snapshot(snapshot.clone());
    let response = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-key-tpm-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(response.status(), 429);
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|v| v.to_str().ok()),
        Some("key")
    );
    assert_eq!(
        response
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("tpm")
    );
    assert_eq!(ctx.mock.calls("primary"), 1);

    // 放开 Key TPM；上一步若误扣租户 RPM，这里只剩 0 次而不是 2 次。
    snapshot["virtual_keys"][0]["tpm_limit"] = Value::Null;
    ctx.apply_snapshot(snapshot);
    for index in 0..2 {
        let response = ctx
            .chat(
                default_chat_body(false),
                &format!("trace-tenant-rpm-ok-{index}-{}", Uuid::new_v4().simple()),
            )
            .await;
        assert_eq!(response.status(), 200);
    }
    let response = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-tenant-rpm-3-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(response.status(), 429);
    assert_eq!(ctx.mock.calls("primary"), 3);
    ctx.finish().await;
}

#[tokio::test]
async fn platform_default_rate_limit_switch_and_tenant_override() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let reset_rate_keys = || async {
        redis_del(
            &ctx.redis,
            &[
                format!("mf-rl:{{{}}}:tenant:rpm", ctx.tenant_id),
                format!("mf-rl:{{{}}}:tenant:tpm", ctx.tenant_id),
                format!("mf-rl:{{{}}}:key:{}:rpm", ctx.tenant_id, ctx.key_id),
                format!("mf-rl:{{{}}}:key:{}:tpm", ctx.tenant_id, ctx.key_id),
            ],
        )
        .await;
    };

    // 开关打开 + 租户未配置：使用平台默认值（这里收紧为 RPM=1 便于验证）。
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["settings"] = json!({
        "platform_rate_limit_enabled": true,
        "platform_default_rpm_limit": 1,
        "platform_default_tpm_limit": 100,
    });
    ctx.apply_snapshot(snapshot.clone());
    let first = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-platform-1-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(first.status(), 200);
    let second = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-platform-2-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(second.status(), 429);
    assert_eq!(
        second
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|v| v.to_str().ok()),
        Some("tenant")
    );
    assert_eq!(
        second
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("rpm")
    );
    assert_eq!(ctx.mock.calls("primary"), 1);

    // 开关关闭 + 租户未配置：不限流。
    reset_rate_keys().await;
    snapshot["settings"]["platform_rate_limit_enabled"] = json!(false);
    ctx.apply_snapshot(snapshot.clone());
    for index in 0..2 {
        let response = ctx
            .chat(
                default_chat_body(false),
                &format!("trace-platform-off-{index}-{}", Uuid::new_v4().simple()),
            )
            .await;
        assert_eq!(response.status(), 200);
    }
    assert_eq!(ctx.mock.calls("primary"), 3);

    // 租户只要配置了 RPM/TPM，就整组采用租户值（不与平台默认混合）。
    // 平台 TPM=1 若被错误混入，第二次请求会 429 tenant tpm；正确结果应允许 2 次后 RPM 才 429。
    reset_rate_keys().await;
    snapshot["settings"] = json!({
        "platform_rate_limit_enabled": true,
        "platform_default_rpm_limit": 1,
        "platform_default_tpm_limit": 1,
    });
    snapshot["tenant_rate_limits"] = json!([{
        "id": "trl-tenant",
        "tenant_id": ctx.tenant_id,
        "alias_id": null,
        "rpm_limit": 2,
        "tpm_limit": null
    }]);
    ctx.apply_snapshot(snapshot);
    for index in 0..2 {
        let response = ctx
            .chat(
                default_chat_body(false),
                &format!("trace-platform-tenant-{index}-{}", Uuid::new_v4().simple()),
            )
            .await;
        assert_eq!(response.status(), 200);
    }
    let third = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-platform-tenant-3-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(third.status(), 429);
    assert_eq!(
        third
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|v| v.to_str().ok()),
        Some("rpm")
    );
    assert_eq!(ctx.mock.calls("primary"), 5);
    ctx.finish().await;
}

#[tokio::test]
async fn tenant_model_rate_limit_uses_model_bucket_and_other_models_use_platform_default() {
    let opts = TestOptions {
        allowed_models: Some(vec!["test-model".to_owned(), "other-model".to_owned()]),
        extra_aliases: vec!["other-model"],
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["settings"] = json!({
        "platform_rate_limit_enabled": true,
        "platform_default_rpm_limit": 2,
        "platform_default_tpm_limit": 1_000_000,
    });
    snapshot["tenant_rate_limits"] = json!([{
        "id": "trl-model",
        "tenant_id": ctx.tenant_id,
        "alias_id": "alias-test-model",
        "rpm_limit": 3,
        "tpm_limit": 1_000_000
    }]);
    ctx.apply_snapshot(snapshot);

    // 模型规则独立 3 次/分钟，不占用平台默认桶。
    for index in 0..3 {
        let response = ctx
            .chat(
                default_chat_body(false),
                &format!("trace-model-rl-{index}-{}", Uuid::new_v4().simple()),
            )
            .await;
        assert_eq!(response.status(), 200);
    }
    let rejected = ctx
        .chat(
            default_chat_body(false),
            &format!("trace-model-rl-4-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(rejected.status(), 429);
    assert_eq!(
        rejected
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|value| value.to_str().ok()),
        Some("tenant_model")
    );
    assert_eq!(
        rejected
            .headers()
            .get("x-mf-ratelimit-dimension")
            .and_then(|value| value.to_str().ok()),
        Some("rpm")
    );
    let body: Value = rejected.json().await.unwrap();
    assert_eq!(body["error"]["code"], "rate_limit_exceeded");
    assert_eq!(ctx.mock.calls("primary"), 3);

    // 同租户其他模型走平台统一配置（RPM=2），与模型规则桶互不影响。
    for index in 0..2 {
        let mut request = default_chat_body(false);
        request["model"] = json!("other-model");
        let response = ctx
            .chat(
                request,
                &format!("trace-other-rl-{index}-{}", Uuid::new_v4().simple()),
            )
            .await;
        assert_eq!(response.status(), 200);
    }
    let mut request = default_chat_body(false);
    request["model"] = json!("other-model");
    let rejected = ctx
        .chat(
            request,
            &format!("trace-other-rl-3-{}", Uuid::new_v4().simple()),
        )
        .await;
    assert_eq!(rejected.status(), 429);
    assert_eq!(
        rejected
            .headers()
            .get("x-mf-ratelimit-scope")
            .and_then(|value| value.to_str().ok()),
        Some("tenant")
    );
    assert_eq!(ctx.mock.calls("primary"), 5);
    ctx.finish().await;
}

#[tokio::test]
async fn ledger_reserve_commit_refund_numeric_and_cold_start() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let mut ledger_ctx = LedgerContext::from_config(&ctx.state.config);
    ledger_ctx.reserve_ttl_secs = 1;
    ledger_ctx.hot_ttl_secs = 1;
    let tenant = ctx.tenant_id.as_str();
    let initial = ctx.wallet_initial_available;

    // 热键缺失 → PG 冷启动（生成代际 gen）
    let reservation_1 = ledger::reserve(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-1",
        1000,
    )
    .await
    .expect("reserve");
    assert!(
        !reservation_1.generation.is_empty(),
        "reserve returns generation"
    );
    assert_eq!(reservation_1.amount_micro, 1000);
    assert_eq!(ctx.bal().await, Some(initial - 1000));
    assert_eq!(ctx.frozen().await, Some(1000));
    assert_eq!(redis_exists(&ctx.redis, "mf-rsv:num-req-1").await, 1);

    // 重复 reserve 幂等（返回当前代际，不重复扣减）
    let duplicate = ledger::reserve(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-1",
        1000,
    )
    .await
    .expect("duplicate reserve");
    assert_eq!(duplicate.generation, reservation_1.generation);
    assert_eq!(ctx.bal().await, Some(initial - 1000));

    // commit: 同代际 → bal += R - A, frozen -= R
    let result = ledger::commit(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-1",
        &reservation_1,
        700,
    )
    .await
    .expect("commit");
    assert_eq!(result.balance_after, initial - 700);
    assert_eq!(ctx.bal().await, Some(initial - 700));
    assert_eq!(ctx.frozen().await, Some(0));
    assert_eq!(redis_exists(&ctx.redis, "mf-rsv:num-req-1").await, 0);

    // reserve → refund: balance 不变、frozen 归零
    let reservation_2 = ledger::reserve(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-2",
        500,
    )
    .await
    .expect("reserve 2");
    assert_eq!(reservation_2.generation, reservation_1.generation);
    assert_eq!(ctx.bal().await, Some(initial - 1200));
    assert_eq!(ctx.frozen().await, Some(500));
    ledger::refund(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-2",
        &reservation_2,
    )
    .await
    .expect("refund");
    assert_eq!(ctx.bal().await, Some(initial - 700));
    assert_eq!(ctx.frozen().await, Some(0));
    assert_eq!(redis_exists(&ctx.redis, "mf-rsv:num-req-2").await, 0);

    // 孤儿预留：TTL（缩短为 1s）过期后热键失效，可重新从 PG 冷启动
    ledger::reserve(
        &ctx.redis,
        ctx.state.db.as_ref(),
        &ledger_ctx,
        tenant,
        "num-req-orphan",
        300,
    )
    .await
    .expect("reserve orphan");
    let mut conn = ctx.redis.connection().await.unwrap();
    let ttl: i64 = redis::cmd("TTL")
        .arg("mf-rsv:num-req-orphan")
        .query_async(&mut conn)
        .await
        .unwrap();
    assert!((0..=1).contains(&ttl) || ttl == 1, "rsv ttl={ttl}");
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(redis_exists(&ctx.redis, "mf-rsv:num-req-orphan").await, 0);
    assert_eq!(ctx.bal().await, None, "hot keys expire");
    let available = ledger::ensure_hot_keys(&ctx.redis, ctx.state.db.as_ref(), &ledger_ctx, tenant)
        .await
        .expect("cold start");
    assert_eq!(available, initial, "cold start reloads from PG wallet");
    ctx.finish().await;
}

#[tokio::test]
async fn strict_redis_unavailable_returns_503_and_soft_spools_event() {
    // strict: Redis 不可用 → 503 billing_unavailable，不调用上游
    let strict_opts = TestOptions {
        strict_mode: true,
        redis_url_override: Some("redis://127.0.0.1:1/0".to_owned()),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(strict_opts).await else {
        return;
    };
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "billing_unavailable");
    assert_eq!(ctx.mock.calls("primary"), 0);
    ctx.finish().await;

    // soft: Redis 不可用 → 放行并写 spool
    let soft_opts = TestOptions {
        strict_mode: false,
        redis_url_override: Some("redis://127.0.0.1:1/0".to_owned()),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(soft_opts).await else {
        return;
    };
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 200, "soft mode fail-open");
    let mut spool_file = None;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Ok(mut entries) = tokio::fs::read_dir(&ctx.spool_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("json") {
                    spool_file = Some(entry.path());
                    break;
                }
            }
        }
        if spool_file.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let spool_path = spool_file.expect("spool file written when Redis is down");
    let content = tokio::fs::read_to_string(&spool_path).await.unwrap();
    let event: Value = serde_json::from_str(&content).unwrap();
    assert_eq!(event["schema_version"], 1);
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["trace_id"], trace);
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    let stem = spool_path.file_stem().unwrap().to_str().unwrap();
    assert_eq!(event["request_id"], stem);
    ctx.finish().await;
}

#[tokio::test]
async fn snapshot_pubsub_hot_reload_and_inflight_pin() {
    let opts = TestOptions {
        with_admin: true,
        spawn_background: true,
        poll_interval_ms: 3_600_000,
        config_revision: 1,
        fx_revision: 3,
        snapshot_hash: "hash-v1",
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    let admin = ctx.admin.clone().expect("mock admin");
    ctx.mock.set_behavior("primary", Behavior::DelayOk(400));

    // 在途请求使用旧快照（revision 1）
    let trace_old = format!("trace-old-{}", Uuid::new_v4().simple());
    let client_old = ctx.client.clone();
    let url_old = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token_old = ctx.key_token.clone();
    let trace_old_task = trace_old.clone();
    let body_old = default_chat_body(false);
    let old_handle = tokio::spawn(async move {
        client_old
            .post(url_old)
            .bearer_auth(token_old)
            .header("X-Trace-Id", trace_old_task)
            .json(&body_old)
            .send()
            .await
            .expect("old request")
    });
    wait_until(
        || ctx.mock.calls("primary") == 1,
        Duration::from_secs(2),
        "old request to reach upstream",
    )
    .await;

    // 后台刷新任务订阅 pub/sub：等待订阅就绪后发布配置版本通知
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut new_snapshot = ctx.snapshot_value.clone();
    new_snapshot["config_revision"] = json!(2);
    new_snapshot["fx_revision"] = json!(4);
    new_snapshot["snapshot_hash"] = json!("hash-v2");
    new_snapshot["aliases"][0]["items"][0]["prices"]["default"] = json!(2_000_000);
    admin.set_snapshot(new_snapshot.clone());

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut notified = false;
    while Instant::now() < deadline {
        redis_publish(&ctx.redis, "mf-cfg:rev", "2").await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        if ctx.state.current_revisions() == (2, 4) {
            notified = true;
            break;
        }
    }
    assert!(notified, "pub/sub notification should hot-reload snapshot");

    // 非法快照保持旧快照
    let mut invalid_snapshot = new_snapshot.clone();
    invalid_snapshot["config_revision"] = json!(3);
    invalid_snapshot["aliases"][0]["currency"] = json!("usd");
    admin.set_snapshot(invalid_snapshot);
    assert!(
        ctx.state.refresh_once().await.is_err(),
        "invalid snapshot rejected"
    );
    assert_eq!(
        ctx.state.current_revisions(),
        (2, 4),
        "keep previous snapshot"
    );
    admin.set_snapshot(new_snapshot.clone());

    // 新请求按新价格（input $2/1M → 2000 micro USD + output 1000 micro USD = 3000 * 7.14 = 21420）
    let trace_new = format!("trace-new-{}", Uuid::new_v4().simple());
    let response_new = ctx.chat(default_chat_body(false), &trace_new).await;
    assert_eq!(response_new.status(), 200);
    let response_old = old_handle.await.expect("join old");
    assert_eq!(response_old.status(), 200);

    let (_, event_old) = wait_event(&ctx.redis, &trace_old, Duration::from_secs(3)).await;
    assert_eq!(event_old["config_revision"], 1);
    assert_eq!(event_old["fx_revision"], 3);
    assert_eq!(event_old["snapshot_hash"], "hash-v1");
    assert_eq!(event_old["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);

    let (_, event_new) = wait_event(&ctx.redis, &trace_new, Duration::from_secs(3)).await;
    assert_eq!(event_new["config_revision"], 2);
    assert_eq!(event_new["fx_revision"], 4);
    assert_eq!(event_new["snapshot_hash"], "hash-v2");
    assert_eq!(event_new["charge"]["charge_cny_micro"], 21420);
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL - 21420)
    );
    assert_eq!(ctx.frozen().await, Some(0));

    // 心跳上报 revision（失败忽略，无阻塞）
    ctx.state.send_heartbeat_once().await;
    let heartbeats = admin.heartbeats();
    let last = heartbeats.last().expect("heartbeat recorded");
    assert_eq!(last["node_id"], "test-node");
    assert_eq!(last["config_revision"], 2);
    assert_eq!(last["fx_revision"], 4);
    ctx.finish().await;
}

#[tokio::test]
async fn client_cancel_refunds_without_output_and_bills_partial_output() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    // 1) 无输出取消 → refund
    ctx.mock.set_behavior("primary", Behavior::RoleOnlyThenHang);
    let trace = format!("trace-cancel-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace).await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("first chunk timeout")
        .expect("first chunk")
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("\"role\":\"assistant\""));
    // 丢弃 stream → 客户端断开
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "canceled");
    assert_eq!(event["error_class"], "client_canceled");
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(ctx.bal().await, Some(ctx.wallet_initial_available));
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    wait_until(
        || ctx.mock.dropped() >= 1,
        Duration::from_secs(2),
        "upstream cancelled",
    )
    .await;

    // 2) 有部分输出取消 → 按估算部分用量 commit
    ctx.mock.set_behavior("primary", Behavior::PartialThenHang);
    let trace = format!("trace-cancel-partial-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace).await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("first chunk timeout")
        .expect("first chunk")
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("hello"));
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "canceled");
    assert_eq!(event["error_class"], "client_canceled");
    let charge = event["charge"]["charge_cny_micro"].as_i64().unwrap();
    assert!(charge > 0, "partial output should be billed");
    assert_eq!(event["charge"]["flags"]["estimated"], true);
    assert_eq!(event["usage"]["estimated"], true);
    assert_eq!(ctx.bal().await, Some(ctx.wallet_initial_available - charge));
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn protocol_not_supported_and_http_auth_matrix() {
    let opts = TestOptions {
        extra_aliases: vec!["other-model"],
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };

    // allowed_models 不含 → 403 model_not_allowed
    let trace = format!("trace-{}", Uuid::new_v4().simple());
    let mut body = default_chat_body(false);
    body["model"] = json!("other-model");
    let response = ctx.chat(body, &trace).await;
    assert_eq!(response.status(), 403);
    let error: Value = response.json().await.unwrap();
    assert_eq!(error["error"]["code"], "model_not_allowed");
    assert_eq!(ctx.mock.calls("primary"), 0);

    // key 停用 / 待审批 / 租户停用 / 空白名单
    let mutations: Vec<(&str, Value, &str)> = vec![
        (
            "disabled",
            json!({"virtual_keys": [{"status": "disabled"}]}),
            "key_disabled",
        ),
        (
            "pending",
            json!({"virtual_keys": [{"approval_status": "pending"}]}),
            "key_pending_approval",
        ),
        (
            "tenant",
            json!({"tenants": [{"status": "disabled"}]}),
            "tenant_disabled",
        ),
    ];
    for (label, mutation, expected_code) in mutations {
        let mut snapshot = ctx.snapshot_value.clone();
        if let Some(keys) = mutation["virtual_keys"].as_array() {
            for (field, value) in keys[0].as_object().unwrap() {
                snapshot["virtual_keys"][0][field] = value.clone();
            }
        }
        if let Some(tenants) = mutation["tenants"].as_array() {
            for (field, value) in tenants[0].as_object().unwrap() {
                snapshot["tenants"][0][field] = value.clone();
            }
        }
        ctx.apply_snapshot(snapshot);
        let trace = format!("trace-{label}-{}", Uuid::new_v4().simple());
        let response = ctx.chat(default_chat_body(false), &trace).await;
        assert_eq!(response.status(), 403, "{label}");
        let error: Value = response.json().await.unwrap();
        assert_eq!(error["error"]["code"], expected_code, "{label}");
    }

    // allowed_models 空数组 = 拒绝所有模型，/v1/models 返回空
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["virtual_keys"][0]["allowed_models"] = json!([]);
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-empty-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 403);
    let error: Value = response.json().await.unwrap();
    assert_eq!(error["error"]["code"], "model_not_allowed");
    let models: Value = ctx
        .client
        .get(format!("{}/v1/models", ctx.gateway_url))
        .bearer_auth(&ctx.key_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(models["data"].as_array().unwrap().len(), 0);

    // 路由协议均未实现 → 501 protocol_not_supported
    let proto_opts = TestOptions {
        routes: vec![(0, "upstream-model", 10, 1, vec!["gemini_generate_content"])],
        ..TestOptions::default()
    };
    let Some(ctx2) = TestEnv::start(proto_opts).await else {
        return;
    };
    let trace = format!("trace-proto-{}", Uuid::new_v4().simple());
    let response = ctx2.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 501);
    let error: Value = response.json().await.unwrap();
    assert_eq!(error["error"]["code"], "protocol_not_supported");
    assert_eq!(ctx2.mock.calls("primary"), 0);
    ctx2.finish().await;
    ctx.finish().await;
}

#[tokio::test]
async fn concurrent_requests_report_inflight_ttft_and_metrics() {
    let opts = TestOptions {
        channels: vec![("ch-primary", "primary", "sk-upstream-primary-1234")],
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior("primary", Behavior::DelayOk(150));
    let mut handles = Vec::new();
    let mut traces = Vec::new();
    for _ in 0..6 {
        let trace = format!("trace-conc-{}", Uuid::new_v4().simple());
        traces.push(trace.clone());
        let client = ctx.client.clone();
        let url = format!("{}/v1/chat/completions", ctx.gateway_url);
        let token = ctx.key_token.clone();
        handles.push(tokio::spawn(async move {
            let response = client
                .post(url)
                .bearer_auth(token)
                .header("X-Trace-Id", trace)
                .json(&default_chat_body(false))
                .send()
                .await
                .expect("send");
            assert_eq!(response.status(), 200);
        }));
    }
    for handle in handles {
        handle.await.expect("join");
    }
    assert_eq!(ctx.mock.calls("primary"), 6);
    let mut max_inflight_at_start = -1i64;
    for trace in &traces {
        let (_, event) = wait_event(&ctx.redis, trace, Duration::from_secs(3)).await;
        assert_eq!(event["outcome"], "success");
        let ttft = event["ttft_ms"].as_i64().expect("ttft recorded");
        let duration = event["duration_ms"].as_i64().expect("duration");
        assert!(ttft <= duration, "ttft {ttft} <= duration {duration}");
        assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
        let inflight = event["inflight_at_start"].as_i64().unwrap();
        assert!(inflight >= 0);
        max_inflight_at_start = max_inflight_at_start.max(inflight);
    }
    assert!(
        max_inflight_at_start >= 1,
        "concurrent requests should observe inflight_at_start >= 1"
    );
    let metrics_text = ctx
        .client
        .get(format!("{}/metrics", ctx.gateway_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let metrics = parse_metrics(&metrics_text);
    assert_eq!(
        metrics.get("mf_gateway_requests_total{status=\"success\",model=\"test-model\"}"),
        Some(&6.0)
    );
    assert_eq!(metrics.get("mf_gateway_duration_ms_count"), Some(&6.0));
    assert_eq!(metrics.get("mf_gateway_inflight"), Some(&0.0));
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL * 6)
    );
    assert_eq!(ctx.frozen().await, Some(0));
    ctx.finish().await;
}

#[tokio::test]
async fn no_snapshot_fail_closed_health_and_readyz() {
    // 不依赖 PG/Redis：无快照就绪探针 503、业务 503、存活 200
    let mut config = GatewayConfig::for_tests("redis://127.0.0.1:1/0".to_owned(), TEST_KEY);
    config.heartbeat_interval = Duration::from_secs(60);
    let state = AppState::new(config).await.expect("state");
    let gateway_url = spawn_router(build_app(state)).await;
    let client = test_client();
    let healthz = client
        .get(format!("{gateway_url}/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(healthz.status(), 200);
    let livez = client
        .get(format!("{gateway_url}/livez"))
        .send()
        .await
        .unwrap();
    assert_eq!(livez.status(), 200);
    let readyz = client
        .get(format!("{gateway_url}/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(readyz.status(), 503);
    let response = client
        .post(format!("{gateway_url}/v1/chat/completions"))
        .bearer_auth("sk-mf-any")
        .json(&json!({"model": "test-model", "messages": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "gateway_unavailable");
    let metrics = client
        .get(format!("{gateway_url}/metrics"))
        .send()
        .await
        .unwrap();
    assert_eq!(metrics.status(), 200);
    let parsed = parse_metrics(&metrics.text().await.unwrap());
    assert_eq!(parsed.get("mf_gateway_inflight"), Some(&0.0));
}

#[tokio::test]
async fn hot_key_ttl_expiry_commit_and_refund_are_correct() {
    let opts = TestOptions {
        hot_key_ttl_secs: 1,
        reserve_ttl_secs: 900,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };

    // 1) 取消退款：热键 1s 过期后断开 → 余额应保持 initial，不得多记 R
    ctx.mock.set_behavior("primary", Behavior::RoleOnlyThenHang);
    let trace_cancel = format!("trace-hot-cancel-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace_cancel).await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("first chunk timeout")
        .expect("first chunk")
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("\"role\":\"assistant\""));
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-bal:{}", ctx.tenant_id)).await,
        0,
        "hot keys must have expired before client cancels"
    );
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace_cancel, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "canceled");
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available),
        "refund after hot TTL expiry must not overcredit R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );

    // 2) 成功 commit：热键 1s 过期、上游 1.5s → 余额 = initial - A、frozen = 0
    ctx.mock.set_behavior("primary", Behavior::DelayOk(1500));
    let trace = format!("trace-hot-commit-{}", Uuid::new_v4().simple());
    let client = ctx.client.clone();
    let url = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token = ctx.key_token.clone();
    let trace_task = trace.clone();
    let handle = tokio::spawn(async move {
        client
            .post(url)
            .bearer_auth(token)
            .header("X-Trace-Id", trace_task)
            .json(&default_chat_body(false))
            .send()
            .await
            .expect("send")
    });
    wait_until(
        || ctx.mock.calls("primary") == 1,
        Duration::from_secs(2),
        "long request reaches upstream",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-bal:{}", ctx.tenant_id)).await,
        0,
        "hot keys must expire mid-flight"
    );
    let response = handle.await.expect("join long request");
    assert_eq!(response.status(), 200);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert!(event["duration_ms"].as_i64().unwrap() >= 1500);
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL),
        "commit after hot TTL expiry must not overcredit R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn rsv_ttl_expiry_commit_and_refund_are_correct() {
    let opts = TestOptions {
        hot_key_ttl_secs: 300,
        reserve_ttl_secs: 1,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };

    // 1) 取消退款：rsv 1s 过期但热键仍在 → 余额应保持 initial、frozen 归零
    ctx.mock.set_behavior("primary", Behavior::RoleOnlyThenHang);
    let trace_cancel = format!("trace-rsv-cancel-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace_cancel).await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("first chunk timeout")
        .expect("first chunk")
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("\"role\":\"assistant\""));
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-bal:{}", ctx.tenant_id)).await,
        1,
        "hot keys should still exist (TTL 300s)"
    );
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace_cancel, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "canceled");
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available),
        "refund with expired rsv must restore full R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );

    // 2) 成功 commit：rsv 1s 过期、上游 1.5s → 余额 = initial - A、frozen = 0
    ctx.mock.set_behavior("primary", Behavior::DelayOk(1500));
    let trace = format!("trace-rsv-commit-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 200);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert!(event["duration_ms"].as_i64().unwrap() >= 1500);
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL),
        "commit with expired rsv must release R correctly"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn non_stream_commit_failure_writes_event_and_spool() {
    // A) commit 失败但 Redis/Stream 可用 → 事件写入 mf-usage:stream
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    ctx.mock.set_behavior("primary", Behavior::DelayOk(250));
    let trace = format!("trace-commit-fail-{}", Uuid::new_v4().simple());
    let client = ctx.client.clone();
    let url = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token = ctx.key_token.clone();
    let trace_task = trace.clone();
    let handle = tokio::spawn(async move {
        client
            .post(url)
            .bearer_auth(token)
            .header("X-Trace-Id", trace_task)
            .json(&default_chat_body(false))
            .send()
            .await
            .expect("send")
    });
    wait_until(
        || ctx.mock.calls("primary") == 1,
        Duration::from_secs(2),
        "request reached upstream before commit failure",
    )
    .await;
    // 破坏热键字符串使 commit Lua 报错（reserve 已成功）
    redis_set(
        &ctx.redis,
        &format!("mf-bal:{}", ctx.tenant_id),
        "corrupt-not-int",
    )
    .await;
    let response = handle.await.expect("join");
    assert_eq!(response.status(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "billing_unavailable");
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "internal");
    assert_eq!(event["http_status"], 503);
    assert_eq!(event["error"]["code"], "billing_unavailable");
    assert_eq!(event["error"]["type"], "billing_error");
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
    assert_eq!(event["reserve_mode"], "strict");
    assert_eq!(event["context"]["alias"], "test-model");
    assert_eq!(event["trace_id"], trace);
    assert_eq!(event["perf"]["attempts"][0]["status"], "success");
    let request_id = event["request_id"].as_str().unwrap();
    redis_del(&ctx.redis, &[format!("mf-rsv:{request_id}")]).await;
    ctx.finish().await;

    // B) commit 失败且 XADD 也失败 → 事件落 spool（基于 MF_TEST_REDIS_URL 派生隔离 db）
    let spool_redis_url = isolated_spool_redis_url(&test_redis_url());
    let opts = TestOptions {
        redis_url_override: Some(spool_redis_url),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    redis_del(&ctx.redis, &["mf-usage:stream".to_owned()]).await;
    redis_set(&ctx.redis, "mf-usage:stream", "not-a-stream").await;
    ctx.mock.set_behavior("primary", Behavior::DelayOk(250));
    let trace = format!("trace-commit-spool-{}", Uuid::new_v4().simple());
    let client = ctx.client.clone();
    let url = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token = ctx.key_token.clone();
    let trace_task = trace.clone();
    let handle = tokio::spawn(async move {
        client
            .post(url)
            .bearer_auth(token)
            .header("X-Trace-Id", trace_task)
            .json(&default_chat_body(false))
            .send()
            .await
            .expect("send")
    });
    wait_until(
        || ctx.mock.calls("primary") == 1,
        Duration::from_secs(2),
        "request reached upstream (spool case)",
    )
    .await;
    redis_set(
        &ctx.redis,
        &format!("mf-bal:{}", ctx.tenant_id),
        "corrupt-not-int",
    )
    .await;
    let response = handle.await.expect("join");
    assert_eq!(response.status(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "billing_unavailable");
    let spool_path = wait_for_spool_file(&ctx.spool_dir, Duration::from_secs(3)).await;
    let spool_event: Value =
        serde_json::from_str(&tokio::fs::read_to_string(&spool_path).await.unwrap()).unwrap();
    assert_eq!(spool_event["outcome"], "error");
    assert_eq!(spool_event["error_class"], "internal");
    assert_eq!(spool_event["error"]["code"], "billing_unavailable");
    assert_eq!(spool_event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(spool_event["reserve_amount_micro"], EXPECTED_RESERVE);
    assert_eq!(spool_event["trace_id"], trace);
    let request_id = spool_event["request_id"].as_str().unwrap().to_owned();
    assert_eq!(
        spool_path.file_stem().unwrap().to_str().unwrap(),
        request_id
    );
    redis_del(
        &ctx.redis,
        &[
            "mf-usage:stream".to_owned(),
            format!("mf-rsv:{request_id}"),
            format!("mf-bal:{}", ctx.tenant_id),
            format!("mf-frozen:{}", ctx.tenant_id),
        ],
    )
    .await;
    ctx.finish().await;
}

#[tokio::test]
async fn soft_mode_commit_deducts_actual_without_reserve_credit() {
    let opts = TestOptions {
        strict_mode: false,
        balance: 10_000_000,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };

    // 非流式成功：balance = initial - A、frozen = 0
    let trace = format!("trace-soft-nonstream-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(false), &trace).await;
    assert_eq!(response.status(), 200);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["reserve_mode"], "soft");
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(
        ctx.bal().await,
        Some(10_000_000 - EXPECTED_ACTUAL),
        "soft non-stream must only deduct actual A, never credit R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );

    // 流式成功：balance = initial - 2A、frozen = 0
    ctx.mock.set_behavior("primary", Behavior::OkStream);
    let trace = format!("trace-soft-stream-{}", Uuid::new_v4().simple());
    let response = ctx.chat(default_chat_body(true), &trace).await;
    assert_eq!(response.status(), 200);
    let mut body = String::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.push_str(&String::from_utf8_lossy(&chunk.unwrap()));
    }
    assert!(body.contains("[DONE]"));
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["reserve_mode"], "soft");
    assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    assert_eq!(
        ctx.bal().await,
        Some(10_000_000 - EXPECTED_ACTUAL * 2),
        "soft stream must only deduct actual A, never credit R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    let request_id = event["request_id"].as_str().unwrap();
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn concurrent_long_requests_after_hot_key_ttl_expiry_settle_without_overcredit() {
    let opts = TestOptions {
        hot_key_ttl_secs: 1,
        reserve_ttl_secs: 900,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior("primary", Behavior::DelayOk(1500));
    let mut handles = Vec::new();
    let mut traces = Vec::new();
    for _ in 0..2 {
        let trace = format!("trace-conc-long-{}", Uuid::new_v4().simple());
        traces.push(trace.clone());
        let client = ctx.client.clone();
        let url = format!("{}/v1/chat/completions", ctx.gateway_url);
        let token = ctx.key_token.clone();
        let body = default_chat_body(false);
        handles.push(tokio::spawn(async move {
            client
                .post(url)
                .bearer_auth(token)
                .header("X-Trace-Id", trace)
                .json(&body)
                .send()
                .await
                .expect("send")
        }));
    }
    wait_until(
        || ctx.mock.calls("primary") == 2,
        Duration::from_secs(2),
        "both long requests reached upstream",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-bal:{}", ctx.tenant_id)).await,
        0,
        "hot keys expired mid-flight"
    );
    for handle in handles {
        let response = handle.await.expect("join");
        assert_eq!(response.status(), 200);
    }
    let mut request_ids = Vec::new();
    for trace in &traces {
        let (_, event) = wait_event(&ctx.redis, trace, Duration::from_secs(3)).await;
        assert_eq!(event["outcome"], "success");
        assert_eq!(event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
        assert_eq!(event["reserve_amount_micro"], EXPECTED_RESERVE);
        request_ids.push(event["request_id"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL * 2),
        "two long requests after hot TTL expiry must settle without overcrediting R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    for request_id in request_ids {
        assert_eq!(
            redis_exists(&ctx.redis, &format!("mf-rsv:{request_id}")).await,
            0
        );
    }
    ctx.finish().await;
}

#[tokio::test]
async fn long_request_with_intervening_short_request_settles_without_overcredit() {
    let opts = TestOptions {
        hot_key_ttl_secs: 1,
        reserve_ttl_secs: 900,
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior("primary", Behavior::DelayOk(1800));
    let trace_long = format!("trace-interleave-long-{}", Uuid::new_v4().simple());
    let client = ctx.client.clone();
    let url = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token = ctx.key_token.clone();
    let trace_long_task = trace_long.clone();
    let body = default_chat_body(false);
    let long_handle = tokio::spawn(async move {
        client
            .post(url)
            .bearer_auth(token)
            .header("X-Trace-Id", trace_long_task)
            .json(&body)
            .send()
            .await
            .expect("send long")
    });
    wait_until(
        || ctx.mock.calls("primary") == 1,
        Duration::from_secs(2),
        "long request reached upstream",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-bal:{}", ctx.tenant_id)).await,
        0,
        "hot keys expired while long request in flight"
    );
    // 短请求重建热键（新代际）
    ctx.mock.set_behavior("primary", Behavior::OkNonStream);
    let trace_short = format!("trace-interleave-short-{}", Uuid::new_v4().simple());
    let short_response = ctx.chat(default_chat_body(false), &trace_short).await;
    assert_eq!(short_response.status(), 200);
    let (_, short_event) = wait_event(&ctx.redis, &trace_short, Duration::from_secs(3)).await;
    assert_eq!(short_event["outcome"], "success");
    assert_eq!(short_event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    let short_request_id = short_event["request_id"].as_str().unwrap().to_owned();

    let long_response = long_handle.await.expect("join long");
    assert_eq!(long_response.status(), 200);
    let (_, long_event) = wait_event(&ctx.redis, &trace_long, Duration::from_secs(3)).await;
    assert_eq!(long_event["outcome"], "success");
    assert_eq!(long_event["charge"]["charge_cny_micro"], EXPECTED_ACTUAL);
    let long_request_id = long_event["request_id"].as_str().unwrap().to_owned();

    assert_eq!(
        ctx.bal().await,
        Some(ctx.wallet_initial_available - EXPECTED_ACTUAL * 2),
        "long request committing after short rebuild must subtract A only, not credit R"
    );
    assert_eq!(ctx.frozen().await, Some(0));
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{short_request_id}")).await,
        0
    );
    assert_eq!(
        redis_exists(&ctx.redis, &format!("mf-rsv:{long_request_id}")).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn docs_openapi_and_root_redirect_work_without_snapshot() {
    // 文档端点不鉴权、不访问快照：即使快照未加载也应 200
    let mut config = GatewayConfig::for_tests("redis://127.0.0.1:1/0".to_owned(), TEST_KEY);
    config.heartbeat_interval = Duration::from_secs(60);
    let state = AppState::new(config).await.expect("state");
    let gateway_url = spawn_router(build_app(state)).await;
    let client = test_client();

    let docs = client
        .get(format!("{gateway_url}/docs"))
        .send()
        .await
        .unwrap();
    assert_eq!(docs.status(), 200);
    let content_type = docs
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert!(
        content_type.contains("text/html"),
        "content-type={content_type}"
    );
    let html = docs.text().await.unwrap();
    assert!(html.contains("swagger-ui"));
    assert!(html.contains("/openapi.json"));
    assert!(html.contains("ModelFerry Gateway Docs"));
    assert!(html.contains("SwaggerUIBundle"));
    assert!(
        html.contains("rel=\"icon\"") && html.contains("href=\"data:,\""),
        "docs HTML must declare an inline data favicon to avoid /favicon.ico 404"
    );

    let openapi_response = client
        .get(format!("{gateway_url}/openapi.json"))
        .send()
        .await
        .unwrap();
    assert_eq!(openapi_response.status(), 200);
    let doc: Value = openapi_response.json().await.unwrap();
    assert_eq!(doc["openapi"], "3.1.0");
    assert_eq!(doc["info"]["title"], "ModelFerry Gateway API");
    assert!(doc["info"]["version"].as_str().is_some());
    assert_eq!(doc["servers"][0]["url"], "/");
    for path in [
        "/v1/chat/completions",
        "/v1/models",
        "/healthz",
        "/livez",
        "/readyz",
        "/metrics",
    ] {
        assert!(doc["paths"].get(path).is_some(), "missing path {path}");
    }
    assert_eq!(
        doc["components"]["securitySchemes"]["bearerAuth"]["type"],
        "http"
    );
    assert_eq!(
        doc["components"]["securitySchemes"]["bearerAuth"]["scheme"],
        "bearer"
    );
    let chat_op = &doc["paths"]["/v1/chat/completions"]["post"];
    assert!(
        chat_op["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry.get("bearerAuth").is_some()),
        "chat completions must declare bearerAuth"
    );
    let responses = &chat_op["responses"];
    for code in [
        "200", "400", "401", "402", "403", "429", "500", "502", "503",
    ] {
        assert!(responses.get(code).is_some(), "missing response {code}");
    }
    assert!(responses["200"]["content"]
        .get("application/json")
        .is_some());
    assert!(responses["200"]["content"]
        .get("text/event-stream")
        .is_some());
    let request_schema = &doc["components"]["schemas"]["ChatCompletionRequest"];
    assert_eq!(request_schema["required"], json!(["model", "messages"]));
    assert_eq!(
        request_schema["properties"]["stream_options"]["properties"]["include_usage"]["type"],
        "boolean"
    );
    assert_eq!(request_schema["additionalProperties"], true);
    for schema in [
        "ChatCompletionRequest",
        "ChatCompletionResponse",
        "ModelList",
        "Model",
        "ErrorResponse",
        "HealthResponse",
    ] {
        assert!(
            doc["components"]["schemas"].get(schema).is_some(),
            "missing schema {schema}"
        );
    }
    let models_op = &doc["paths"]["/v1/models"]["get"];
    assert!(models_op["security"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry.get("bearerAuth").is_some()));
    assert!(doc["paths"]["/readyz"]["get"]["responses"]
        .get("503")
        .is_some());

    // `/` 302 重定向到 `/docs`（测试客户端不跟随重定向）
    let redirect_client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let root = redirect_client
        .get(format!("{gateway_url}/"))
        .send()
        .await
        .unwrap();
    assert!(root.status().is_redirection(), "status={}", root.status());
    assert_eq!(
        root.headers()
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some("/docs")
    );

    // 文档端点不影响既有行为：无快照 readyz 仍 503、/healthz 200
    let readyz = client
        .get(format!("{gateway_url}/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(readyz.status(), 503);
    let healthz = client
        .get(format!("{gateway_url}/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(healthz.status(), 200);
}
