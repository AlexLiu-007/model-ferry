use crate::api::middleware::client_ip::ClientIp;
use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use mf_obs::request_id as rid;
use redis::aio::MultiplexedConnection;
use sqlx::PgPool;
use std::collections::HashSet;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::Instrument;

pub const REQUEST_ID_HEADER: &str = "x-request-id";

const QUIET_REQUEST_PATHS: &[&str] = &[
    "/livez",
    "/readyz",
    "/healthz",
    "/metrics",
    "/internal/gateway/v1/snapshot",
    "/internal/gateway/v1/nodes/heartbeat",
];
const REDIS_TIMEOUT: Duration = Duration::from_millis(150);
const DB_TIMEOUT: Duration = Duration::from_millis(200);
const REDIS_BACKOFF: Duration = Duration::from_secs(5);
const MAX_ALLOCATION_ATTEMPTS: usize = 64;
const METRICS_CACHE_TTL: Duration = Duration::from_secs(30);
const METRICS_REDIS_TIMEOUT: Duration = Duration::from_millis(500);
const DEFAULT_KEY_ALERT_THRESHOLD: u64 = 5_000_000;

#[derive(Clone, Debug, Default)]
pub struct RequestIdMetrics {
    pub redis_up: bool,
    pub db_keys: u64,
    pub used_memory_bytes: u64,
    pub alert_threshold: u64,
    pub capacity_exceeded: bool,
}

fn should_log_request(path: &str) -> bool {
    !QUIET_REQUEST_PATHS.contains(&path)
}

#[derive(Clone, Debug)]
pub struct RequestId(pub String);

/// 请求 ID 分配器：随机候选 + 本地集合 + Redis SET NX（无 TTL）+ usage_requests 碰撞校验。
pub struct RequestIdAllocator {
    redis: Option<redis::Client>,
    connection: tokio::sync::Mutex<Option<MultiplexedConnection>>,
    seen: Mutex<HashSet<u64>>,
    skip_until: Mutex<Option<Instant>>,
    usage_skip_until: Mutex<Option<Instant>>,
    metrics_cache: Mutex<Option<(Instant, RequestIdMetrics)>>,
}

impl RequestIdAllocator {
    pub fn from_env() -> Self {
        let redis = std::env::var("REDIS_URL")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .and_then(|url| match redis::Client::open(url) {
                Ok(client) => Some(client),
                Err(error) => {
                    tracing::warn!(error = %mf_obs::redact_credentials(&error.to_string()), "invalid REDIS_URL; request IDs use local uniqueness only");
                    None
                }
            });
        Self {
            redis,
            connection: tokio::sync::Mutex::new(None),
            seen: Mutex::new(HashSet::new()),
            skip_until: Mutex::new(None),
            usage_skip_until: Mutex::new(None),
            metrics_cache: Mutex::new(None),
        }
    }

