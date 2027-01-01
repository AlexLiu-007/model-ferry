//! `mf-worker` Prometheus 指标与内部健康端点（`/metrics`、`/livez`、`/readyz`）。

use crate::worker::config::WorkerConfig;
use crate::worker::consumer::{ConsumerSettings, ConsumerStats};
use crate::worker::redis_util;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use redis::aio::MultiplexedConnection;
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const TIME_BUCKETS_SECONDS: [f64; 12] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0,
];
const BATCH_SIZE_BUCKETS: [f64; 8] = [1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0];
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Default, Clone)]
struct FloatHistogram {
    buckets: Vec<f64>,
    counts: Vec<u64>,
    sum: f64,
    count: u64,
}

impl FloatHistogram {
    fn new(bounds: &[f64]) -> Self {
        Self {
            buckets: bounds.to_vec(),
            counts: vec![0; bounds.len()],
            sum: 0.0,
            count: 0,
        }
    }

    fn observe(&mut self, value: f64) {
        for (index, bound) in self.buckets.iter().enumerate() {
            if value <= *bound {
                self.counts[index] += 1;
            }
        }
        self.sum += value;
        self.count += 1;
    }

    fn render(&self, out: &mut String, name: &str, help: &str) {
        let _ = writeln!(out, "# HELP {name} {help}");
        let _ = writeln!(out, "# TYPE {name} histogram");
        for (bound, count) in self.buckets.iter().zip(self.counts.iter()) {
            let _ = writeln!(out, "{name}_bucket{{le=\"{bound}\"}} {count}");
        }
        let _ = writeln!(out, "{name}_bucket{{le=\"+Inf\"}} {}", self.count);
        let _ = writeln!(out, "{name}_sum {}", self.sum);
        let _ = writeln!(out, "{name}_count {}", self.count);
    }
}

/// Worker 进程内指标：低基数固定标签，request_id/租户/模型只写日志不写指标。
pub struct WorkerMetrics {
    events: Mutex<BTreeMap<String, u64>>,
    batches: Mutex<BTreeMap<String, u64>>,
    batch_duration: Mutex<FloatHistogram>,
    batch_size: Mutex<FloatHistogram>,
    read_timeouts: AtomicU64,
    reconnects_read_error: AtomicU64,
    reconnects_timeout: AtomicU64,
    spool_scanned: AtomicU64,
    spool_ingested: AtomicU64,
    spool_failed: AtomicU64,
    dlq_replayed: AtomicU64,
    dlq_failed: AtomicU64,
    fx_failures: AtomicU64,
    reconcile_failures: AtomicU64,
    stream_lag: AtomicI64,
    stream_pending: AtomicI64,
    oldest_pending_age_secs: AtomicI64,
    dlq_length: AtomicI64,
    spool_pending: AtomicI64,
    redis_up: AtomicI64,
    db_up: AtomicI64,
    heartbeat_ts: AtomicU64,
    read_success_ts: AtomicU64,
    persist_success_ts: AtomicU64,
    fx_success_ts: AtomicU64,
    reconcile_success_ts: AtomicU64,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

impl Default for WorkerMetrics {
    fn default() -> Self {
        let now = now_unix_secs();
        Self {
            events: Mutex::new(BTreeMap::new()),
            batches: Mutex::new(BTreeMap::new()),
            batch_duration: Mutex::new(FloatHistogram::new(&TIME_BUCKETS_SECONDS)),
            batch_size: Mutex::new(FloatHistogram::new(&BATCH_SIZE_BUCKETS)),
            read_timeouts: AtomicU64::new(0),
            reconnects_read_error: AtomicU64::new(0),
            reconnects_timeout: AtomicU64::new(0),
            spool_scanned: AtomicU64::new(0),
            spool_ingested: AtomicU64::new(0),
            spool_failed: AtomicU64::new(0),
            dlq_replayed: AtomicU64::new(0),
            dlq_failed: AtomicU64::new(0),
            fx_failures: AtomicU64::new(0),
            reconcile_failures: AtomicU64::new(0),
            stream_lag: AtomicI64::new(0),
            stream_pending: AtomicI64::new(0),
            oldest_pending_age_secs: AtomicI64::new(0),
            dlq_length: AtomicI64::new(0),
            spool_pending: AtomicI64::new(0),
            redis_up: AtomicI64::new(0),
            db_up: AtomicI64::new(0),
            heartbeat_ts: AtomicU64::new(now),
            read_success_ts: AtomicU64::new(now),
            persist_success_ts: AtomicU64::new(0),
            fx_success_ts: AtomicU64::new(now),
            reconcile_success_ts: AtomicU64::new(now),
        }
    }
}

impl WorkerMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    fn inc_event(&self, outcome: &str, count: u64) {
        if count == 0 {
            return;
        }
        if let Ok(mut events) = self.events.lock() {
            *events.entry(outcome.to_owned()).or_insert(0) += count;
        }
    }

