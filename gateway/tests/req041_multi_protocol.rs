//! REQ-041 网关集成测试：三入口（chat/responses/messages）× 三上游协议（mock 上游），
//! passthrough / canonical 翻译（非流式 + 流式）、多协议路由/fallback、按上游协议计费与事件、
//! entry_protocols 禁用、无可用路由、x-api-key 认证、/v1/models supported_entry_protocols、
//! 原始 usage 捕获与入口协议错误格式。

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap};
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use bytes::Bytes;
use futures_util::StreamExt;
use gateway::build_app;
use gateway::config::GatewayConfig;
use gateway::infra::redis::RedisHandle;
use gateway::snapshot::SnapshotPayload;
use gateway::state::AppState;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

const TEST_KEY: [u8; 32] = [9u8; 32];
const OPENAI_CHAT: &str = "openai_chat";
const OPENAI_RESPONSES: &str = "openai_responses";
const ANTHROPIC_MESSAGES: &str = "anthropic_messages";
const GEMINI: &str = "gemini_generate_content";
const RESERVE_EXPECTED: i64 = 928;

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
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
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
    let Ok(mut conn) = redis.connection().await else {
        return;
    };
    let _: Result<(), _> = redis::cmd("SET")
        .arg(key)
        .arg(value)
        .query_async(&mut conn)
        .await;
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

// ---------- 隔离 PG ----------

struct IsolatedDb {
    admin_url: String,
    db_name: String,
    db_url: String,
    pool: PgPool,
}