    fn alert_threshold() -> u64 {
        std::env::var("REQUEST_ID_KEY_ALERT_THRESHOLD")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_KEY_ALERT_THRESHOLD)
    }

    /// Redis 请求 ID 键数量/内存快照，缓存 30 秒避免 metrics scrape 频繁访问 Redis。
    pub async fn metrics_snapshot(&self) -> RequestIdMetrics {
        let threshold = Self::alert_threshold();
        if let Ok(cache) = self.metrics_cache.lock() {
            if let Some((captured, snapshot)) = cache.as_ref() {
                if captured.elapsed() < METRICS_CACHE_TTL {
                    let mut snapshot = snapshot.clone();
                    snapshot.alert_threshold = threshold;
                    snapshot.capacity_exceeded = snapshot.db_keys > threshold;
                    return snapshot;
                }
            }
        }
        let mut snapshot = RequestIdMetrics {
            redis_up: false,
            alert_threshold: threshold,
            ..Default::default()
        };
        if let Some(client) = self.redis.as_ref() {
            let query = tokio::time::timeout(METRICS_REDIS_TIMEOUT, async {
                let mut guard = self.connection.lock().await;
                if guard.is_none() {
                    let connection = client
                        .get_multiplexed_async_connection_with_config(
                            &redis::AsyncConnectionConfig::new(),
                        )
                        .await
                        .map_err(|error| error.to_string())?;
                    *guard = Some(connection);
                }
                let connection = guard.as_mut().expect("Redis connection initialized");
                let memory_info: String = redis::cmd("INFO")
                    .arg("memory")
                    .query_async(connection)
                    .await
                    .map_err(|error| error.to_string())?;
                let db_keys: u64 = redis::cmd("DBSIZE")
                    .query_async(connection)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok::<(u64, u64), String>((parse_used_memory(&memory_info), db_keys))
            })
            .await;
            match query {
                Ok(Ok((used_memory_bytes, db_keys))) => {
                    snapshot.redis_up = true;
                    snapshot.used_memory_bytes = used_memory_bytes;
                    snapshot.db_keys = db_keys;
                    snapshot.capacity_exceeded = db_keys > threshold;
                }
                Ok(Err(error)) => {
                    *self.connection.lock().await = None;
                    tracing::warn!(
                        error = %mf_obs::redact_credentials(&error),
                        "request ID Redis metrics query failed"
                    );
                }
                Err(_) => {
                    *self.connection.lock().await = None;
                    tracing::warn!("request ID Redis metrics query timed out");
                }
            }
        }
        if snapshot.redis_up {
            if let Ok(mut cache) = self.metrics_cache.lock() {
                *cache = Some((Instant::now(), snapshot.clone()));
            }
        }
        snapshot
    }

    fn redis_backoff_active(&self) -> bool {
        self.skip_until
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|until| Instant::now() < until)
    }

    async fn mark_redis_failed(&self, reason: &str) {
        {
            let mut connection = self.connection.lock().await;
            *connection = None;
        }
        if let Ok(mut skip_until) = self.skip_until.lock() {
            *skip_until = Some(Instant::now() + REDIS_BACKOFF);
        }
        tracing::warn!(
            error = %reason,
            "request ID Redis reservation unavailable; falling back to local/DB uniqueness"
        );
    }

    /// `Some(true)` 已预占，`Some(false)` 已存在，`None` 表示 Redis 暂不可用。
    async fn reserve_redis(&self, candidate: &str) -> Option<bool> {
        let client = self.redis.as_ref()?;
        if self.redis_backoff_active() {
            return None;
        }
        let key = format!("{}{candidate}", rid::REDIS_KEY_PREFIX);
        let reservation = tokio::time::timeout(REDIS_TIMEOUT, async {
            let mut guard = self.connection.lock().await;
            if guard.is_none() {
                let connection = client
                    .get_multiplexed_async_connection_with_config(
                        &redis::AsyncConnectionConfig::new(),
                    )
                    .await
                    .map_err(|error| error.to_string())?;
                *guard = Some(connection);
            }
            let connection = guard.as_mut().expect("Redis connection initialized");
            let reply: Option<String> = redis::cmd("SET")
                .arg(&key)
                .arg("1")
                .arg("NX")
                .query_async(connection)
                .await
                .map_err(|error| error.to_string())?;
            Ok::<Option<String>, String>(reply)
        })
        .await;
        match reservation {
            Ok(Ok(Some(_))) => Some(true),
            Ok(Ok(None)) => Some(false),
            Ok(Err(error)) => {
                self.mark_redis_failed(&error).await;
                None
            }
            Err(_) => {
                self.mark_redis_failed("redis reservation timed out").await;
                None
            }
        }
    }

    fn mark_usage_check_failed(&self) {
        if let Ok(mut skip_until) = self.usage_skip_until.lock() {
            *skip_until = Some(Instant::now() + REDIS_BACKOFF);
        }
    }

    async fn used_by_gateway(&self, pool: &PgPool, candidate: &str) -> Option<bool> {
        let in_backoff = self
            .usage_skip_until
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|until| Instant::now() < until);
        if in_backoff {
            return None;
        }
        let query = sqlx::query_scalar::<_, i64>(
            "SELECT 1 FROM usage_requests WHERE request_id = $1 LIMIT 1",
        )
        .bind(candidate)
        .fetch_optional(pool);
        match tokio::time::timeout(DB_TIMEOUT, query).await {
            Ok(Ok(Some(_))) => Some(true),
            Ok(Ok(None)) => Some(false),
            Ok(Err(error)) => {
                tracing::warn!(error = %error, "request ID usage collision check failed");
                self.mark_usage_check_failed();
                None
            }
            Err(_) => {
                tracing::warn!("request ID usage collision check timed out");
                self.mark_usage_check_failed();
                None
            }
        }
    }

    fn remember(&self, candidate: &str) -> bool {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        candidate.hash(&mut hasher);
        self.seen
            .lock()
            .map(|mut seen| seen.insert(hasher.finish()))
            .unwrap_or(true)
    }

    pub async fn next(&self, pool: &PgPool) -> String {
        for _ in 0..MAX_ALLOCATION_ATTEMPTS {
            let candidate = rid::generate_candidate();
            let redis_outcome = self.reserve_redis(&candidate).await;
            if matches!(redis_outcome, Some(false)) {
                continue;
            }
            if redis_outcome.is_none() && !self.remember(&candidate) {
                continue;
            }
            if matches!(self.used_by_gateway(pool, &candidate).await, Some(true)) {
                continue;
            }
            return candidate;
        }
        loop {
            let candidate = rid::generate_candidate();
            let redis_outcome = self.reserve_redis(&candidate).await;
            if matches!(redis_outcome, Some(false)) {
                continue;
            }
            if redis_outcome.is_none() && !self.remember(&candidate) {
                continue;
            }
            if matches!(self.used_by_gateway(pool, &candidate).await, Some(true)) {
                continue;
            }
            return candidate;
        }
    }
}