    fn inc_batch(&self, result: &str) {
        if let Ok(mut batches) = self.batches.lock() {
            *batches.entry(result.to_owned()).or_insert(0) += 1;
        }
    }

    pub fn record_heartbeat(&self) {
        self.heartbeat_ts.store(now_unix_secs(), Ordering::Relaxed);
    }

    pub fn record_read_success(&self) {
        let now = now_unix_secs();
        self.heartbeat_ts.store(now, Ordering::Relaxed);
        self.read_success_ts.store(now, Ordering::Relaxed);
    }

    pub fn record_persist_success(&self) {
        self.persist_success_ts
            .store(now_unix_secs(), Ordering::Relaxed);
    }

    pub fn record_fx_success(&self) {
        self.fx_success_ts.store(now_unix_secs(), Ordering::Relaxed);
    }

    pub fn record_fx_failure(&self) {
        self.fx_failures.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_reconcile_success(&self) {
        self.reconcile_success_ts
            .store(now_unix_secs(), Ordering::Relaxed);
    }

    pub fn record_reconcile_failure(&self) {
        self.reconcile_failures.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_read_timeout(&self) {
        self.read_timeouts.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_reconnect(&self, reason: &str) {
        match reason {
            "timeout" => {
                self.reconnects_timeout.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                self.reconnects_read_error.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    pub fn record_batch(&self, count: usize, duration: Duration, result: &str) {
        self.inc_batch(result);
        if let Ok(mut hist) = self.batch_size.lock() {
            hist.observe(count as f64);
        }
        if let Ok(mut hist) = self.batch_duration.lock() {
            hist.observe(duration.as_secs_f64());
        }
    }

    pub fn record_stats_delta(&self, before: &ConsumerStats, after: &ConsumerStats) {
        let inserted = after.processed.saturating_sub(before.processed);
        self.inc_event("inserted", inserted);
        if inserted > 0 {
            self.record_persist_success();
        }
        self.inc_event(
            "duplicate",
            after.duplicates.saturating_sub(before.duplicates),
        );
        self.inc_event("failed", after.failed.saturating_sub(before.failed));
        self.inc_event(
            "dead_lettered",
            after.dead_lettered.saturating_sub(before.dead_lettered),
        );
        self.inc_event("claimed", after.claimed.saturating_sub(before.claimed));
        self.inc_event("spooled", after.spooled.saturating_sub(before.spooled));
        self.inc_event("replayed", after.replayed.saturating_sub(before.replayed));
    }

    pub fn record_spool_report(&self, scanned: usize, ingested: usize, failed: usize) {
        self.spool_scanned
            .fetch_add(scanned as u64, Ordering::Relaxed);
        self.spool_ingested
            .fetch_add(ingested as u64, Ordering::Relaxed);
        self.spool_failed
            .fetch_add(failed as u64, Ordering::Relaxed);
    }

    pub fn record_dlq_replay(&self, replayed: usize, failed: usize) {
        self.dlq_replayed
            .fetch_add(replayed as u64, Ordering::Relaxed);
        self.dlq_failed.fetch_add(failed as u64, Ordering::Relaxed);
    }

    pub fn set_redis_up(&self, up: bool) {
        self.redis_up.store(i64::from(up), Ordering::Relaxed);
    }

    pub fn set_db_up(&self, up: bool) {
        self.db_up.store(i64::from(up), Ordering::Relaxed);
    }

    pub fn set_stream_gauges(
        &self,
        lag: i64,
        pending: i64,
        oldest_age_secs: i64,
        dlq_len: i64,
        spool_pending: i64,
    ) {
        self.stream_lag.store(lag.max(0), Ordering::Relaxed);
        self.stream_pending.store(pending.max(0), Ordering::Relaxed);
        self.oldest_pending_age_secs
            .store(oldest_age_secs.max(0), Ordering::Relaxed);
        self.dlq_length.store(dlq_len.max(0), Ordering::Relaxed);
        self.spool_pending
            .store(spool_pending.max(0), Ordering::Relaxed);
    }

    pub fn heartbeat_age_secs(&self) -> u64 {
        now_unix_secs().saturating_sub(self.heartbeat_ts.load(Ordering::Relaxed))
    }

    pub fn redis_up(&self) -> bool {
        self.redis_up.load(Ordering::Relaxed) > 0
    }

    pub fn db_up(&self) -> bool {
        self.db_up.load(Ordering::Relaxed) > 0
    }

    pub fn summary_line(&self) -> String {
        let events = self
            .events
            .lock()
            .map(|events| {
                events
                    .iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        format!(
            "{events} lag={} pending={} dlq={} spool_pending={} redis_up={} db_up={} heartbeat_age_secs={}",
            self.stream_lag.load(Ordering::Relaxed),
            self.stream_pending.load(Ordering::Relaxed),
            self.dlq_length.load(Ordering::Relaxed),
            self.spool_pending.load(Ordering::Relaxed),
            self.redis_up.load(Ordering::Relaxed),
            self.db_up.load(Ordering::Relaxed),
            self.heartbeat_age_secs()
        )
    }

    pub fn render(&self, pool: Option<&PgPool>) -> String {
        let mut out = String::new();
        let events = self
            .events
            .lock()
            .map(|map| map.clone())
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "# HELP mf_worker_events_total Processed usage stream events by outcome"
        );
        let _ = writeln!(out, "# TYPE mf_worker_events_total counter");
        for (outcome, count) in events {
            let _ = writeln!(
                out,
                "mf_worker_events_total{{outcome=\"{}\"}} {count}",
                outcome.replace('"', "")
            );
        }

        let batches = self
            .batches
            .lock()
            .map(|map| map.clone())
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "# HELP mf_worker_batches_total Stream read/process batches by result"
        );
        let _ = writeln!(out, "# TYPE mf_worker_batches_total counter");
        for (result, count) in batches {
            let _ = writeln!(
                out,
                "mf_worker_batches_total{{result=\"{}\"}} {count}",
                result.replace('"', "")
            );
        }

        if let Ok(hist) = self.batch_size.lock() {
            hist.render(&mut out, "mf_worker_batch_size", "Usage stream batch size");
        }
        if let Ok(hist) = self.batch_duration.lock() {
            hist.render(
                &mut out,
                "mf_worker_batch_process_duration_seconds",
                "Usage stream batch processing duration (seconds)",
            );
        }

        let _ = writeln!(
            out,
            "# HELP mf_worker_read_timeouts_total XREADGROUP timeouts"
        );
        let _ = writeln!(out, "# TYPE mf_worker_read_timeouts_total counter");
        let _ = writeln!(
            out,
            "mf_worker_read_timeouts_total {}",
            self.read_timeouts.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            out,
            "# HELP mf_worker_redis_reconnects_total Redis stream reconnect attempts"
        );
        let _ = writeln!(out, "# TYPE mf_worker_redis_reconnects_total counter");
        let _ = writeln!(
            out,
            "mf_worker_redis_reconnects_total{{reason=\"read_error\"}} {}",
            self.reconnects_read_error.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            out,
            "mf_worker_redis_reconnects_total{{reason=\"timeout\"}} {}",
            self.reconnects_timeout.load(Ordering::Relaxed)
        );
        let simple_counters = [
            (
                "mf_worker_spool_scanned_total",
                "Spool files scanned",
                self.spool_scanned.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_spool_ingested_total",
                "Spool files ingested",
                self.spool_ingested.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_spool_failed_total",
                "Spool files failed",
                self.spool_failed.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_dlq_replayed_total",
                "DLQ entries replayed",
                self.dlq_replayed.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_dlq_replay_failed_total",
                "DLQ replay failures",
                self.dlq_failed.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_fx_failures_total",
                "FX check failures",
                self.fx_failures.load(Ordering::Relaxed),
            ),
            (
                "mf_worker_reconcile_failures_total",
                "Reconcile failures",
                self.reconcile_failures.load(Ordering::Relaxed),
            ),
        ];
        for (name, help, value) in simple_counters {
            let _ = writeln!(out, "# HELP {name} {help}");
            let _ = writeln!(out, "# TYPE {name} counter");
            let _ = writeln!(out, "{name} {value}");
        }

        let gauges = [
            (
                "mf_worker_loop_heartbeat_timestamp_seconds",
                "Consumption loop last heartbeat timestamp",
                self.heartbeat_ts.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_last_read_success_timestamp_seconds",
                "Last successful XREADGROUP timestamp",
                self.read_success_ts.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_last_persist_success_timestamp_seconds",
                "Last successful event persistence timestamp",
                self.persist_success_ts.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_fx_last_success_timestamp_seconds",
                "Last successful FX task timestamp",
                self.fx_success_ts.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_reconcile_last_success_timestamp_seconds",
                "Last successful reconcile task timestamp",
                self.reconcile_success_ts.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_stream_lag",
                "Usage stream consumer group lag",
                self.stream_lag.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_stream_pending",
                "Usage stream consumer group pending entries",
                self.stream_pending.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_stream_oldest_pending_age_seconds",
                "Oldest pending usage stream entry age",
                self.oldest_pending_age_secs.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_dlq_length",
                "Usage DLQ stream length",
                self.dlq_length.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_spool_pending",
                "Spool JSON files pending replay",
                self.spool_pending.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_redis_up",
                "Worker Redis availability",
                self.redis_up.load(Ordering::Relaxed) as f64,
            ),
            (
                "mf_worker_db_up",
                "Worker PostgreSQL availability",
                self.db_up.load(Ordering::Relaxed) as f64,
            ),
        ];
        for (name, help, value) in gauges {
            let _ = writeln!(out, "# HELP {name} {help}");
            let _ = writeln!(out, "# TYPE {name} gauge");
            let _ = writeln!(out, "{name} {value}");
        }
        if let Some(pool) = pool {
            let _ = writeln!(
                out,
                "# HELP mf_worker_db_pool_connections Current worker PostgreSQL pool connections"
            );
            let _ = writeln!(out, "# TYPE mf_worker_db_pool_connections gauge");
            let _ = writeln!(
                out,
                "mf_worker_db_pool_connections{{state=\"size\"}} {}",
                pool.size()
            );
            let _ = writeln!(
                out,
                "mf_worker_db_pool_connections{{state=\"idle\"}} {}",
                pool.num_idle()
            );
        }
        out
    }
}

struct WorkerHttpState {
    metrics: Arc<WorkerMetrics>,
    pool: PgPool,
    heartbeat_stale_secs: u64,
    metrics_token: Option<String>,
}

fn constant_time_eq(expected: &str, provided: &str) -> bool {
    let expected = expected.as_bytes();
    let provided = provided.as_bytes();
    if expected.len() != provided.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in expected.iter().zip(provided) {
        diff |= left ^ right;
    }
    diff == 0
}

fn authorized(expected: &str, headers: &HeaderMap) -> bool {
    if let Some(provided) = headers
        .get("x-metrics-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if constant_time_eq(expected, provided) {
            return true;
        }
    }
    if let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
    {
        if let Some((scheme, token)) = raw.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") && constant_time_eq(expected, token.trim()) {
                return true;
            }
        }
    }
    false
}

async fn metrics_handler(
    State(state): State<Arc<WorkerHttpState>>,
    headers: HeaderMap,
) -> Response {
    if let Some(expected) = state.metrics_token.as_deref() {
        if !authorized(expected, &headers) {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                "metrics token required",
            )
                .into_response();
        }
    }
    let body = state.metrics.render(Some(&state.pool));
    let mut response = Response::new(axum::body::Body::from(body));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

async fn livez_handler(State(state): State<Arc<WorkerHttpState>>) -> Response {
    if state.metrics.heartbeat_age_secs() > state.heartbeat_stale_secs {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({ "status": "stalled" })),
        )
            .into_response();
    }
    axum::Json(serde_json::json!({ "status": "ok" })).into_response()
}

async fn readyz_handler(State(state): State<Arc<WorkerHttpState>>) -> Response {
    let loop_ok = state.metrics.heartbeat_age_secs() <= state.heartbeat_stale_secs;
    let ready = loop_ok && state.metrics.redis_up() && state.metrics.db_up();
    if ready {
        axum::Json(serde_json::json!({ "status": "ok" })).into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({
                "status": "not_ready",
                "loop_ok": loop_ok,
                "redis_up": state.metrics.redis_up(),
                "db_up": state.metrics.db_up(),
            })),
        )
            .into_response()
    }
}