impl IsolatedDb {
    async fn create(admin_url: &str) -> Self {
        let db_name = format!("mf_gw_req041_{}", Uuid::new_v4().simple());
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

// ---------- Mock 上游（三协议） ----------

#[derive(Clone, Debug)]
enum Behavior {
    Ok,
    Status(u16, String),
    /// Chat 流式仅在上游请求携带 `stream_options.include_usage=true` 时返回 usage 事件。
    StreamRequireIncludeUsage,
    /// HTTP 200 SSE 流中发送协议级错误事件（无模型输出）。
    StreamErrorEvent,
    /// HTTP 200 SSE 先输出部分文本再发送协议级错误事件。
    StreamPartialThenError,
    /// 非流式/流式返回含缓存 token 的 usage，用于验证跨协议 usage 映射。
    CacheUsage,
    /// 流式发送完整终态事件后保持上游连接不关闭，模拟客户端先断开。
    StreamCompletedHold,
    /// 流式返回 200 SSE 头后挂起不发送任何 chunk（验证 idle/总时长超时）。
    StreamHeadersHang,
    /// 流式返回部分输出后连接中途断开（body stream 错误）。
    StreamMidBroken,
    /// 流式发送协议级错误事件后保持连接，验证错误后客户端断开不误记 canceled。
    StreamErrorThenHold,
}

#[derive(Default)]
struct MockShared {
    behaviors: Mutex<HashMap<String, Behavior>>,
    calls: Mutex<HashMap<String, usize>>,
    protocols: Mutex<HashMap<String, Vec<String>>>,
    requests: Mutex<HashMap<String, Vec<Value>>>,
    auth_headers: Mutex<HashMap<String, Vec<String>>>,
}

#[derive(Clone)]
struct MockUpstream {
    base_url: String,
    shared: Arc<MockShared>,
}

impl MockUpstream {
    async fn start() -> Self {
        let shared = Arc::new(MockShared::default());
        let app = Router::new()
            .route("/mock/{channel}/chat/completions", post(mock_chat))
            .route("/mock/{channel}/responses", post(mock_responses))
            .route("/mock/{channel}/v1/messages", post(mock_messages))
            .route(
                "/mock/{channel}/v1beta/models/{model_action}",
                post(mock_gemini),
            )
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

    fn protocols(&self, channel: &str) -> Vec<String> {
        self.shared
            .protocols
            .lock()
            .unwrap()
            .get(channel)
            .cloned()
            .unwrap_or_default()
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
}

async fn mock_chat(
    State(shared): State<Arc<MockShared>>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    mock_handler(shared, channel, OPENAI_CHAT, headers, body).await
}

async fn mock_responses(
    State(shared): State<Arc<MockShared>>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    mock_handler(shared, channel, OPENAI_RESPONSES, headers, body).await
}

async fn mock_messages(
    State(shared): State<Arc<MockShared>>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    mock_handler(shared, channel, ANTHROPIC_MESSAGES, headers, body).await
}

async fn mock_gemini(
    State(shared): State<Arc<MockShared>>,
    Path((channel, model_action)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let (model, action) = model_action
        .rsplit_once(':')
        .map(|(model, action)| (model.to_owned(), action.to_owned()))
        .unwrap_or((model_action.clone(), String::new()));
    let stream = action.starts_with("streamGenerateContent");
    mock_handler_with(
        shared,
        channel,
        GEMINI,
        headers,
        body,
        Some((model, stream)),
    )
    .await
}

fn chat_usage(stream: bool) -> Value {
    json!({
        "prompt_tokens": 100,
        "completion_tokens": 50,
        "total_tokens": 150,
        "prompt_tokens_details": {"cached_tokens": 0},
        "completion_tokens_details": {"reasoning_tokens": 0},
        "custom": {"stream": stream, "source": "chat"}
    })
}

fn responses_usage(stream: bool) -> Value {
    json!({
        "input_tokens": 200,
        "output_tokens": 150,
        "total_tokens": 350,
        "output_tokens_details": {"reasoning_tokens": 50},
        "custom": {"stream": stream, "source": "responses"}
    })
}

fn cache_usage_for(protocol: &str) -> Value {
    match protocol {
        OPENAI_CHAT => json!({
            "prompt_tokens": 100,
            "completion_tokens": 50,
            "total_tokens": 150,
            "prompt_tokens_details": {"cached_tokens": 30, "cache_write_tokens": 20},
            "completion_tokens_details": {"reasoning_tokens": 5}
        }),
        OPENAI_RESPONSES => json!({
            "input_tokens": 7431,
            "output_tokens": 350,
            "total_tokens": 7781,
            "input_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 7428},
            "output_tokens_details": {"reasoning_tokens": 61}
        }),
        _ => json!({
            "input_tokens": 300,
            "output_tokens": 150,
            "cache_read_input_tokens": 5,
            "cache_creation_input_tokens": 3,
            "output_tokens_details": {"thinking_tokens": 9}
        }),
    }
}

fn non_stream_cache_payload(protocol: &str, model: &str) -> Value {
    let mut payload = non_stream_payload(protocol, model);
    payload["usage"] = cache_usage_for(protocol);
    payload
}

fn stream_chunks_cache(protocol: &str, model: &str) -> Vec<Bytes> {
    match protocol {
        OPENAI_RESPONSES => vec![
            sse_chunk(
                &json!({
                    "type": "response.created",
                    "response": {
                        "id": "resp-cache",
                        "object": "response",
                        "status": "in_progress",
                        "model": model,
                        "output": []
                    }
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({
                    "type": "response.output_text.delta",
                    "sequence_number": 1,
                    "item_id": "msg_up",
                    "output_index": 0,
                    "content_index": 0,
                    "delta": "hello from responses"
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({
                    "type": "response.completed",
                    "sequence_number": 2,
                    "response": {
                        "id": "resp-cache",
                        "object": "response",
                        "status": "completed",
                        "model": model,
                        "output": [{
                            "type": "message",
                            "id": "msg_up",
                            "role": "assistant",
                            "status": "completed",
                            "content": [{"type": "output_text", "text": "hello from responses"}]
                        }],
                        "usage": cache_usage_for(OPENAI_RESPONSES)
                    }
                })
                .to_string(),
            ),
        ],
        _ => stream_chunks(protocol, model),
    }
}

fn anthropic_usage(stream: bool) -> Value {
    json!({
        "input_tokens": 300,
        "output_tokens": 150,
        "cache_read_input_tokens": 5,
        "custom": {"stream": stream, "source": "anthropic"}
    })
}

fn gemini_usage(stream: bool) -> Value {
    json!({
        "promptTokenCount": 100,
        "candidatesTokenCount": 50,
        "totalTokenCount": 150,
        "cachedContentTokenCount": 0,
        "thoughtsTokenCount": 0,
        "custom": {"stream": stream, "source": "gemini"}
    })
}

fn sse_chunk(payload: &str) -> Bytes {
    Bytes::from(format!("data: {payload}\n\n"))
}

fn sse_event(name: &str, payload: &Value) -> Bytes {
    Bytes::from(format!("event: {name}\ndata: {payload}\n\n"))
}

fn short_name(protocol: &str) -> &'static str {
    match protocol {
        OPENAI_CHAT => "chat",
        OPENAI_RESPONSES => "responses",
        ANTHROPIC_MESSAGES => "anthropic",
        _ => "gemini",
    }
}

fn non_stream_payload(protocol: &str, model: &str) -> Value {
    let text = format!("hello from {}", short_name(protocol));
    match protocol {
        OPENAI_CHAT => json!({
            "id": "chatcmpl-up",
            "object": "chat.completion",
            "model": model,
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": text},
                "finish_reason": "stop"
            }],
            "usage": chat_usage(false)
        }),
        OPENAI_RESPONSES => json!({
            "id": "resp-up",
            "object": "response",
            "status": "completed",
            "model": model,
            "output": [{
                "type": "message",
                "id": "msg_up",
                "role": "assistant",
                "status": "completed",
                "content": [{"type": "output_text", "text": text}]
            }],
            "output_text": text,
            "usage": responses_usage(false)
        }),
        GEMINI => json!({
            "candidates": [{
                "index": 0,
                "content": {"role": "model", "parts": [{"text": text}]},
                "finishReason": "STOP"
            }],
            "usageMetadata": gemini_usage(false),
            "modelVersion": model,
            "responseId": "gem-resp"
        }),
        _ => json!({
            "id": "msg-up",
            "type": "message",
            "role": "assistant",
            "model": model,
            "content": [{"type": "text", "text": text}],
            "stop_reason": "end_turn",
            "stop_sequence": null,
            "usage": anthropic_usage(false)
        }),
    }
}

fn stream_chunks_without_usage(protocol: &str, model: &str) -> Vec<Bytes> {
    stream_chunks(protocol, model)
        .into_iter()
        .filter(|chunk| !String::from_utf8_lossy(chunk).contains("\"usage\""))
        .collect()
}

fn stream_error_chunks(_protocol: &str, partial: bool) -> Vec<Bytes> {
    let mut chunks = Vec::new();
    if partial {
        chunks.push(sse_chunk(
            &json!({
                "id": "chatcmpl-err", "model": "up-chat",
                "choices": [{"index": 0, "delta": {"role": "assistant", "content": "partial "}, "finish_reason": null}]
            })
            .to_string(),
        ));
    }
    chunks.push(sse_chunk(
        &json!({
            "error": {"code": "overloaded", "type": "server_error", "message": "upstream overloaded"}
        })
        .to_string(),
    ));
    chunks
}

fn sse_response(chunks: Vec<Bytes>, channel: &str) -> Response {
    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let channel = channel.to_owned();
    tokio::spawn(async move {
        for chunk in chunks {
            if tx.send(Ok(chunk)).await.is_err() {
                break;
            }
        }
    });
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header("x-request-id", format!("up-req-{channel}-stream"))
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .unwrap()
}

fn sse_response_hold(chunks: Vec<Bytes>, channel: &str) -> Response {
    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let channel = channel.to_owned();
    tokio::spawn(async move {
        for chunk in chunks {
            if tx.send(Ok(chunk)).await.is_err() {
                return;
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    });
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header("x-request-id", format!("up-req-{channel}-stream"))
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .unwrap()
}

fn sse_response_hang(channel: &str) -> Response {
    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(4);
    let channel = channel.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        drop(tx);
    });
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header("x-request-id", format!("up-req-{channel}-hang"))
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .unwrap()
}

fn sse_response_broken(first: Option<Bytes>, channel: &str) -> Response {
    let mut chunks: Vec<Result<Bytes, std::io::Error>> = Vec::new();
    if let Some(first) = first {
        chunks.push(Ok(first));
    }
    chunks.push(Err(std::io::Error::new(
        std::io::ErrorKind::ConnectionReset,
        "upstream connection reset",
    )));
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header("x-request-id", format!("up-req-{channel}-broken"))
        .body(Body::from_stream(futures_util::stream::iter(chunks)))
        .unwrap()
}

fn stream_chunks(protocol: &str, model: &str) -> Vec<Bytes> {
    let first = "hello ";
    let second = match protocol {
        OPENAI_CHAT => "from chat",
        OPENAI_RESPONSES => "from responses",
        _ => "from anthropic",
    };
    match protocol {
        OPENAI_CHAT => vec![
            sse_chunk(
                &json!({
                    "id": "chatcmpl-s", "model": model,
                    "choices": [{"index": 0, "delta": {"role": "assistant", "content": first}, "finish_reason": null}]
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({
                    "id": "chatcmpl-s", "model": model,
                    "choices": [{"index": 0, "delta": {"content": second}, "finish_reason": "stop"}]
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({
                    "id": "chatcmpl-s", "model": model,
                    "choices": [],
                    "usage": chat_usage(true)
                })
                .to_string(),
            ),
            sse_chunk("[DONE]"),
        ],
        OPENAI_RESPONSES => {
            let mut usage = responses_usage(true);
            if let Some(object) = usage.as_object_mut() {
                object.remove("custom");
            }
            let mut usage_with_custom = usage.clone();
            usage_with_custom["custom"] = json!({"stream": true, "source": "responses"});
            vec![
                sse_event(
                    "response.created",
                    &json!({
                        "type": "response.created", "sequence_number": 0,
                        "response": {"id": "resp-s", "object": "response", "status": "in_progress", "model": model, "output": []}
                    }),
                ),
                sse_event(
                    "response.output_text.delta",
                    &json!({
                        "type": "response.output_text.delta", "sequence_number": 1,
                        "item_id": "msg_s", "output_index": 0, "content_index": 0, "delta": first
                    }),
                ),
                sse_event(
                    "response.output_text.delta",
                    &json!({
                        "type": "response.output_text.delta", "sequence_number": 2,
                        "item_id": "msg_s", "output_index": 0, "content_index": 0, "delta": second
                    }),
                ),
                sse_event(
                    "response.completed",
                    &json!({
                        "type": "response.completed", "sequence_number": 3,
                        "response": {
                            "id": "resp-s", "object": "response", "status": "completed", "model": model,
                            "output": [{"type": "message", "id": "msg_s", "role": "assistant", "status": "completed",
                                "content": [{"type": "output_text", "text": format!("{first}{second}")}]}],
                            "usage": usage_with_custom
                        }
                    }),
                ),
            ]
        }
        GEMINI => vec![
            sse_chunk(
                &json!({
                    "responseId": "gem-s",
                    "modelVersion": model,
                    "candidates": [{"content": {"role": "model", "parts": [{"text": first}]}}]
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({
                    "candidates": [{
                        "content": {"role": "model", "parts": [{"text": second}]},
                        "finishReason": "STOP"
                    }]
                })
                .to_string(),
            ),
            sse_chunk(
                &json!({"usageMetadata": gemini_usage(true)}).to_string(),
            ),
        ],
        _ => {
            let mut start_usage = anthropic_usage(true);
            start_usage["output_tokens"] = json!(1);
            vec![
                sse_event(
                    "message_start",
                    &json!({
                        "type": "message_start",
                        "message": {
                            "id": "msg-s", "type": "message", "role": "assistant", "model": model,
                            "content": [], "usage": start_usage
                        }
                    }),
                ),
                sse_event(
                    "content_block_start",
                    &json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
                ),
                sse_event(
                    "content_block_delta",
                    &json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": first}}),
                ),
                sse_event(
                    "content_block_delta",
                    &json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": second}}),
                ),
                sse_event(
                    "content_block_stop",
                    &json!({"type": "content_block_stop", "index": 0}),
                ),
                sse_event(
                    "message_delta",
                    &json!({
                        "type": "message_delta",
                        "delta": {"stop_reason": "end_turn"},
                        "usage": {"output_tokens": 150}
                    }),
                ),
                sse_event("message_stop", &json!({"type": "message_stop"})),
            ]
        }
    }
}

async fn mock_handler(
    shared: Arc<MockShared>,
    channel: String,
    protocol: &'static str,
    headers: HeaderMap,
    body: Value,
) -> Response {
    mock_handler_with(shared, channel, protocol, headers, body, None).await
}

async fn mock_handler_with(
    shared: Arc<MockShared>,
    channel: String,
    protocol: &'static str,
    headers: HeaderMap,
    body: Value,
    route: Option<(String, bool)>,
) -> Response {
    {
        let mut calls = shared.calls.lock().unwrap();
        *calls.entry(channel.clone()).or_insert(0) += 1;
    }
    {
        let mut protocols = shared.protocols.lock().unwrap();
        protocols
            .entry(channel.clone())
            .or_default()
            .push(protocol.to_owned());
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
    let behavior = shared
        .behaviors
        .lock()
        .unwrap()
        .get(&channel)
        .cloned()
        .unwrap_or(Behavior::Ok);
    let upstream_model = route
        .as_ref()
        .map(|(model, _)| model.clone())
        .or_else(|| body.get("model").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned());
    let stream = route
        .as_ref()
        .map(|(_, stream)| *stream)
        .unwrap_or_else(|| body.get("stream").and_then(Value::as_bool) == Some(true));

    match behavior {
        Behavior::Status(status, body_text) => Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-request-id", format!("up-req-{channel}-{status}"))
            .body(Body::from(body_text))
            .unwrap(),
        Behavior::Ok if stream => sse_response(stream_chunks(protocol, &upstream_model), &channel),
        Behavior::StreamCompletedHold if stream => {
            sse_response_hold(stream_chunks(protocol, &upstream_model), &channel)
        }
        Behavior::StreamHeadersHang => sse_response_hang(&channel),
        Behavior::StreamMidBroken => {
            let chunks = stream_chunks(protocol, &upstream_model);
            sse_response_broken(chunks.into_iter().next(), &channel)
        }
        Behavior::StreamErrorThenHold => {
            sse_response_hold(stream_error_chunks(protocol, false), &channel)
        }
        Behavior::StreamCompletedHold => {
            let payload = non_stream_payload(protocol, &upstream_model);
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-request-id", format!("up-req-{channel}"))
                .body(Body::from(payload.to_string()))
                .unwrap()
        }
        Behavior::StreamRequireIncludeUsage => {
            let include_usage = body
                .get("stream_options")
                .and_then(|options| options.get("include_usage"))
                .and_then(Value::as_bool)
                == Some(true);
            let chunks = if include_usage {
                stream_chunks(protocol, &upstream_model)
            } else {
                stream_chunks_without_usage(protocol, &upstream_model)
            };
            sse_response(chunks, &channel)
        }
        Behavior::StreamErrorEvent => sse_response(stream_error_chunks(protocol, false), &channel),
        Behavior::StreamPartialThenError => {
            sse_response(stream_error_chunks(protocol, true), &channel)
        }
        Behavior::CacheUsage if stream => {
            sse_response(stream_chunks_cache(protocol, &upstream_model), &channel)
        }
        Behavior::CacheUsage => {
            let payload = non_stream_cache_payload(protocol, &upstream_model);
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-request-id", format!("up-req-{channel}-cache"))
                .body(Body::from(payload.to_string()))
                .unwrap()
        }
        Behavior::Ok => {
            let payload = non_stream_payload(protocol, &upstream_model);
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-request-id", format!("up-req-{channel}"))
                .body(Body::from(payload.to_string()))
                .unwrap()
        }
    }
}

// ---------- 快照与 TestEnv ----------

#[derive(Clone)]
struct TestOptions {
    routes: Vec<(usize, &'static str, i32, i32, Vec<&'static str>)>,
    entry_protocols: Vec<&'static str>,
    price_input: i64,
    price_output: i64,
    extra_models: Vec<&'static str>,
    stream_idle_timeout_secs: Option<u64>,
    stream_max_duration_secs: Option<u64>,
}

impl Default for TestOptions {
    fn default() -> Self {
        Self {
            routes: vec![(0, "up-chat", 10, 1, vec![OPENAI_CHAT])],
            entry_protocols: vec![OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES],
            price_input: 1_000_000,
            price_output: 2_000_000,
            extra_models: Vec::new(),
            stream_idle_timeout_secs: None,
            stream_max_duration_secs: None,
        }
    }
}

const CHANNEL_DEFS: [(&str, &str, &str); 3] = [
    ("ch-chat", "chat", "sk-up-chat-1234"),
    ("ch-resp", "resp", "sk-up-resp-1234"),
    ("ch-anth", "anth", "sk-up-anth-1234"),
];

fn build_snapshot(
    opts: &TestOptions,
    mock_base: &str,
    tenant_id: &str,
    user_id: &str,
    key_id: &str,
    key_token: &str,
) -> Value {
    let channels: Vec<Value> = CHANNEL_DEFS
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
    let channel_keys: Vec<Value> = CHANNEL_DEFS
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
                let channel_id = CHANNEL_DEFS[*channel_index].0;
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
        "openai_chat": {
            "text_input": {"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]},
            "text_output": {"sources": [{"paths": ["usage.completion_tokens"], "sign": 1}]}
        },
        "openai_responses": {
            "text_input": {"sources": [{"paths": ["usage.input_tokens"], "sign": 1}]},
            "text_output": {
                "sources": [
                    {"paths": ["usage.output_tokens"], "sign": 1},
                    {"paths": ["usage.output_tokens_details.reasoning_tokens"], "sign": -1, "optional": true}
                ]
            }
        },
        "anthropic_messages": {
            "text_input": {"sources": [{"paths": ["usage.input_tokens"], "sign": 1}]},
            "text_output": {"sources": [{"paths": ["usage.output_tokens"], "sign": 1}]}
        },
        "gemini_generate_content": {
            "text_input": {"sources": [{"paths": ["usage.promptTokenCount"], "sign": 1}]},
            "text_output": {"sources": [{"paths": ["usage.candidatesTokenCount"], "sign": 1}]}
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
            "entry_protocols": opts.entry_protocols.clone(),
            "input_modalities": ["text", "image"],
            "output_modalities": ["text"],
            "max_context_tokens": 128000,
            "max_output_tokens": 8192,
            "currency": "USD",
            "tier_scheme": {"levels": []},
            "schedule": {},
            "items": items.clone(),
            "routes": routes.clone(),
            "mappings_by_protocol": mappings.clone(),
            "created_at": "2026-01-01T00:00:00Z"
        })
    };
    let mut aliases = vec![alias_entry("test-model", "alias-test-model")];
    for extra in &opts.extra_models {
        aliases.push(alias_entry(extra, &format!("alias-{extra}")));
    }
    let effective_fx =
        mf_billing::FxRate::new(mf_billing::Rate::parse_decimal("7.0").unwrap(), 200)
            .unwrap()
            .effective_rate
            .format_decimal();
    let mut allowed_models = vec!["test-model".to_owned()];
    for extra in &opts.extra_models {
        allowed_models.push((*extra).to_owned());
    }
    json!({
        "schema_version": 1,
        "config_revision": 1,
        "fx_revision": 3,
        "snapshot_hash": "hash-req041",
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
            "status": "active",
            "approval_status": "approved",
            "allowed_models": allowed_models,
            "rpm_limit": null,
            "tpm_limit": null,
            "expires_at": null
        }],
        "tenants": [{"id": tenant_id, "status": "active", "group_id": null}],
        "users": [{"id": user_id, "tenant_id": tenant_id, "status": "active"}],
        "groups": {},
        "fx": {
            "USD": {
                "base_currency": "USD",
                "quote_currency": "CNY",
                "market_rate": "7.0",
                "markup_bp": 200,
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

struct TestEnv {
    state: Arc<AppState>,
    gateway_url: String,
    client: reqwest::Client,
    redis: RedisHandle,
    db: IsolatedDb,
    mock: MockUpstream,
    snapshot_value: Value,
    tenant_id: String,
    key_id: String,
    key_token: String,
    balance: i64,
}

impl TestEnv {
    async fn start(opts: TestOptions) -> Option<Self> {
        let admin_db_url = std::env::var("MF_TEST_DATABASE_URL")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())?;
        let redis_url = test_redis_url();
        if !redis_reachable(&redis_url).await {
            eprintln!("skip integration test: Redis unreachable at {redis_url}");
            return None;
        }
        let db = IsolatedDb::create(&admin_db_url).await;
        let tenant_id = Uuid::new_v4().to_string();
        let user_id = Uuid::new_v4().to_string();
        let key_id = format!("key-{}", Uuid::new_v4().simple());
        let key_token = format!("sk-mf-req041{}", Uuid::new_v4().simple());
        let balance = 100_000_000i64;
        let tenant_uuid = Uuid::parse_str(&tenant_id).unwrap();
        let user_uuid = Uuid::parse_str(&user_id).unwrap();
        sqlx::query("INSERT INTO tenants (id, name, slug, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant_uuid)
            .bind("REQ-041 Tenant")
            .bind(format!("req041-{}", tenant_uuid.simple()))
            .execute(&db.pool)
            .await
            .expect("insert tenant");
        sqlx::query(
            "INSERT INTO users (id, tenant_id, email, display_name, status) VALUES ($1, $2, $3, 'REQ041 User', 'active')",
        )
        .bind(user_uuid)
        .bind(tenant_uuid)
        .bind(format!("{}@example.test", user_uuid.simple()))
        .execute(&db.pool)
        .await
        .expect("insert user");
        sqlx::query(
            "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit) VALUES ($1, $2, 0, 0)",
        )
        .bind(tenant_uuid)
        .bind(balance)
        .execute(&db.pool)
        .await
        .expect("insert wallet");

        let mock = MockUpstream::start().await;
        let snapshot_value = build_snapshot(
            &opts,
            &mock.base_url,
            &tenant_id,
            &user_id,
            &key_id,
            &key_token,
        );
        let spool_dir =
            std::env::temp_dir().join(format!("mf-req041-spool-{}", Uuid::new_v4().simple()));
        let mut config = GatewayConfig::for_tests(redis_url.clone(), TEST_KEY);
        config.database_url = Some(db.db_url.clone());
        config.node_id = "test-node".to_owned();
        config.spool_dir = spool_dir;
        if let Some(secs) = opts.stream_idle_timeout_secs {
            config.stream_idle_timeout = Duration::from_secs(secs);
        }
        if let Some(secs) = opts.stream_max_duration_secs {
            config.stream_max_duration = Duration::from_secs(secs);
        }
        let state = AppState::new(config).await.expect("gateway state");
        let payload: SnapshotPayload =
            serde_json::from_value(snapshot_value.clone()).expect("snapshot payload");
        state.apply_payload(&payload).expect("apply snapshot");
        let gateway_url = spawn_router(build_app(Arc::clone(&state))).await;
        let redis = RedisHandle::new(&redis_url).expect("redis handle");
        Some(Self {
            state,
            gateway_url,
            client: test_client(),
            redis,
            db,
            mock,
            snapshot_value,
            tenant_id,
            key_id,
            key_token,
            balance,
        })
    }

    fn apply_snapshot(&self, snapshot: Value) {
        let payload: SnapshotPayload = serde_json::from_value(snapshot).expect("snapshot payload");
        self.state.apply_payload(&payload).expect("apply snapshot");
    }

    fn with_routes(&self, routes: Value) -> Value {
        let mut snapshot = self.snapshot_value.clone();
        snapshot["aliases"][0]["routes"] = routes;
        snapshot
    }

    async fn post_chat(&self, body: Value, trace: &str) -> reqwest::Response {
        self.client
            .post(format!("{}/v1/chat/completions", self.gateway_url))
            .bearer_auth(&self.key_token)
            .header("X-Trace-Id", trace)
            .json(&body)
            .send()
            .await
            .expect("send chat")
    }

    async fn post_responses(&self, body: Value, trace: &str) -> reqwest::Response {
        self.client
            .post(format!("{}/v1/responses", self.gateway_url))
            .bearer_auth(&self.key_token)
            .header("X-Trace-Id", trace)
            .json(&body)
            .send()
            .await
            .expect("send responses")
    }

    async fn post_messages(&self, body: Value, trace: &str) -> reqwest::Response {
        self.client
            .post(format!("{}/v1/messages", self.gateway_url))
            .header("x-api-key", &self.key_token)
            .header("anthropic-version", "2023-06-01")
            .header("X-Trace-Id", trace)
            .json(&body)
            .send()
            .await
            .expect("send messages")
    }

    async fn post_entry(
        &self,
        entry_protocol: &str,
        body: Value,
        trace: &str,
    ) -> reqwest::Response {
        match entry_protocol {
            OPENAI_CHAT => self.post_chat(body, trace).await,
            OPENAI_RESPONSES => self.post_responses(body, trace).await,
            GEMINI => self.post_gemini(false, body, trace).await,
            _ => self.post_messages(body, trace).await,
        }
    }

    async fn post_gemini(&self, stream: bool, body: Value, trace: &str) -> reqwest::Response {
        let action = if stream {
            "streamGenerateContent"
        } else {
            "generateContent"
        };
        let url = if stream {
            format!(
                "{}/v1beta/models/test-model:{action}?alt=sse",
                self.gateway_url
            )
        } else {
            format!("{}/v1beta/models/test-model:{action}", self.gateway_url)
        };
        self.client
            .post(url)
            .header("x-goog-api-key", &self.key_token)
            .header("X-Trace-Id", trace)
            .json(&body)
            .send()
            .await
            .expect("send gemini")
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
        self.db.drop_database().await;
    }
}

fn entry_body(entry_protocol: &str, stream: bool, extra: Value) -> Value {
    let mut body = match entry_protocol {
        OPENAI_CHAT => json!({
            "model": "test-model",
            "messages": [{"role": "user", "content": "hello"}],
            "max_tokens": 64,
            "stream": stream
        }),
        OPENAI_RESPONSES => json!({
            "model": "test-model",
            "input": "hello",
            "max_output_tokens": 64,
            "stream": stream
        }),
        GEMINI => json!({
            "contents": [{"role": "user", "parts": [{"text": "hello"}]}],
            "generationConfig": {"maxOutputTokens": 64}
        }),
        _ => json!({
            "model": "test-model",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hello"}],
            "stream": stream
        }),
    };
    if let (Some(target), Some(extra_obj)) = (body.as_object_mut(), extra.as_object()) {
        for (key, value) in extra_obj {
            target.insert(key.clone(), value.clone());
        }
    }
    body
}

fn expected_charge(protocol: &str) -> i64 {
    match protocol {
        OPENAI_CHAT | GEMINI => 1428,
        OPENAI_RESPONSES => 2856,
        ANTHROPIC_MESSAGES => 4284,
        other => panic!("unexpected protocol {other}"),
    }
}

fn expected_usage(protocol: &str, stream: bool) -> Value {
    match protocol {
        OPENAI_CHAT => chat_usage(stream),
        OPENAI_RESPONSES => responses_usage(stream),
        GEMINI => gemini_usage(stream),
        _ => anthropic_usage(stream),
    }
}

async fn read_stream_text(response: reqwest::Response) -> String {
    assert_eq!(response.status(), 200);
    let mut body = String::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.push_str(&String::from_utf8_lossy(&chunk.unwrap()));
    }
    body
}

fn parse_frames(rendered: &str) -> Vec<(Option<String>, Value)> {
    let mut frames = Vec::new();
    let mut event_name: Option<String> = None;
    for line in rendered.lines() {
        if let Some(rest) = line.strip_prefix("event:") {
            event_name = Some(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix("data:") {
            let data = rest.trim();
            if data == "[DONE]" {
                frames.push((None, json!("[DONE]")));
            } else if let Ok(value) = serde_json::from_str::<Value>(data) {
                frames.push((event_name.clone(), value));
            }
            event_name = None;
        }
    }
    frames
}

fn assert_entry_response_text(entry_protocol: &str, body: &Value, expected_text: &str) {
    match entry_protocol {
        OPENAI_CHAT => {
            assert_eq!(body["object"], "chat.completion");
            assert_eq!(body["choices"][0]["message"]["content"], expected_text);
            assert_eq!(body["choices"][0]["finish_reason"], "stop");
        }
        OPENAI_RESPONSES => {
            assert_eq!(body["object"], "response");
            assert_eq!(body["status"], "completed");
            assert_eq!(body["output_text"], expected_text);
            assert!(body["output"]
                .as_array()
                .unwrap()
                .iter()
                .any(
                    |item| item["type"] == "message" && item["content"][0]["text"] == expected_text
                ));
        }
        GEMINI => {
            assert_eq!(body["candidates"][0]["finishReason"], "STOP");
            assert_eq!(
                body["candidates"][0]["content"]["parts"][0]["text"],
                expected_text
            );
        }
        _ => {
            assert_eq!(body["type"], "message");
            assert_eq!(body["role"], "assistant");
            assert!(body["content"]
                .as_array()
                .unwrap()
                .iter()
                .any(|block| block["type"] == "text" && block["text"] == expected_text));
            assert_eq!(body["stop_reason"], "end_turn");
        }
    }
}

fn assert_stream_text(
    entry_protocol: &str,
    body: &str,
    expected_text: &str,
    expected_prompt: i64,
    expected_completion: i64,
) {
    let frames = parse_frames(body);
    assert!(!frames.is_empty(), "no SSE frames: {body}");
    match entry_protocol {
        OPENAI_CHAT => {
            assert!(
                frames.iter().any(|(_, data)| data == "[DONE]"),
                "missing [DONE]: {body}"
            );
            let mut text = String::new();
            let mut finish = Value::Null;
            let mut usage = Value::Null;
            for (_, data) in &frames {
                if data == "[DONE]" {
                    continue;
                }
                if let Some(choices) = data.get("choices").and_then(Value::as_array) {
                    for choice in choices {
                        if let Some(content) = choice
                            .get("delta")
                            .and_then(|delta| delta.get("content"))
                            .and_then(Value::as_str)
                        {
                            text.push_str(content);
                        }
                        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                            finish = json!(reason);
                        }
                    }
                }
                if let Some(value) = data.get("usage") {
                    usage = value.clone();
                }
            }
            assert_eq!(text, expected_text);
            assert_eq!(finish, "stop");
            assert_eq!(usage["prompt_tokens"], expected_prompt);
            assert_eq!(usage["completion_tokens"], expected_completion);
        }
        OPENAI_RESPONSES => {
            let mut text = String::new();
            let mut completed = Value::Null;
            for (event, data) in &frames {
                match event.as_deref().unwrap_or("") {
                    "response.output_text.delta" => {
                        text.push_str(data["delta"].as_str().unwrap_or(""));
                    }
                    "response.completed" => completed = data["response"].clone(),
                    _ => {}
                }
            }
            assert_eq!(text, expected_text);
            assert_eq!(completed["status"], "completed");
            assert_eq!(completed["usage"]["input_tokens"], expected_prompt);
            assert_eq!(completed["usage"]["output_tokens"], expected_completion);
        }
        ANTHROPIC_MESSAGES => {
            let mut text = String::new();
            let mut start_usage = Value::Null;
            let mut delta_usage = Value::Null;
            let mut has_start = false;
            let mut has_stop = false;
            for (event, data) in &frames {
                match event.as_deref().unwrap_or("") {
                    "message_start" => {
                        has_start = true;
                        start_usage = data["message"]["usage"].clone();
                    }
                    "content_block_delta" => {
                        if data["delta"]["type"] == "text_delta" {
                            text.push_str(data["delta"]["text"].as_str().unwrap_or(""));
                        }
                    }
                    "message_delta" => delta_usage = data["usage"].clone(),
                    "message_stop" => has_stop = true,
                    _ => {}
                }
            }
            assert!(
                has_start && has_stop,
                "missing anthropic start/stop: {body}"
            );
            assert_eq!(text, expected_text);
            let input_tokens = delta_usage["input_tokens"]
                .as_i64()
                .or_else(|| start_usage["input_tokens"].as_i64());
            let output_tokens = delta_usage["output_tokens"]
                .as_i64()
                .or_else(|| start_usage["output_tokens"].as_i64());
            assert_eq!(
                input_tokens,
                Some(expected_prompt),
                "anthropic stream input usage: {body}"
            );
            assert_eq!(
                output_tokens,
                Some(expected_completion),
                "anthropic stream output usage: {body}"
            );
        }
        GEMINI => {
            let mut text = String::new();
            let mut finish = Value::Null;
            let mut usage = Value::Null;
            for (_, data) in &frames {
                if let Some(parts) = data
                    .pointer("/candidates/0/content/parts")
                    .and_then(Value::as_array)
                {
                    for part in parts {
                        if let Some(chunk) = part.get("text").and_then(Value::as_str) {
                            text.push_str(chunk);
                        }
                    }
                }
                if let Some(reason) = data.pointer("/candidates/0/finishReason") {
                    finish = reason.clone();
                }
                if let Some(value) = data.get("usageMetadata") {
                    usage = value.clone();
                }
            }
            assert_eq!(text, expected_text);
            assert_eq!(finish, "STOP");
            assert_eq!(usage["promptTokenCount"], expected_prompt);
            assert_eq!(usage["candidatesTokenCount"], expected_completion);
        }
        _ => {}
    }
}

// ---------- 测试 ----------

#[tokio::test]
async fn passthrough_three_protocols_billing_events_and_models() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let mut total_charge = 0i64;
    let channels = [("chat", 0usize), ("resp", 1usize), ("anth", 2usize)];
    for (entry_protocol, channel_index) in [
        (OPENAI_CHAT, 0usize),
        (OPENAI_RESPONSES, 1usize),
        (ANTHROPIC_MESSAGES, 2usize),
    ] {
        let (channel_id, _, channel_secret) = CHANNEL_DEFS[channel_index];
        let upstream_model = match entry_protocol {
            OPENAI_CHAT => "up-chat",
            OPENAI_RESPONSES => "up-resp",
            _ => "up-anth",
        };
        let snapshot = ctx.with_routes(json!([{
            "route_target_id": "rt-0",
            "version_id": "ver-1",
            "channel_id": channel_id,
            "upstream_model": upstream_model,
            "protocols": [entry_protocol],
            "priority": 10,
            "weight": 1
        }]));
        ctx.apply_snapshot(snapshot);
        let channel = channels[channel_index].0;
        let extra = json!({"unknown_field": {"keep": true}});
        for stream in [false, true] {
            let trace = format!(
                "trace-pass-{entry_protocol}-{stream}-{}",
                Uuid::new_v4().simple()
            );
            let response = ctx
                .post_entry(
                    entry_protocol,
                    entry_body(entry_protocol, stream, extra.clone()),
                    &trace,
                )
                .await;
            assert_eq!(response.status(), 200, "{entry_protocol} stream={stream}");
            let expected_text = format!("hello from {}", short_name(entry_protocol));
            if stream {
                let body = read_stream_text(response).await;
                assert!(body.contains("hello ") && body.contains(short_name(entry_protocol)));
                if entry_protocol == OPENAI_CHAT {
                    assert!(body.contains("[DONE]"));
                } else if entry_protocol == OPENAI_RESPONSES {
                    assert!(body.contains("response.completed"));
                } else {
                    assert!(body.contains("message_stop"));
                }
            } else {
                let body: Value = response.json().await.unwrap();
                assert_entry_response_text(entry_protocol, &body, &expected_text);
            }
            // 透传：请求仅重写 model，未知字段保留。
            let upstream_requests = ctx.mock.requests(channel);
            let last_request = upstream_requests.last().expect("upstream request");
            assert_eq!(last_request["model"], upstream_model);
            assert_eq!(last_request["unknown_field"]["keep"], true);
            assert_eq!(last_request["stream"], stream);
            assert_eq!(
                ctx.mock.auth_headers(channel).last().unwrap(),
                &format!("Bearer {channel_secret}"),
                "upstream auth_config must be used"
            );
            // 事件：entry_protocol / protocol / 原始 usage / 按上游协议模板计费。
            let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
            assert_eq!(event["outcome"], "success", "{entry_protocol}");
            assert_eq!(event["entry_protocol"], entry_protocol);
            assert_eq!(event["protocol"], entry_protocol);
            assert_eq!(event["stream"], stream);
            assert_eq!(event["raw_usage"], expected_usage(entry_protocol, stream));
            assert_eq!(event["raw_usage"]["custom"]["stream"], stream);
            let charge = expected_charge(entry_protocol);
            assert_eq!(
                event["charge"]["charge_cny_micro"], charge,
                "{entry_protocol} stream={stream}"
            );
            assert_eq!(event["reserve_amount_micro"], RESERVE_EXPECTED);
            assert_eq!(event["attempt_count"], 1);
            total_charge += charge;
        }
    }
    assert_eq!(ctx.bal().await, Some(ctx.balance - total_charge));

    // /v1/models 返回 supported_entry_protocols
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
    assert_eq!(
        models["data"][0]["supported_entry_protocols"],
        json!([OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES])
    );
    assert_eq!(models["object"], "list");
    assert_eq!(models["data"][0]["object"], "model");
    assert_eq!(
        models["data"][0]["limit"],
        json!({"context": 128000, "output": 8192})
    );
    assert!(models["data"][0]["limit"].get("input").is_none());
    assert_eq!(
        models["data"][0]["modalities"],
        json!({"input": ["text", "image"], "output": ["text"]})
    );

    // protocol_base_urls 按上游协议覆盖 base_url（不自动补 /v1）。
    let mut snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-multi",
        "protocols": [OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES],
        "priority": 10,
        "weight": 1
    }]));
    snapshot["channels"][0]["protocol_base_urls"] = json!({
        "openai_responses": format!("{}/mock/resp", ctx.mock.base_url),
        "anthropic_messages": format!("{}/mock/anth", ctx.mock.base_url)
    });
    ctx.apply_snapshot(snapshot);
    for (entry_protocol, expected_channel) in [
        (OPENAI_CHAT, "chat"),
        (OPENAI_RESPONSES, "resp"),
        (ANTHROPIC_MESSAGES, "anth"),
    ] {
        let before = ctx.mock.protocols(expected_channel).len();
        let trace = format!("trace-base-{entry_protocol}-{}", Uuid::new_v4().simple());
        let response = ctx
            .post_entry(
                entry_protocol,
                entry_body(entry_protocol, false, json!({})),
                &trace,
            )
            .await;
        assert_eq!(response.status(), 200, "{entry_protocol} base override");
        let protocols = ctx.mock.protocols(expected_channel);
        assert_eq!(protocols.len(), before + 1, "{entry_protocol}");
        assert_eq!(protocols.last().unwrap(), entry_protocol);
    }
    ctx.finish().await;
}

#[tokio::test]
async fn canonical_translation_three_by_three_non_stream_and_stream() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let mut expected_balance = ctx.balance;
    let combos = [
        (OPENAI_CHAT, 0usize, "up-chat", OPENAI_CHAT),
        (OPENAI_RESPONSES, 0usize, "up-chat", OPENAI_CHAT),
        (ANTHROPIC_MESSAGES, 0usize, "up-chat", OPENAI_CHAT),
        (OPENAI_CHAT, 1usize, "up-resp", OPENAI_RESPONSES),
        (OPENAI_RESPONSES, 1usize, "up-resp", OPENAI_RESPONSES),
        (ANTHROPIC_MESSAGES, 1usize, "up-resp", OPENAI_RESPONSES),
        (OPENAI_CHAT, 2usize, "up-anth", ANTHROPIC_MESSAGES),
        (OPENAI_RESPONSES, 2usize, "up-anth", ANTHROPIC_MESSAGES),
        (ANTHROPIC_MESSAGES, 2usize, "up-anth", ANTHROPIC_MESSAGES),
    ];
    for (entry_protocol, channel_index, upstream_model, upstream_protocol) in combos {
        let same_protocol = entry_protocol == upstream_protocol;
        let (channel_id, channel_segment, _) = CHANNEL_DEFS[channel_index];
        // 同协议组合走透传；跨协议组合走 canonical 翻译。
        let snapshot = ctx.with_routes(json!([{
            "route_target_id": "rt-0",
            "version_id": "ver-1",
            "channel_id": channel_id,
            "upstream_model": upstream_model,
            "protocols": [upstream_protocol],
            "priority": 10,
            "weight": 1
        }]));
        ctx.apply_snapshot(snapshot);
        let expected_text = format!("hello from {}", short_name(upstream_protocol));
        for stream in [false, true] {
            let label = format!("{entry_protocol}<-{upstream_protocol} stream={stream}");
            let before_protocols = ctx.mock.protocols(channel_segment).len();
            let trace = format!(
                "trace-matrix-{entry_protocol}-{upstream_protocol}-{stream}-{}",
                Uuid::new_v4().simple()
            );
            let response = ctx
                .post_entry(
                    entry_protocol,
                    entry_body(entry_protocol, stream, json!({})),
                    &trace,
                )
                .await;
            assert_eq!(response.status(), 200, "{label}: same={same_protocol}");
            if stream {
                let body = read_stream_text(response).await;
                let (prompt, completion, cache_read) = match upstream_protocol {
                    OPENAI_CHAT => (100i64, 50i64, 0i64),
                    OPENAI_RESPONSES => (200, 150, 0),
                    _ => (300, 150, 5),
                };
                let expected_prompt = if entry_protocol == ANTHROPIC_MESSAGES {
                    prompt
                } else {
                    prompt + cache_read
                };
                assert_stream_text(
                    entry_protocol,
                    &body,
                    &expected_text,
                    expected_prompt,
                    completion,
                );
            } else {
                let body: Value = response.json().await.unwrap();
                assert_entry_response_text(entry_protocol, &body, &expected_text);
            }
            let protocols = ctx.mock.protocols(channel_segment);
            assert_eq!(protocols.len(), before_protocols + 1, "{label}");
            assert_eq!(protocols.last().unwrap(), upstream_protocol, "{label}");
            let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
            assert_eq!(event["outcome"], "success", "{label}");
            assert_eq!(event["entry_protocol"], entry_protocol, "{label}");
            assert_eq!(event["protocol"], upstream_protocol, "{label}");
            assert_eq!(event["stream"], stream, "{label}");
            assert_eq!(
                event["raw_usage"],
                expected_usage(upstream_protocol, stream),
                "{label}"
            );
            let charge = expected_charge(upstream_protocol);
            assert_eq!(event["charge"]["charge_cny_micro"], charge, "{label}");
            assert_eq!(event["reserve_amount_micro"], RESERVE_EXPECTED, "{label}");
            expected_balance -= charge;
        }
    }
    assert_eq!(ctx.bal().await, Some(expected_balance));
    ctx.finish().await;
}

#[tokio::test]
async fn fallback_across_upstream_protocols_and_protocol_selection() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    // route0：responses 上游（500 失败）→ route1：messages 上游（成功）
    let snapshot = ctx.with_routes(json!([
        {
            "route_target_id": "rt-0",
            "version_id": "ver-1",
            "channel_id": "ch-resp",
            "upstream_model": "up-resp",
            "protocols": [OPENAI_RESPONSES],
            "priority": 10,
            "weight": 1
        },
        {
            "route_target_id": "rt-1",
            "version_id": "ver-1",
            "channel_id": "ch-anth",
            "upstream_model": "up-anth",
            "protocols": [ANTHROPIC_MESSAGES],
            "priority": 20,
            "weight": 1
        }
    ]));
    ctx.apply_snapshot(snapshot);
    ctx.mock.set_behavior(
        "resp",
        Behavior::Status(
            500,
            r#"{"error":{"code":"server_error","type":"server_error","message":"boom"}}"#
                .to_owned(),
        ),
    );
    let trace = format!("trace-fallback-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(entry_body(OPENAI_CHAT, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from anthropic");
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["entry_protocol"], OPENAI_CHAT);
    assert_eq!(event["protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["channel_id"], "ch-anth");
    assert_eq!(event["attempt_count"], 2);
    assert_eq!(event["perf"]["attempts"].as_array().unwrap().len(), 2);
    assert_eq!(event["perf"]["attempts"][0]["status"], "error");
    assert_eq!(event["perf"]["attempts"][1]["status"], "success");
    assert_eq!(
        event["charge"]["charge_cny_micro"],
        expected_charge(ANTHROPIC_MESSAGES)
    );
    assert_eq!(
        event["raw_usage"],
        expected_usage(ANTHROPIC_MESSAGES, false)
    );
    ctx.finish().await;
}

#[tokio::test]
async fn entry_protocol_disabled_and_no_route_and_capability_skip() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    // entry_protocols 仅 openai_chat → responses/messages 403 protocol_not_enabled（按入口协议格式）
    let mut snapshot = ctx.snapshot_value.clone();
    snapshot["aliases"][0]["entry_protocols"] = json!([OPENAI_CHAT]);
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-disabled-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(entry_body(OPENAI_CHAT, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let trace = format!("trace-disabled-resp-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 403);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "protocol_not_enabled");
    assert_eq!(
        ctx.mock.calls("chat"),
        1,
        "disabled entry must not call upstream"
    );
    let trace = format!("trace-disabled-msg-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(entry_body(ANTHROPIC_MESSAGES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 403);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["type"], "error");
    assert_eq!(body["error"]["type"], "permission_error");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("entry protocol"));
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
    assert_eq!(
        models["data"][0]["supported_entry_protocols"],
        json!([OPENAI_CHAT])
    );

    // 无可用路由 → 501 protocol_not_supported（按入口协议格式）
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": ["gemini_generate_content"],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-noroute-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(entry_body(OPENAI_CHAT, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 501);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "protocol_not_supported");
    let trace = format!("trace-noroute-msg-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(entry_body(ANTHROPIC_MESSAGES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 501);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["type"], "error");
    assert_eq!(body["error"]["type"], "api_error");
    assert!(!body["error"]["message"].as_str().unwrap().is_empty());

    // responses 路由不支持 stop：canonical 转换丢弃 stop 并记录 dropped_fields，
    // 仍使用高优先级 responses 路由（不再因能力校验跳过整条路由）。
    let mut snapshot = ctx.with_routes(json!([
        {
            "route_target_id": "rt-0",
            "version_id": "ver-1",
            "channel_id": "ch-resp",
            "upstream_model": "up-resp",
            "protocols": [OPENAI_RESPONSES],
            "priority": 10,
            "weight": 1
        },
        {
            "route_target_id": "rt-1",
            "version_id": "ver-1",
            "channel_id": "ch-anth",
            "upstream_model": "up-anth",
            "protocols": [ANTHROPIC_MESSAGES],
            "priority": 20,
            "weight": 1
        }
    ]));
    snapshot["aliases"][0]["entry_protocols"] =
        json!([OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES]);
    snapshot["channels"][0]["status"] = json!("active");
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-skip-cap-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(OPENAI_CHAT, false, json!({"stop": ["END"]})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from responses");
    assert_eq!(ctx.mock.calls("resp"), 1);
    assert_eq!(ctx.mock.calls("anth"), 0);
    let upstream = ctx.mock.requests("resp").last().unwrap().clone();
    assert!(upstream.get("stop").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], OPENAI_RESPONSES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["stop"]));
    assert_eq!(
        event["charge"]["charge_cny_micro"],
        expected_charge(OPENAI_RESPONSES)
    );

    // 仅剩 responses 路由：canonical 转换丢弃不支持的 stop 并记录 dropped_fields，不阻断请求。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-resp",
        "upstream_model": "up-resp",
        "protocols": [OPENAI_RESPONSES],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let before = ctx.mock.calls("resp");
    let trace = format!("trace-cap-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(OPENAI_CHAT, false, json!({"stop": ["END"]})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from responses");
    let upstream = ctx.mock.requests("resp").last().unwrap().clone();
    assert!(upstream.get("stop").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], OPENAI_RESPONSES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["stop"]));
    assert_eq!(ctx.mock.calls("resp"), before + 1);

    let trace = format!("trace-cap-msg-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"stop_sequences": ["END"]}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from responses");
    let upstream = ctx.mock.requests("resp").last().unwrap().clone();
    assert!(upstream.get("stop").is_none());
    assert!(upstream.get("stop_sequences").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], OPENAI_RESPONSES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["stop"]));
    assert_eq!(ctx.mock.calls("resp"), before + 2);
    ctx.finish().await;
}

#[tokio::test]
async fn auth_x_api_key_and_entry_protocol_error_formats() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    // 默认路由 ch-chat/openai_chat：responses/messages 入口为 canonical 翻译。
    // x-api-key 认证成功（Anthropic 入口）
    let trace = format!("trace-auth-ok-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(entry_body(ANTHROPIC_MESSAGES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from chat");
    // Bearer 兼容 /v1/messages
    let trace = format!("trace-auth-bearer-{}", Uuid::new_v4().simple());
    let response = ctx
        .client
        .post(format!("{}/v1/messages", ctx.gateway_url))
        .bearer_auth(&ctx.key_token)
        .header("X-Trace-Id", &trace)
        .json(&entry_body(ANTHROPIC_MESSAGES, false, json!({})))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    // 无效 x-api-key → 401 Anthropic 错误体
    let response = ctx
        .client
        .post(format!("{}/v1/messages", ctx.gateway_url))
        .header("x-api-key", "sk-mf-invalid-key")
        .json(&entry_body(ANTHROPIC_MESSAGES, false, json!({})))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["type"], "error");
    assert_eq!(body["error"]["type"], "authentication_error");
    assert!(!body["error"]["message"].as_str().unwrap().is_empty());

    // OpenAI 入口鉴权失败 → OpenAI 错误体
    for (path, payload) in [
        (
            "/v1/chat/completions",
            entry_body(OPENAI_CHAT, false, json!({})),
        ),
        (
            "/v1/responses",
            entry_body(OPENAI_RESPONSES, false, json!({})),
        ),
    ] {
        let response = ctx
            .client
            .post(format!("{}{path}", ctx.gateway_url))
            .json(&payload)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "{path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "invalid_api_key", "{path}");
    }

    // 上游 400 错误体按入口协议格式输出（翻译路径不原样透传上游错误体）
    ctx.mock.set_behavior(
        "chat",
        Behavior::Status(
            400,
            r#"{"error":{"code":"upstream_bad","type":"invalid_request_error","message":"bad param sk-secret123456"}}"#
                .to_owned(),
        ),
    );
    let trace = format!("trace-err-msg-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(entry_body(ANTHROPIC_MESSAGES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["type"], "error");
    assert_eq!(body["error"]["type"], "invalid_request_error");
    assert_eq!(body["error"]["message"], "bad param sk-***");
    assert!(body.get("error").unwrap().get("code").is_none());

    let trace = format!("trace-err-resp-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "upstream_bad");
    assert_eq!(body["error"]["message"], "bad param sk-***");

    // passthrough（同协议）保留上游原始错误体
    let trace = format!("trace-err-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(entry_body(OPENAI_CHAT, false, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "upstream_bad");
    ctx.finish().await;
}

// ---------- REQ-041 BUG-071/072/074/075/076 回归 ----------

#[tokio::test]
async fn bugh071_route_selects_next_capable_protocol_within_single_route() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": [OPENAI_RESPONSES, ANTHROPIC_MESSAGES],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-bug071-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(OPENAI_CHAT, false, json!({"stop": ["END"]})),
            &trace,
        )
        .await;
    assert_eq!(
        response.status(),
        200,
        "must not 400 when later protocol is capable"
    );
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from anthropic");
    assert_eq!(
        ctx.mock.protocols("chat").last().map(String::as_str),
        Some(ANTHROPIC_MESSAGES)
    );
    let requests = ctx.mock.requests("chat");
    let last_request = requests.last().unwrap();
    assert_eq!(last_request["stop_sequences"], json!(["END"]));
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(
        event["charge"]["charge_cny_micro"],
        expected_charge(ANTHROPIC_MESSAGES)
    );
    ctx.finish().await;
}

#[tokio::test]
async fn bugh072_canonical_chat_stream_include_usage_and_raw_usage_billing() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    ctx.mock
        .set_behavior("chat", Behavior::StreamRequireIncludeUsage);
    let mut expected_balance = ctx.balance;
    for entry_protocol in [OPENAI_RESPONSES, ANTHROPIC_MESSAGES] {
        let trace = format!("trace-bug072-{entry_protocol}-{}", Uuid::new_v4().simple());
        let response = ctx
            .post_entry(
                entry_protocol,
                entry_body(
                    entry_protocol,
                    true,
                    json!({"metadata": {"user_id": "u-test"}}),
                ),
                &trace,
            )
            .await;
        assert_eq!(response.status(), 200, "{entry_protocol}");
        let body = read_stream_text(response).await;
        assert_stream_text(entry_protocol, &body, "hello from chat", 100, 50);
        let requests = ctx.mock.requests("chat");
        let last_request = requests.last().unwrap();
        assert_eq!(
            last_request["stream_options"]["include_usage"],
            json!(true),
            "{entry_protocol}: canonical chat stream must request usage"
        );
        assert!(
            last_request.get("metadata").is_none(),
            "{entry_protocol}: chat upstream must drop unsupported metadata"
        );
        let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
        assert_eq!(event["outcome"], "success", "{entry_protocol}");
        assert_eq!(event["protocol"], OPENAI_CHAT);
        assert_eq!(
            event["perf"]["dropped_fields"],
            json!(["metadata"]),
            "{entry_protocol}"
        );
        assert_eq!(event["raw_usage"]["prompt_tokens"], 100);
        assert_eq!(event["raw_usage"]["completion_tokens"], 50);
        assert_eq!(event["raw_usage"]["custom"]["source"], "chat");
        assert_eq!(event["response_facts"]["estimated"], false);
        assert_eq!(event["perf"]["estimated"], false);
        assert_ne!(event["usage"].get("estimated"), Some(&json!(true)));
        let charge = expected_charge(OPENAI_CHAT);
        assert_eq!(event["charge"]["charge_cny_micro"], charge);
        expected_balance -= charge;
    }
    assert_eq!(ctx.bal().await, Some(expected_balance));
    ctx.finish().await;
}

#[tokio::test]
async fn bugh074_thinking_effort_mapping_default_fallback_and_disable() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let route_anth = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-anth", "upstream_model": "up-anth",
        "protocols": [ANTHROPIC_MESSAGES], "priority": 10, "weight": 1
    }]));
    let route_chat = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-chat", "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT], "priority": 10, "weight": 1
    }]));
    let route_resp = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-resp", "upstream_model": "up-resp",
        "protocols": [OPENAI_RESPONSES], "priority": 10, "weight": 1
    }]));

    // Chat 入口 reasoning_effort=medium → Anthropic 上游目标档 high（预算 4096）。
    ctx.apply_snapshot(route_anth.clone());
    let trace = format!("trace-bug074-medium-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"reasoning_effort": "medium", "max_tokens": 8192}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("anth").last().unwrap()["thinking"],
        json!({"type": "enabled", "budget_tokens": 4096})
    );

    // Responses 入口 reasoning.effort=xhigh → Chat 上游 reasoning_effort=high。
    ctx.apply_snapshot(route_chat.clone());
    let trace = format!("trace-bug074-xhigh-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(
            entry_body(
                OPENAI_RESPONSES,
                false,
                json!({"reasoning": {"effort": "xhigh"}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["reasoning_effort"],
        json!("high")
    );

    // Anthropic 入口 thinking budget 2048（medium→high）→ Chat 上游 reasoning_effort=high。
    ctx.apply_snapshot(route_chat.clone());
    let trace = format!("trace-bug074-anth-medium-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"thinking": {"type": "enabled", "budget_tokens": 2048}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["reasoning_effort"],
        json!("high")
    );

    // Anthropic 入口 thinking.type=adaptive → Responses 上游默认 high 档。
    ctx.apply_snapshot(route_resp.clone());
    let trace = format!("trace-adaptive-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"thinking": {"type": "adaptive"}, "max_tokens": 16000}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("resp").last().unwrap()["reasoning"],
        json!({"effort": "high"})
    );

    // Anthropic 入口 thinking budget 1024（low）→ Responses 上游 reasoning.effort=low。
    ctx.apply_snapshot(route_resp.clone());
    let trace = format!("trace-bug074-anth-low-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"thinking": {"type": "enabled", "budget_tokens": 1024}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("resp").last().unwrap()["reasoning"],
        json!({"effort": "low"})
    );

    // 未携带 effort → 默认目标档 high（Anthropic 上游预算 4096）。
    ctx.apply_snapshot(route_anth.clone());
    let trace = format!("trace-bug074-default-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(OPENAI_CHAT, false, json!({"max_tokens": 8192})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("anth").last().unwrap()["thinking"],
        json!({"type": "enabled", "budget_tokens": 4096})
    );

    // 模型 reasoning_efforts 仅 [low] + 请求 high → 回退 ≤ high 的最高所选档 low（预算 1024）。
    let mut snapshot = route_anth.clone();
    snapshot["aliases"][0]["reasoning_efforts"] = json!(["low"]);
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-bug074-fallback-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"reasoning_effort": "high", "max_tokens": 4096}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("anth").last().unwrap()["thinking"],
        json!({"type": "enabled", "budget_tokens": 1024})
    );

    // thinking_enabled=false → 不下发思考参数。
    let mut snapshot = route_anth.clone();
    snapshot["aliases"][0]["thinking_enabled"] = json!(false);
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-bug074-disabled-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(OPENAI_CHAT, false, json!({"reasoning_effort": "high"})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let last_request = ctx.mock.requests("anth").last().unwrap().clone();
    assert!(
        last_request.get("thinking").is_none(),
        "thinking_enabled=false must not send thinking: {last_request}"
    );
    ctx.finish().await;
}

#[tokio::test]
async fn bugh079_model_selected_medium_xhigh_preserved_upstream() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let route_anth = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-anth", "upstream_model": "up-anth",
        "protocols": [ANTHROPIC_MESSAGES], "priority": 10, "weight": 1
    }]));
    let route_chat = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-chat", "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT], "priority": 10, "weight": 1
    }]));
    let route_resp = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-resp", "upstream_model": "up-resp",
        "protocols": [OPENAI_RESPONSES], "priority": 10, "weight": 1
    }]));

    // 模型子集 [low, medium]：最终选中 medium → 上游原样下发 medium/2048，不得折叠为 high/4096。
    let with_subset = |base: &Value, subset: Value| {
        let mut snapshot = base.clone();
        snapshot["aliases"][0]["reasoning_efforts"] = subset;
        snapshot
    };

    // Chat 入口请求 high → Anthropic 上游 budget 2048。
    ctx.apply_snapshot(with_subset(&route_anth, json!(["low", "medium"])));
    let trace = format!("trace-bug079-chat-anth-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"reasoning_effort": "high", "max_tokens": 8192}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let last = ctx.mock.requests("anth").last().unwrap().clone();
    assert_eq!(
        last["thinking"],
        json!({"type": "enabled", "budget_tokens": 2048})
    );
    assert_eq!(last["max_tokens"], json!(8192));

    // Responses 入口缺省 → Chat 上游 reasoning_effort=medium。
    ctx.apply_snapshot(with_subset(&route_chat, json!(["low", "medium"])));
    let trace = format!("trace-bug079-resp-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(
            entry_body(OPENAI_RESPONSES, false, json!({"max_output_tokens": 8192})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["reasoning_effort"],
        json!("medium")
    );

    // Chat 入口请求 high → Responses 上游 reasoning.effort=medium。
    ctx.apply_snapshot(with_subset(&route_resp, json!(["low", "medium"])));
    let trace = format!("trace-bug079-chat-resp-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"reasoning_effort": "high", "max_tokens": 8192}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("resp").last().unwrap()["reasoning"],
        json!({"effort": "medium"})
    );

    // Anthropic 入口 thinking budget 4096（请求归一→high）→ Chat 上游最终档 medium。
    ctx.apply_snapshot(with_subset(&route_chat, json!(["low", "medium"])));
    let trace = format!("trace-bug079-anth-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({
                    "thinking": {"type": "enabled", "budget_tokens": 4096},
                    "max_tokens": 8192
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["reasoning_effort"],
        json!("medium")
    );

    // 模型子集 [xhigh, max] + 请求 high → 最终选中 xhigh → 上游 xhigh/8192。
    ctx.apply_snapshot(with_subset(&route_anth, json!(["xhigh", "max"])));
    let trace = format!("trace-bug079-xhigh-anth-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"reasoning_effort": "high", "max_tokens": 16384}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let last = ctx.mock.requests("anth").last().unwrap().clone();
    assert_eq!(
        last["thinking"],
        json!({"type": "enabled", "budget_tokens": 8192})
    );
    assert_eq!(last["max_tokens"], json!(16384));

    ctx.apply_snapshot(with_subset(&route_chat, json!(["xhigh", "max"])));
    let trace = format!("trace-bug079-xhigh-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(
            entry_body(
                OPENAI_RESPONSES,
                false,
                json!({
                    "reasoning": {"effort": "high"},
                    "max_output_tokens": 16384
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["reasoning_effort"],
        json!("xhigh")
    );

    ctx.apply_snapshot(with_subset(&route_resp, json!(["xhigh", "max"])));
    let trace = format!("trace-bug079-xhigh-resp-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({
                    "reasoning_effort": "high",
                    "max_tokens": 16384
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("resp").last().unwrap()["reasoning"],
        json!({"effort": "xhigh"})
    );
    ctx.finish().await;
}

#[tokio::test]
async fn bugh080_anthropic_thinking_respects_max_tokens() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let route_anth = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-anth", "upstream_model": "up-anth",
        "protocols": [ANTHROPIC_MESSAGES], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(route_anth);

    for entry_protocol in [OPENAI_CHAT, OPENAI_RESPONSES] {
        for effort in [None, Some("medium"), Some("high")] {
            for max_tokens in [64i64, 1024, 2048, 4096] {
                let extra = match entry_protocol {
                    OPENAI_CHAT => {
                        let mut extra = json!({"max_tokens": max_tokens});
                        if let Some(effort) = effort {
                            extra["reasoning_effort"] = json!(effort);
                        }
                        extra
                    }
                    _ => {
                        let mut extra = json!({"max_output_tokens": max_tokens});
                        if let Some(effort) = effort {
                            extra["reasoning"] = json!({"effort": effort});
                        }
                        extra
                    }
                };
                let trace = format!(
                    "trace-bug080-{entry_protocol}-{effort:?}-{max_tokens}-{}",
                    Uuid::new_v4().simple()
                );
                let response = ctx
                    .post_entry(
                        entry_protocol,
                        entry_body(entry_protocol, false, extra),
                        &trace,
                    )
                    .await;
                assert_eq!(
                    response.status(),
                    200,
                    "{entry_protocol} effort={effort:?} max_tokens={max_tokens}"
                );
                let last = ctx.mock.requests("anth").last().unwrap().clone();
                assert_eq!(
                    last["max_tokens"],
                    json!(max_tokens),
                    "{entry_protocol} effort={effort:?} max_tokens={max_tokens}: {last}"
                );
                if max_tokens <= 1024 {
                    assert!(
                        last.get("thinking").is_none(),
                        "max_tokens<=1024 must omit thinking: {entry_protocol} effort={effort:?} max_tokens={max_tokens}: {last}"
                    );
                } else {
                    let thinking = last.get("thinking").unwrap_or_else(|| {
                        panic!(
                            "thinking expected: {entry_protocol} effort={effort:?} max_tokens={max_tokens}: {last}"
                        )
                    });
                    let budget_tokens = thinking["budget_tokens"]
                        .as_i64()
                        .unwrap_or_else(|| panic!("thinking.budget_tokens missing: {last}"));
                    // 默认/medium/high 入口均归一为 high（4096），大于等于 max_tokens 时钳制为 max_tokens-1。
                    assert_eq!(
                        budget_tokens,
                        max_tokens - 1,
                        "{entry_protocol} effort={effort:?} max_tokens={max_tokens}: {last}"
                    );
                    assert!(
                        (1024..max_tokens).contains(&budget_tokens),
                        "illegal budget/max_tokens: {last}"
                    );
                }
            }
        }
    }
    ctx.finish().await;
}

#[tokio::test]
async fn bugh075_canonical_unsupported_fields_dropped_and_passthrough_kept() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;

    // Chat json_object → Anthropic canonical：丢弃 response_format，记录 dropped_fields，不阻断请求。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-anth", "upstream_model": "up-anth",
        "protocols": [ANTHROPIC_MESSAGES], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let before = ctx.mock.calls("anth");
    let trace = format!("trace-bug075-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"response_format": {"type": "json_object"}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from anthropic");
    let upstream = ctx.mock.requests("anth").last().unwrap().clone();
    assert!(upstream.get("output_config").is_none());
    assert!(upstream.get("response_format").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["response_format"]));
    assert_eq!(ctx.mock.calls("anth"), before + 1);

    // Anthropic top_k → Chat canonical：丢弃 top_k，记录 dropped_fields，不阻断请求。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-chat", "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let before = ctx.mock.calls("chat");
    let trace = format!("trace-bug075-anth-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(ANTHROPIC_MESSAGES, false, json!({"top_k": 5})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from chat");
    let upstream = ctx.mock.requests("chat").last().unwrap().clone();
    assert!(upstream.get("top_k").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], OPENAI_CHAT);
    assert_eq!(event["perf"]["dropped_fields"], json!(["top_k"]));
    assert_eq!(ctx.mock.calls("chat"), before + 1);

    // Responses text.format json_object → Anthropic canonical：丢弃 response_format 并记录。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-anth", "upstream_model": "up-anth",
        "protocols": [ANTHROPIC_MESSAGES], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let before = ctx.mock.calls("anth");
    let trace = format!("trace-bug075-resp-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(
            entry_body(
                OPENAI_RESPONSES,
                false,
                json!({"text": {"format": {"type": "json_object"}}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_RESPONSES, &body, "hello from anthropic");
    let upstream = ctx.mock.requests("anth").last().unwrap().clone();
    assert!(upstream.get("output_config").is_none());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["response_format"]));
    assert_eq!(ctx.mock.calls("anth"), before + 1);

    // passthrough 保留未知字段并返回 200，不走转换丢弃逻辑。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-chat", "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let before = ctx.mock.calls("chat");
    let trace = format!("trace-bug075-pass-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_chat(
            entry_body(
                OPENAI_CHAT,
                false,
                json!({"response_format": {"type": "json_object"}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        ctx.mock.requests("chat").last().unwrap()["response_format"]["type"],
        json!("json_object")
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert!(event["perf"].get("dropped_fields").is_none());
    assert_eq!(ctx.mock.calls("chat"), before + 1);

    // Responses 兼容提示 store/include/text.verbosity 走 canonical 翻译：store=false 保留，
    // include/text.verbosity 忽略且不阻断请求。
    let trace = format!("trace-bug075-compat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(
            entry_body(
                OPENAI_RESPONSES,
                false,
                json!({
                    "store": false,
                    "include": ["reasoning.encrypted_content"],
                    "text": {"verbosity": "medium"}
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let upstream = ctx.mock.requests("chat").last().unwrap().clone();
    assert_eq!(upstream["store"], json!(false));
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert!(event["perf"].get("dropped_fields").is_none());
    ctx.finish().await;
}

#[tokio::test]
async fn bugh076_stream_error_event_marks_error_and_refunds_without_output() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0", "version_id": "ver-1",
        "channel_id": "ch-chat", "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT], "priority": 10, "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);

    // 1) HTTP 200 SSE + error 事件、无模型输出 → outcome=error、错误分类、客户端收到错误帧、不扣费。
    ctx.mock.set_behavior("chat", Behavior::StreamErrorEvent);
    let trace = format!("trace-bug076-nooutput-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body = read_stream_text(response).await;
    assert!(
        body.contains("event: error") && body.contains("\"error\""),
        "client must receive error frame: {body}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "upstream_stream_error");
    assert_eq!(event["http_status"], 200);
    assert_eq!(event["upstream_error"]["code"], "overloaded");
    assert_eq!(event["upstream_error"]["type"], "server_error");
    assert!(event["upstream_error"]["message"]
        .as_str()
        .unwrap()
        .contains("overloaded"));
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(event["response_facts"]["output_chars"], 0);
    assert_eq!(ctx.bal().await, Some(ctx.balance));

    // 2) 已有部分输出再遇 error 事件 → 仍按 error 记事件，部分输出按既有 has_output 规则计费。
    ctx.mock
        .set_behavior("chat", Behavior::StreamPartialThenError);
    let trace = format!("trace-bug076-partial-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body = read_stream_text(response).await;
    assert!(body.contains("partial "), "partial output missing: {body}");
    assert!(
        body.contains("event: error") && body.contains("\"error\""),
        "client must receive error frame: {body}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "upstream_stream_error");
    assert_eq!(event["http_status"], 200);
    let charge = event["charge"]["charge_cny_micro"].as_i64().unwrap();
    assert!(charge > 0, "partial output should be billed: {event}");
    assert_eq!(event["response_facts"]["estimated"], true);
    assert_eq!(ctx.bal().await, Some(ctx.balance - charge));
    ctx.finish().await;
}

#[tokio::test]
async fn route_normalize_targets_selects_configured_upstream_protocol() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let mut expected_balance = ctx.balance;

    let assert_last_protocol = |channel: &str, expected: &str| {
        let protocols = ctx.mock.protocols(channel);
        assert_eq!(
            protocols.last().map(String::as_str),
            Some(expected),
            "channel={channel} protocols={protocols:?}"
        );
    };

    // 1) 配置 normalize_targets={"anthropic_messages":"openai_responses"} → 走 /responses 而非默认 chat。
    let configured_snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-multi",
        "protocols": [OPENAI_CHAT, OPENAI_RESPONSES],
        "normalize_targets": {"anthropic_messages": OPENAI_RESPONSES},
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(configured_snapshot.clone());
    let trace = format!("trace-norm-config-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_entry(
            ANTHROPIC_MESSAGES,
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"metadata": {"user_id": "u-test"}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from responses");
    assert_last_protocol("chat", OPENAI_RESPONSES);
    let last_request = ctx
        .mock
        .requests("chat")
        .last()
        .cloned()
        .expect("upstream request");
    assert_eq!(last_request["model"], "up-multi");
    assert_eq!(last_request["metadata"]["user_id"], "u-test");
    assert_eq!(last_request["store"], json!(true));
    assert!(
        last_request.get("input").is_some() && last_request.get("messages").is_none(),
        "responses upstream body expected: {last_request}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["entry_protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["protocol"], OPENAI_RESPONSES);
    assert!(event["perf"].get("dropped_fields").is_none());
    let charge = expected_charge(OPENAI_RESPONSES);
    assert_eq!(event["charge"]["charge_cny_micro"], charge);
    expected_balance -= charge;
    assert_eq!(ctx.bal().await, Some(expected_balance));

    // 2) 未配置 normalize_targets → 回退首个可用协议 openai_chat。
    let default_snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-multi",
        "protocols": [OPENAI_CHAT, OPENAI_RESPONSES],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(default_snapshot);
    let trace = format!("trace-norm-default-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_entry(
            ANTHROPIC_MESSAGES,
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({"metadata": {"user_id": "u-test"}}),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from chat");
    assert_last_protocol("chat", OPENAI_CHAT);
    let chat_request = ctx
        .mock
        .requests("chat")
        .last()
        .cloned()
        .expect("upstream request");
    assert!(
        chat_request.get("metadata").is_none(),
        "chat upstream must omit metadata when store is not enabled: {chat_request}"
    );
    assert!(chat_request.get("store").is_none(), "{chat_request}");
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["entry_protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["protocol"], OPENAI_CHAT);
    assert_eq!(event["perf"]["dropped_fields"], json!(["metadata"]));
    let charge = expected_charge(OPENAI_CHAT);
    assert_eq!(event["charge"]["charge_cny_micro"], charge);
    expected_balance -= charge;
    assert_eq!(ctx.bal().await, Some(expected_balance));

    // 3) 配置目标不在 protocols 中 → 回退首个可用协议 openai_chat。
    let target_not_declared = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-multi",
        "protocols": [OPENAI_CHAT, OPENAI_RESPONSES],
        "normalize_targets": {"anthropic_messages": ANTHROPIC_MESSAGES},
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(target_not_declared);
    let trace = format!("trace-norm-invalid-target-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_entry(
            ANTHROPIC_MESSAGES,
            entry_body(ANTHROPIC_MESSAGES, false, json!({})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from chat");
    assert_last_protocol("chat", OPENAI_CHAT);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["protocol"], OPENAI_CHAT);
    expected_balance -= expected_charge(OPENAI_CHAT);

    // 4) 显式配置 openai_responses：即使请求含 Responses 不支持的 stop，也不静默回退；
    //    canonical 转换丢弃 stop 并记录 dropped_fields，metadata 按 store 规则保留。
    ctx.apply_snapshot(configured_snapshot.clone());
    let chat_calls_before = ctx.mock.calls("chat");
    let trace = format!("trace-norm-capability-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_entry(
            ANTHROPIC_MESSAGES,
            entry_body(
                ANTHROPIC_MESSAGES,
                false,
                json!({
                    "stop_sequences": ["END"],
                    "metadata": {"user_id": "u-test"}
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(ANTHROPIC_MESSAGES, &body, "hello from responses");
    assert_eq!(ctx.mock.calls("chat"), chat_calls_before + 1);
    assert_last_protocol("chat", OPENAI_RESPONSES);
    let last_request = ctx.mock.requests("chat").last().unwrap().clone();
    assert!(last_request.get("stop").is_none());
    assert!(last_request.get("stop_sequences").is_none());
    assert_eq!(last_request["metadata"]["user_id"], "u-test");
    assert_eq!(last_request["store"], json!(true));
    assert!(last_request.get("input").is_some());
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["entry_protocol"], ANTHROPIC_MESSAGES);
    assert_eq!(event["protocol"], OPENAI_RESPONSES);
    assert_eq!(event["perf"]["dropped_fields"], json!(["stop"]));
    expected_balance -= expected_charge(OPENAI_RESPONSES);

    // 5) 入口协议在 protocols 中仍透传（即使配置了 normalize_targets），未知字段保留。
    let passthrough_snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-multi",
        "protocols": [OPENAI_CHAT, OPENAI_RESPONSES],
        "normalize_targets": {"openai_chat": OPENAI_RESPONSES},
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(passthrough_snapshot);
    let trace = format!("trace-norm-passthrough-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_entry(
            OPENAI_CHAT,
            entry_body(OPENAI_CHAT, false, json!({"unknown_field": {"keep": true}})),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_entry_response_text(OPENAI_CHAT, &body, "hello from chat");
    assert_last_protocol("chat", OPENAI_CHAT);
    let last_request = ctx
        .mock
        .requests("chat")
        .last()
        .cloned()
        .expect("upstream request");
    assert_eq!(last_request["unknown_field"]["keep"], true);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["entry_protocol"], OPENAI_CHAT);
    assert_eq!(event["protocol"], OPENAI_CHAT);
    expected_balance -= expected_charge(OPENAI_CHAT);

    assert_eq!(ctx.bal().await, Some(expected_balance));
    ctx.finish().await;
}

#[tokio::test]
async fn anthropic_cache_control_translates_to_responses_breakpoint_and_cache_usage() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    ctx.apply_snapshot(ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-resp",
        "upstream_model": "gpt-6.2-sol",
        "protocols": [OPENAI_RESPONSES],
        "priority": 10,
        "weight": 1
    }])));
    ctx.mock.set_behavior("resp", Behavior::CacheUsage);

    let trace = format!("trace-cache-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_messages(
            entry_body(
                ANTHROPIC_MESSAGES,
                true,
                json!({
                    "system": [{
                        "type": "text",
                        "text": "stable legal prefix",
                        "cache_control": {"type": "ephemeral", "ttl": "5m"}
                    }],
                    "max_tokens": 16000
                }),
            ),
            &trace,
        )
        .await;
    assert_eq!(response.status(), 200);

    let upstream = ctx
        .mock
        .requests("resp")
        .last()
        .cloned()
        .expect("upstream responses request");
    assert!(
        upstream.get("instructions").is_none(),
        "marked system prompt must be sent as developer input for cacheability: {upstream}"
    );
    assert_eq!(
        upstream["prompt_cache_options"],
        json!({"mode": "explicit"})
    );
    assert_eq!(upstream["input"][0]["role"], "developer");
    assert_eq!(
        upstream["input"][0]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );

    let text = read_stream_text(response).await;
    let message_delta = text
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .find(|data| data["type"] == "message_delta")
        .expect("message_delta frame");
    assert_eq!(message_delta["usage"]["input_tokens"], 3);
    assert_eq!(message_delta["usage"]["output_tokens"], 350);
    assert_eq!(message_delta["usage"]["cache_creation_input_tokens"], 7428);
    assert_eq!(message_delta["usage"]["cache_read_input_tokens"], 0);
    assert_eq!(
        message_delta["usage"]["output_tokens_details"]["thinking_tokens"],
        61
    );

    ctx.finish().await;
}

#[tokio::test]
async fn responses_namespace_tools_passthrough_and_canonical_chat() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let extra = json!({
        "input": [
            {"role": "user", "content": "hello"},
            {
                "type": "additional_tools",
                "id": "at_1",
                "role": "developer",
                "tools": [{
                    "type": "namespace",
                    "name": "functions",
                    "description": "",
                    "tools": [
                        {
                            "type": "custom",
                            "name": "exec",
                            "description": "Run JS code",
                            "format": {"type": "text"}
                        },
                        {
                            "type": "function",
                            "name": "wait",
                            "parameters": {"type": "object", "properties": {}}
                        }
                    ]
                }]
            }
        ],
        "tools": [{
            "type": "namespace",
            "name": "clock",
            "description": "Tools for reading time.",
            "tools": [{
                "type": "function",
                "name": "sleep",
                "description": "Pause",
                "parameters": {
                    "type": "object",
                    "properties": {"duration_ms": {"type": "number"}}
                }
            }]
        }]
    });

    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-resp",
        "upstream_model": "up-resp",
        "protocols": [OPENAI_RESPONSES],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-codex-ns-pass-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, false, extra.clone()), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let upstream = ctx.mock.requests("resp").last().unwrap().clone();
    assert_eq!(upstream["tools"][0]["type"], "namespace");
    assert_eq!(upstream["input"][1]["type"], "additional_tools");

    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-codex-ns-chat-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, false, extra), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let upstream = ctx.mock.requests("chat").last().unwrap().clone();
    let tool_names: Vec<&str> = upstream["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect();
    assert!(tool_names.contains(&"functions__exec"));
    assert!(tool_names.contains(&"functions__wait"));
    assert!(tool_names.contains(&"clock__sleep"));
    ctx.finish().await;
}

#[tokio::test]
async fn bugh081_client_close_after_terminal_event_is_success() {
    let Some(ctx) = TestEnv::start(TestOptions {
        routes: vec![(1, "up-resp", 10, 1, vec![OPENAI_RESPONSES])],
        ..Default::default()
    })
    .await
    else {
        return;
    };
    ctx.mock.set_behavior("resp", Behavior::StreamCompletedHold);
    let trace = format!("trace-close-terminal-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let mut received = String::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !received.contains("response.completed") {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "terminal event not received: {received}"
        );
        let chunk = tokio::time::timeout(remaining, stream.next())
            .await
            .expect("stream timeout")
            .expect("stream ended before terminal event")
            .expect("stream chunk");
        received.push_str(&String::from_utf8_lossy(&chunk));
    }
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(5)).await;
    assert_eq!(event["outcome"], "success");
    assert_eq!(event["error_class"], Value::Null);
    assert_eq!(event["perf"]["client_abort"], false);
    assert_eq!(event["raw_usage"]["output_tokens"], 150);
    ctx.finish().await;
}

#[tokio::test]
async fn responses_passthrough_forwards_unknown_future_shapes_without_ir_reject() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let _ = &ctx.state;
    let extra = json!({
        "input": [
            {"role": "user", "content": "hi"},
            {"type": "future_compact_item", "payload": {"opaque": true}},
            {"type": "some_future_item", "foo": [1, 2, 3]}
        ],
        "tools": [
            {"type": "future_tool", "config": {"x": 1}},
            {
                "type": "namespace",
                "name": "functions",
                "description": "",
                "tools": [{"type": "future_member", "name": "exec"}]
            }
        ],
        "future_top_level": {"keep": "me", "nested": [true, null, 3]},
        "max_output_tokens": 77
    });
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-resp",
        "upstream_model": "up-resp",
        "protocols": [OPENAI_RESPONSES],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let trace = format!("trace-future-pass-{}", Uuid::new_v4().simple());
    let response = ctx
        .client
        .post(format!("{}/v1/responses", ctx.gateway_url))
        .bearer_auth(&ctx.key_token)
        .header("X-Trace-Id", &trace)
        .header("User-Agent", "codex_cli_rs/0.1")
        .json(&entry_body(OPENAI_RESPONSES, false, extra.clone()))
        .send()
        .await
        .expect("send responses");
    assert_eq!(response.status(), 200);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(3)).await;
    assert_eq!(event["user_agent"], "codex_cli_rs/0.1");
    assert_eq!(event["client_ip"], "127.0.0.1");
    let upstream = ctx.mock.requests("resp").last().unwrap().clone();
    assert_eq!(upstream["model"], "up-resp");
    assert_eq!(upstream["input"][1]["type"], "future_compact_item");
    assert_eq!(upstream["input"][1]["payload"]["opaque"], true);
    assert_eq!(upstream["input"][2]["type"], "some_future_item");
    assert_eq!(upstream["tools"][0]["type"], "future_tool");
    assert_eq!(upstream["tools"][1]["tools"][0]["type"], "future_member");
    assert_eq!(
        upstream["future_top_level"],
        json!({"keep": "me", "nested": [true, null, 3]})
    );
    assert_eq!(upstream["max_output_tokens"], 77);

    // 仅 canonical 路由时仍保持 fail-closed，返回严格解析错误而不是静默翻译未知字段。
    let snapshot = ctx.with_routes(json!([{
        "route_target_id": "rt-0",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT],
        "priority": 10,
        "weight": 1
    }]));
    ctx.apply_snapshot(snapshot);
    let chat_requests_before = ctx.mock.requests("chat").len();
    let trace = format!("trace-future-canonical-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, false, extra), &trace)
        .await;
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "unsupported_capability");
    assert_eq!(ctx.mock.requests("chat").len(), chat_requests_before);
    ctx.finish().await;
}

#[tokio::test]
async fn gemini_native_passthrough_and_cross_protocol_conversion() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    let mut base = ctx.snapshot_value.clone();
    base["aliases"][0]["entry_protocols"] =
        json!([OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES, GEMINI]);

    // 1) Gemini 入口 ↔ Gemini 上游：透传（请求体移除 model/stream，端点按模型与流式拼装）。
    let mut snapshot = base.clone();
    snapshot["aliases"][0]["routes"] = json!([{
        "route_target_id": "rt-gem",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-gemini",
        "protocols": [GEMINI],
        "priority": 10,
        "weight": 1
    }]);
    ctx.apply_snapshot(snapshot);
    for stream in [false, true] {
        let trace = format!("trace-gem-pass-{stream}-{}", Uuid::new_v4().simple());
        let body = entry_body(GEMINI, stream, json!({"unknown_field": {"keep": true}}));
        let response = ctx.post_gemini(stream, body, &trace).await;
        assert_eq!(response.status(), 200, "gemini passthrough stream={stream}");
        if stream {
            let rendered = read_stream_text(response).await;
            assert_stream_text(GEMINI, &rendered, "hello from gemini", 100, 50);
        } else {
            let body: Value = response.json().await.unwrap();
            assert_entry_response_text(GEMINI, &body, "hello from gemini");
            assert_eq!(body["usageMetadata"]["promptTokenCount"], 100);
            assert_eq!(body["usageMetadata"]["candidatesTokenCount"], 50);
        }
        let requests = ctx.mock.requests("chat");
        let last = requests.last().expect("gemini upstream request");
        assert!(
            last.get("model").is_none(),
            "gemini upstream body must not carry model: {last}"
        );
        assert!(
            last.get("stream").is_none(),
            "gemini upstream body must not carry stream: {last}"
        );
        assert_eq!(last["unknown_field"]["keep"], true);
        assert_eq!(
            ctx.mock.protocols("chat").last().map(String::as_str),
            Some(GEMINI)
        );
    }

    // 2) Gemini 入口 → OpenAI Chat 上游（canonical 翻译）。
    let mut snapshot = base.clone();
    snapshot["aliases"][0]["routes"] = json!([{
        "route_target_id": "rt-chat",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-chat",
        "protocols": [OPENAI_CHAT],
        "priority": 10,
        "weight": 1
    }]);
    ctx.apply_snapshot(snapshot);
    for stream in [false, true] {
        let trace = format!("trace-gem-chat-{stream}-{}", Uuid::new_v4().simple());
        let body = entry_body(GEMINI, stream, json!({}));
        let response = ctx.post_gemini(stream, body, &trace).await;
        assert_eq!(response.status(), 200, "gemini->chat stream={stream}");
        if stream {
            let rendered = read_stream_text(response).await;
            assert_stream_text(GEMINI, &rendered, "hello from chat", 100, 50);
        } else {
            let body: Value = response.json().await.unwrap();
            assert_entry_response_text(GEMINI, &body, "hello from chat");
        }
        let requests = ctx.mock.requests("chat");
        let last = requests.last().expect("chat upstream request");
        assert_eq!(last["model"], "up-chat");
        assert_eq!(last["messages"][0]["role"], "user");
        assert_eq!(last["messages"][0]["content"], "hello");
        assert_eq!(last["stream"], stream);
    }

    // 3) OpenAI Chat / Responses 入口 → Gemini 上游（canonical 翻译）。
    let mut snapshot = base.clone();
    snapshot["aliases"][0]["routes"] = json!([{
        "route_target_id": "rt-gem",
        "version_id": "ver-1",
        "channel_id": "ch-chat",
        "upstream_model": "up-gemini",
        "protocols": [GEMINI],
        "priority": 10,
        "weight": 1
    }]);
    ctx.apply_snapshot(snapshot);
    for entry_protocol in [OPENAI_CHAT, OPENAI_RESPONSES] {
        for stream in [false, true] {
            let trace = format!(
                "trace-{entry_protocol}-gem-{stream}-{}",
                Uuid::new_v4().simple()
            );
            let body = entry_body(entry_protocol, stream, json!({}));
            let response = ctx.post_entry(entry_protocol, body, &trace).await;
            assert_eq!(
                response.status(),
                200,
                "{entry_protocol}->gemini stream={stream}"
            );
            if stream {
                let rendered = read_stream_text(response).await;
                assert_stream_text(entry_protocol, &rendered, "hello from gemini", 100, 50);
            } else {
                let body: Value = response.json().await.unwrap();
                assert_entry_response_text(entry_protocol, &body, "hello from gemini");
            }
            let requests = ctx.mock.requests("chat");
            let last = requests.last().expect("gemini upstream request");
            assert!(last.get("model").is_none());
            assert!(last.get("stream").is_none());
            assert_eq!(last["contents"][0]["role"], "user");
            assert_eq!(last["contents"][0]["parts"][0]["text"], "hello");
            assert_eq!(last["generationConfig"]["maxOutputTokens"], 64);
            assert_eq!(
                ctx.mock.protocols("chat").last().map(String::as_str),
                Some(GEMINI)
            );
        }
    }
    ctx.finish().await;
}

#[tokio::test]
async fn stream_idle_timeout_emits_error_frame_and_refunds() {
    let opts = TestOptions {
        stream_idle_timeout_secs: Some(1),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior("chat", Behavior::StreamHeadersHang);
    let trace = format!("trace-idle-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body = read_stream_text(response).await;
    assert!(
        body.contains("stream_idle_timeout"),
        "translated stream must emit error frame: {body}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "stream_idle_timeout");
    assert_eq!(event["http_status"], 200);
    assert_eq!(event["charge"]["charge_cny_micro"], 0);
    assert_eq!(ctx.bal().await, Some(ctx.balance));
    assert_eq!(ctx.frozen().await, Some(0));
    ctx.finish().await;
}

#[tokio::test]
async fn stream_max_duration_timeout_emits_error_and_refunds() {
    let opts = TestOptions {
        stream_idle_timeout_secs: Some(0),
        stream_max_duration_secs: Some(1),
        ..TestOptions::default()
    };
    let Some(ctx) = TestEnv::start(opts).await else {
        return;
    };
    ctx.mock.set_behavior("chat", Behavior::StreamHeadersHang);
    let trace = format!("trace-maxdur-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body = read_stream_text(response).await;
    assert!(
        body.contains("stream_max_duration"),
        "translated stream must emit timeout error frame: {body}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "stream_max_duration");
    assert_eq!(ctx.bal().await, Some(ctx.balance));
    assert_eq!(ctx.frozen().await, Some(0));
    ctx.finish().await;
}

#[tokio::test]
async fn stream_mid_broken_translation_emits_error_frame() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    ctx.mock.set_behavior("chat", Behavior::StreamMidBroken);
    let trace = format!("trace-broken-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let body = read_stream_text(response).await;
    assert!(
        body.contains("event: error") || body.contains("response.failed"),
        "translated stream must emit terminal error frame: {body}"
    );
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "stream_broken");
    ctx.finish().await;
}

#[tokio::test]
async fn stream_error_event_then_client_disconnect_not_marked_canceled() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    ctx.mock.set_behavior("chat", Behavior::StreamErrorThenHold);
    let trace = format!("trace-err-disconnect-{}", Uuid::new_v4().simple());
    let response = ctx
        .post_responses(entry_body(OPENAI_RESPONSES, true, json!({})), &trace)
        .await;
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    let mut seen = String::new();
    while let Some(chunk) = stream.next().await {
        seen.push_str(&String::from_utf8_lossy(&chunk.expect("chunk")));
        if seen.contains("response.failed") || seen.contains("event: error") {
            break;
        }
    }
    assert!(seen.contains("event: error"), "error frame missing: {seen}");
    drop(stream);
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(4)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "upstream_stream_error");
    ctx.finish().await;
}

#[tokio::test]
async fn stream_commit_failure_marks_error_billing_unavailable() {
    let Some(ctx) = TestEnv::start(TestOptions::default()).await else {
        return;
    };
    ctx.mock.set_behavior("chat", Behavior::StreamCompletedHold);
    let trace = format!("trace-stream-commit-{}", Uuid::new_v4().simple());
    let client = ctx.client.clone();
    let url = format!("{}/v1/chat/completions", ctx.gateway_url);
    let token = ctx.key_token.clone();
    let trace_task = trace.clone();
    let handle = tokio::spawn(async move {
        client
            .post(url)
            .bearer_auth(token)
            .header("X-Trace-Id", trace_task)
            .json(&json!({
                "model": "test-model",
                "messages": [{"role": "user", "content": "hi"}],
                "stream": true
            }))
            .send()
            .await
            .expect("send")
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    while ctx.mock.calls("chat") == 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(ctx.mock.calls("chat"), 1);
    // reserve 已完成后破坏热键，使 commit Lua 失败。
    redis_set(
        &ctx.redis,
        &format!("mf-bal:{}", ctx.tenant_id),
        "corrupt-not-int",
    )
    .await;
    let response = handle.await.expect("join");
    assert_eq!(response.status(), 200);
    let _ = read_stream_text(response).await;
    let (_, event) = wait_event(&ctx.redis, &trace, Duration::from_secs(5)).await;
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["error_class"], "billing_unavailable");
    assert_eq!(event["http_status"], 503);
    assert_eq!(event["upstream_error"]["code"], "billing_unavailable");
    assert!(event["charge"]["charge_cny_micro"].as_i64().unwrap() > 0);
    redis_del(
        &ctx.redis,
        &[
            format!("mf-bal:{}", ctx.tenant_id),
            format!("mf-frozen:{}", ctx.tenant_id),
            format!("mf-gen:{}", ctx.tenant_id),
            format!("mf-gen-seq:{}", ctx.tenant_id),
        ],
    )
    .await;
    ctx.finish().await;
}