fn parse_used_memory(info: &str) -> u64 {
    info.lines()
        .find_map(|line| line.strip_prefix("used_memory:"))
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_redis_used_memory() {
        let info = "# Memory\r\nused_memory:123456\r\nused_memory_human:120.56K\r\n";
        assert_eq!(parse_used_memory(info), 123456);
        assert_eq!(parse_used_memory(""), 0);
    }
}

impl fmt::Debug for RequestIdAllocator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestIdAllocator")
            .field("redis", &self.redis.is_some())
            .finish()
    }
}

async fn resolve_request_id(incoming: Option<String>, path: &str, state: &AppState) -> String {
    if let Some(value) = incoming {
        return value;
    }
    if !should_log_request(path) {
        return rid::generate_candidate();
    }
    state.request_ids.next(state.db.writer()).await
}

struct ClientIpField(Option<IpAddr>);

impl fmt::Display for ClientIpField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(ip) => write!(f, "{ip}"),
            None => f.write_str("-"),
        }
    }
}

pub async fn request_id_middleware(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let incoming = request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| rid::is_valid(value))
        .map(str::to_owned);
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let request_id = resolve_request_id(incoming, &path, &state).await;
    let client_ip = request
        .extensions()
        .get::<ClientIp>()
        .and_then(|client_ip| client_ip.0);
    request
        .extensions_mut()
        .insert(RequestId(request_id.clone()));
    let started = Instant::now();
    let log_request = should_log_request(&path);
    let span = if log_request {
        tracing::info_span!(
            "request",
            request_id = %request_id,
            method = %method,
            path = %path,
            client_ip = %ClientIpField(client_ip)
        )
    } else {
        tracing::debug_span!(
            "request",
            request_id = %request_id,
            method = %method,
            path = %path,
            client_ip = %ClientIpField(client_ip)
        )
    };
    let mut response = next.run(request).instrument(span.clone()).await;
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response
            .headers_mut()
            .insert(HeaderName::from_static(REQUEST_ID_HEADER), value);
    }
    if log_request {
        tracing::info!(
            parent: &span,
            status = response.status().as_u16(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            "request completed"
        );
    } else {
        tracing::debug!(
            parent: &span,
            status = response.status().as_u16(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            "request completed"
        );
    }
    response
}