/// 启动 worker 指标/健康 HTTP 服务；绑定失败会在启动时返回错误。
pub async fn spawn_http_server(
    config: &WorkerConfig,
    metrics: Arc<WorkerMetrics>,
    pool: PgPool,
) -> anyhow::Result<JoinHandle<()>> {
    let listener = TcpListener::bind(&config.metrics_addr)
        .await
        .map_err(|err| anyhow::anyhow!("bind worker metrics {}: {err}", config.metrics_addr))?;
    let heartbeat_stale_secs = config
        .block_ms
        .saturating_add(redis_util::STREAM_TIMEOUT_GRACE_MS)
        .saturating_add(30_000)
        / 1000;
    let state = Arc::new(WorkerHttpState {
        metrics,
        pool,
        heartbeat_stale_secs: heartbeat_stale_secs.max(30),
        metrics_token: config.metrics_token.clone(),
    });
    let app = Router::new()
        .route("/metrics", get(metrics_handler))
        .route("/livez", get(livez_handler))
        .route("/readyz", get(readyz_handler))
        .with_state(state);
    let handle = tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            tracing::error!(error = %err, "worker metrics HTTP server exited");
        }
    });
    Ok(handle)
}

/// 周期刷新 stream lag/pending/DLQ/spool/Redis/DB 状态到 gauge。
pub fn spawn_gauge_refresh(
    metrics: Arc<WorkerMetrics>,
    redis_client: redis::Client,
    pool: PgPool,
    settings: ConsumerSettings,
    spool_dir: Option<PathBuf>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(REFRESH_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            refresh_gauges_once(
                &metrics,
                &redis_client,
                &pool,
                &settings,
                spool_dir.as_deref(),
            )
            .await;
        }
    })
}

async fn refresh_gauges_once(
    metrics: &WorkerMetrics,
    redis_client: &redis::Client,
    pool: &PgPool,
    settings: &ConsumerSettings,
    spool_dir: Option<&std::path::Path>,
) {
    let db_up = tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool),
    )
    .await
    .is_ok_and(|result| result.is_ok());
    metrics.set_db_up(db_up);

    let spool_pending = count_spool_files(spool_dir).await;
    let redis_result = tokio::time::timeout(Duration::from_secs(3), async {
        let mut conn = redis_util::connect(redis_client).await?;
        let lag = query_group_lag(&mut conn, &settings.stream, &settings.group).await?;
        let (pending, oldest_age) =
            query_pending_summary(&mut conn, &settings.stream, &settings.group).await?;
        let dlq_len: i64 = redis::cmd("XLEN")
            .arg(&settings.dlq)
            .query_async(&mut conn)
            .await
            .map_err(|err| anyhow::anyhow!("XLEN {}: {err}", settings.dlq))?;
        Ok::<(i64, i64, i64, i64), anyhow::Error>((lag, pending, oldest_age, dlq_len))
    })
    .await;
    match redis_result {
        Ok(Ok((lag, pending, oldest_age, dlq_len))) => {
            metrics.set_redis_up(true);
            metrics.set_stream_gauges(lag, pending, oldest_age, dlq_len, spool_pending);
        }
        Ok(Err(err)) => {
            metrics.set_redis_up(false);
            tracing::warn!(error = %err, "worker metrics Redis refresh failed");
        }
        Err(_) => {
            metrics.set_redis_up(false);
            tracing::warn!("worker metrics Redis refresh timed out");
        }
    }
}

async fn count_spool_files(spool_dir: Option<&std::path::Path>) -> i64 {
    let Some(dir) = spool_dir else {
        return 0;
    };
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(_) => return 0,
    };
    let mut count = 0i64;
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            count += 1;
        }
    }
    count
}

async fn query_group_lag(
    conn: &mut MultiplexedConnection,
    stream: &str,
    group: &str,
) -> anyhow::Result<i64> {
    let reply: redis::Value = redis::cmd("XINFO")
        .arg("GROUPS")
        .arg(stream)
        .query_async(conn)
        .await
        .map_err(|err| anyhow::anyhow!("XINFO GROUPS {stream}: {err}"))?;
    for row in redis_util::value_as_array(&reply) {
        let parts = redis_util::value_as_array(row);
        let mut name = None;
        let mut lag: Option<i64> = None;
        let mut pending: Option<i64> = None;
        let mut index = 0;
        while index + 1 < parts.len() {
            let key = redis_util::value_to_string(&parts[index]);
            let value = &parts[index + 1];
            match key.as_deref() {
                Some("name") => name = redis_util::value_to_string(value),
                Some("lag") => lag = redis_util::value_to_i64(value),
                Some("pending") => pending = redis_util::value_to_i64(value),
                _ => {}
            }
            index += 2;
        }
        if name.as_deref() == Some(group) {
            // Redis 7 XINFO GROUPS 提供 lag；旧版本缺失时回退为 pending 作为保守估计。
            return Ok(lag.or(pending).unwrap_or(0));
        }
    }
    Ok(0)
}

async fn query_pending_summary(
    conn: &mut MultiplexedConnection,
    stream: &str,
    group: &str,
) -> anyhow::Result<(i64, i64)> {
    let reply: redis::Value = redis::cmd("XPENDING")
        .arg(stream)
        .arg(group)
        .query_async(conn)
        .await
        .map_err(|err| anyhow::anyhow!("XPENDING {stream}: {err}"))?;
    let parts = redis_util::value_as_array(&reply);
    let pending = parts
        .first()
        .and_then(redis_util::value_to_i64)
        .unwrap_or(0);
    let oldest_id = parts
        .get(1)
        .and_then(redis_util::value_to_string)
        .unwrap_or_default();
    let age_secs = stream_id_age_secs(&oldest_id).unwrap_or(0);
    Ok((pending, age_secs))
}

fn stream_id_age_secs(id: &str) -> Option<i64> {
    let millis = id.split('-').next()?.parse::<i64>().ok()?;
    if millis <= 0 {
        return None;
    }
    let now_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as i64;
    Some((now_millis - millis).max(0) / 1000)
}

/// 提供给运行循环的轻量摘要辅助（按需在调用点记录）。
pub fn log_periodic_summary(metrics: &WorkerMetrics, stats: &ConsumerStats) {
    tracing::info!(
        processed = stats.processed,
        duplicates = stats.duplicates,
        failed = stats.failed,
        dead_lettered = stats.dead_lettered,
        claimed = stats.claimed,
        spooled = stats.spooled,
        replayed = stats.replayed,
        metrics = %metrics.summary_line(),
        "mf-worker periodic summary"
    );
}

/// 工具：等待一个 future，但仅用于测试/可观测性扩展保留。
#[allow(dead_code)]
pub async fn await_or_log<F: Future<Output = ()>>(future: F, label: &str) {
    let started = Instant::now();
    future.await;
    tracing::debug!(
        label,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "worker task finished"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_includes_events_gauges_and_histograms() {
        let metrics = WorkerMetrics::new();
        let before = ConsumerStats::default();
        let after = ConsumerStats {
            processed: 2,
            duplicates: 1,
            failed: 1,
            dead_lettered: 1,
            claimed: 1,
            acked: 2,
            spooled: 1,
            replayed: 1,
        };
        metrics.record_stats_delta(&before, &after);
        metrics.record_batch(5, Duration::from_millis(50), "ok");
        metrics.set_stream_gauges(12, 3, 45, 1, 2);
        metrics.set_redis_up(true);
        metrics.set_db_up(true);
        let rendered = metrics.render(None);
        assert!(rendered.contains("mf_worker_events_total{outcome=\"inserted\"} 2"));
        assert!(rendered.contains("mf_worker_events_total{outcome=\"failed\"} 1"));
        assert!(rendered.contains("mf_worker_batch_size_count 1"));
        assert!(rendered.contains("mf_worker_stream_lag 12"));
        assert!(rendered.contains("mf_worker_redis_up 1"));
        assert!(rendered.contains("mf_worker_db_up 1"));
        assert_eq!(
            rendered
                .matches("# HELP mf_worker_redis_reconnects_total")
                .count(),
            1
        );
        assert_eq!(
            rendered
                .matches("mf_worker_redis_reconnects_total{reason=")
                .count(),
            2
        );
    }

    #[test]
    fn stream_id_age_is_non_negative_and_handles_invalid() {
        assert_eq!(stream_id_age_secs("bad"), None);
        assert_eq!(stream_id_age_secs("0-0"), None);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let age = stream_id_age_secs(&format!("{}-0", now_ms - 5_000)).unwrap();
        assert!((4..=6).contains(&age), "age={age}");
    }
}
