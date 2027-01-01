//! 网关共享状态：快照（读多写少原子替换）、HTTP 客户端、Redis、PG、指标、密钥缓存。

use crate::api::error::ApiError;
use crate::config::GatewayConfig;
use crate::infra::redis::{redis_command_timeout, RedisHandle};
use crate::observability::metrics::Metrics;
use crate::routing::{CooldownTracker, SecretCache};
use crate::snapshot::{
    compile_snapshot, fetch_snapshot, send_heartbeat, CompiledSnapshot, HeartbeatBody,
    SnapshotFetchError, SnapshotPayload,
};
use crate::upstream::ServiceAccountTokenCache;
use chrono::{DateTime, FixedOffset, Utc};
use futures_util::StreamExt;
use mf_obs::request_id as rid;
use sqlx::PgPool;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub const CFG_REV_CHANNEL: &str = "mf-cfg:rev";

/// 并发准入许可：持有到普通请求结束或流式任务结束；`0` 并发配置时为 `Unlimited`。
pub enum AdmissionPermit {
    Unlimited,
    Limited(OwnedSemaphorePermit),
}

pub struct AppState {
    pub config: Arc<GatewayConfig>,
    snapshot: RwLock<Option<Arc<CompiledSnapshot>>>,
    pub http: reqwest::Client,
    pub redis: Arc<RedisHandle>,
    pub db: Option<PgPool>,
    pub metrics: Arc<Metrics>,
    pub secret_cache: SecretCache,
    pub service_account_cache: ServiceAccountTokenCache,
    pub started_at: DateTime<FixedOffset>,
    admission: Option<Arc<Semaphore>>,
    pub cooldown: CooldownTracker,
    request_id_redis_skip_until: Mutex<Option<Instant>>,
    request_id_usage_skip_until: Mutex<Option<Instant>>,
    request_ids_seen_local: Mutex<HashSet<u64>>,
}

impl AppState {
    pub async fn new(config: GatewayConfig) -> Result<Arc<Self>, String> {
        let redis = RedisHandle::new(&config.redis_url)
            .map_err(|err| format!("invalid REDIS_URL: {err}"))?;
        let db = match config.database_url.as_deref() {
            Some(url) => {
                let pool = sqlx::postgres::PgPoolOptions::new()
                    .max_connections(config.db_max_connections)
                    .acquire_timeout(config.db_acquire_timeout)
                    .idle_timeout(Some(config.db_idle_timeout))
                    .max_lifetime(Some(config.db_max_lifetime))
                    .connect(url)
                    .await
                    .map_err(|err| format!("failed to connect PostgreSQL: {err}"))?;
                Some(pool)
            }
            None => None,
        };
        let http = reqwest::Client::builder()
            .connect_timeout(config.upstream_connect_timeout)
            .pool_idle_timeout(Duration::from_secs(90))
            .no_proxy()
            .build()
            .map_err(|err| format!("failed to build http client: {err}"))?;
        let admission = (config.max_concurrent_requests > 0)
            .then(|| Arc::new(Semaphore::new(config.max_concurrent_requests)));
        let cooldown = CooldownTracker::new(config.channel_cooldown);
        Ok(Arc::new(Self {
            config: Arc::new(config),
            snapshot: RwLock::new(None),
            http,
            redis: Arc::new(redis),
            db,
            metrics: Arc::new(Metrics::new()),
            secret_cache: SecretCache::default(),
            service_account_cache: ServiceAccountTokenCache::default(),
            started_at: Utc::now().fixed_offset(),
            admission,
            cooldown,
            request_id_redis_skip_until: Mutex::new(None),
            request_id_usage_skip_until: Mutex::new(None),
            request_ids_seen_local: Mutex::new(HashSet::new()),
        }))
    }

    pub fn snapshot(&self) -> Option<Arc<CompiledSnapshot>> {
        self.snapshot.read().ok().and_then(|guard| guard.clone())
    }

    fn remember_local_request_id(&self, candidate: &str) -> bool {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        candidate.hash(&mut hasher);
        self.request_ids_seen_local
            .lock()
            .map(|mut seen| seen.insert(hasher.finish()))
            .unwrap_or(true)
    }

    fn request_id_redis_backoff_active(&self) -> bool {
        self.request_id_redis_skip_until
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|until| Instant::now() < until)
    }

    /// Redis 预占：`Some(true)` 成功，`Some(false)` 已存在，`None` 暂不可用。
    async fn reserve_request_id_redis(&self, candidate: &str) -> Option<bool> {
        if self.request_id_redis_backoff_active() {
            return None;
        }
        let timeout_ms = if self.config.redis_timeout_ms == 0 {
            300
        } else {
            self.config.redis_timeout_ms.min(300)
        };
        let key = format!("{}{candidate}", rid::REDIS_KEY_PREFIX);
        let result = redis_command_timeout(timeout_ms, async {
            let mut connection = self.redis.connection().await?;
            let reply: Option<String> = redis::cmd("SET")
                .arg(&key)
                .arg("1")
                .arg("NX")
                .arg("EX")
                .arg(rid::GATEWAY_RESERVATION_TTL_SECS)
                .query_async(&mut connection)
                .await?;
            Ok::<Option<String>, redis::RedisError>(reply)
        })
        .await;
        match result {
            Ok(Some(_)) => Some(true),
            Ok(None) => Some(false),
            Err(error) => {
                self.redis.invalidate().await;
                if let Ok(mut skip_until) = self.request_id_redis_skip_until.lock() {
                    *skip_until = Some(Instant::now() + Duration::from_secs(5));
                }
                tracing::warn!(
                    error = %error,
                    "request ID Redis reservation unavailable; falling back to DB uniqueness"
                );
                None
            }
        }
    }

    fn mark_request_id_usage_check_failed(&self) {
        if let Ok(mut skip_until) = self.request_id_usage_skip_until.lock() {
            *skip_until = Some(Instant::now() + Duration::from_secs(5));
        }
    }

    /// 数据库历史唯一性校验：`Some(true)` 已存在，`Some(false)` 未使用，`None` 校验不可用。
    async fn usage_request_exists(&self, candidate: &str) -> Option<bool> {
        let pool = self.db.as_ref()?;
        let in_backoff = self
            .request_id_usage_skip_until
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
        match tokio::time::timeout(Duration::from_millis(300), query).await {
            Ok(Ok(Some(_))) => Some(true),
            Ok(Ok(None)) => Some(false),
            Ok(Err(error)) => {
                tracing::warn!(error = %error, "request ID DB uniqueness check failed");
                self.mark_request_id_usage_check_failed();
                None
            }
            Err(_) => {
                tracing::warn!("request ID DB uniqueness check timed out");
                self.mark_request_id_usage_check_failed();
                None
            }
        }
    }

    /// 分配全局唯一 `mf-xxxxxxx-xxxxxx` 请求 ID：Redis SET NX 预占 + usage_requests 历史校验，冲突自动重试。
    pub async fn generate_request_id(&self) -> String {
        for _ in 0..64 {
            let candidate = rid::generate_candidate();
            let redis_outcome = self.reserve_request_id_redis(&candidate).await;
            if matches!(redis_outcome, Some(false)) {
                continue;
            }
            if redis_outcome.is_none() && !self.remember_local_request_id(&candidate) {
                continue;
            }
            if matches!(self.usage_request_exists(&candidate).await, Some(true)) {
                continue;
            }
            return candidate;
        }
        loop {
            let candidate = rid::generate_candidate();
            let redis_outcome = self.reserve_request_id_redis(&candidate).await;
            if matches!(redis_outcome, Some(false)) {
                continue;
            }
            if redis_outcome.is_none() && !self.remember_local_request_id(&candidate) {
                continue;
            }
            if matches!(self.usage_request_exists(&candidate).await, Some(true)) {
                continue;
            }
            return candidate;
        }
    }

    /// 并发准入：超过 `GATEWAY_MAX_CONCURRENT_REQUESTS` 时排队等待 `GATEWAY_QUEUE_TIMEOUT_MS`，
    /// 等待期间递增 `queue_depth` 并记录真实排队耗时；超时返回 503 `server_busy` + Retry-After。
    pub async fn acquire_admission(&self) -> Result<AdmissionPermit, ApiError> {
        let Some(semaphore) = self.admission.as_ref() else {
            self.metrics.observe_queue(0);
            return Ok(AdmissionPermit::Unlimited);
        };
        match semaphore.clone().try_acquire_owned() {
            Ok(permit) => {
                self.metrics.observe_queue(0);
                Ok(AdmissionPermit::Limited(permit))
            }
            Err(_) => {
                self.metrics.queue_enter();
                let wait_start = Instant::now();
                let acquired = tokio::time::timeout(
                    Duration::from_millis(self.config.queue_timeout_ms),
                    semaphore.clone().acquire_owned(),
                )
                .await;
                self.metrics.queue_leave();
                self.metrics
                    .observe_queue(wait_start.elapsed().as_millis() as u64);
                match acquired {
                    Ok(Ok(permit)) => Ok(AdmissionPermit::Limited(permit)),
                    _ => Err(ApiError::unavailable(
                        "server_busy",
                        "Gateway is busy, please retry later.",
                    )
                    .with_retry_after(1)),
                }
            }
        }
    }

    pub fn apply_snapshot(&self, compiled: CompiledSnapshot) -> Arc<CompiledSnapshot> {
        let compiled = Arc::new(compiled);
        if let Ok(mut guard) = self.snapshot.write() {
            *guard = Some(compiled.clone());
        }
        compiled
    }

    /// 从快照 JSON 校验并替换（测试/内部使用）。
    pub fn apply_payload(
        &self,
        payload: &SnapshotPayload,
    ) -> Result<Arc<CompiledSnapshot>, String> {
        let compiled = compile_snapshot(payload)?;
        Ok(self.apply_snapshot(compiled))
    }

    pub fn current_revisions(&self) -> (i64, i64) {
        match self.snapshot() {
            Some(snapshot) => (snapshot.config_revision, snapshot.fx_revision),
            None => (0, 0),
        }
    }

    /// 拉取一次快照；返回是否替换。失败保持旧快照。
    pub async fn refresh_once(&self) -> Result<bool, SnapshotFetchError> {
        let current = self.snapshot();
        let (since_cfg, since_fx) = match &current {
            Some(snapshot) => (Some(snapshot.config_revision), Some(snapshot.fx_revision)),
            None => (None, None),
        };
        let fetched = fetch_snapshot(&self.http, &self.config, since_cfg, since_fx).await?;
        if let Some(compiled) = fetched {
            let config_revision = compiled.config_revision;
            let fx_revision = compiled.fx_revision;
            let hash = compiled.snapshot_hash.clone();
            self.apply_snapshot(compiled);
            tracing::info!(
                config_revision,
                fx_revision,
                snapshot_hash = %hash,
                "gateway snapshot applied"
            );
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// 后台刷新：`mf-cfg:rev` pub/sub 触发 + 定时轮询兜底。
    pub fn spawn_background_tasks(self: &Arc<Self>) {
        let (tx, _rx) = tokio::sync::watch::channel(0u64);
        let state_refresh = Arc::clone(self);
        let tx_pubsub = tx.clone();
        tokio::spawn(async move {
            loop {
                match state_refresh.redis.subscribe(CFG_REV_CHANNEL).await {
                    Ok(mut pubsub) => {
                        tracing::debug!("subscribed to {CFG_REV_CHANNEL}");
                        while let Some(message) = pubsub.on_message().next().await {
                            let payload = message.get_payload::<String>().unwrap_or_default();
                            tracing::debug!(payload = %payload, "config revision notification");
                            tx_pubsub.send_modify(|version| *version = version.wrapping_add(1));
                        }
                        tracing::warn!("config pubsub connection closed; reconnecting");
                    }
                    Err(err) => {
                        tracing::debug!(error = %err, "redis pubsub unavailable; retrying");
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });

        let state_poll = Arc::clone(self);
        let mut rx = tx.subscribe();
        tokio::spawn(async move {
            let poll_interval = state_poll
                .config
                .snapshot_poll_interval
                .max(Duration::from_millis(100));
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(poll_interval) => {}
                    _ = rx.changed() => {}
                }
                match state_poll.refresh_once().await {
                    Ok(true) => {}
                    Ok(false) => {}
                    Err(err) => {
                        tracing::warn!(error = %err, "snapshot refresh failed; keeping previous snapshot");
                    }
                }
            }
        });

        let state_heartbeat = Arc::clone(self);
        tokio::spawn(async move {
            let interval = state_heartbeat
                .config
                .heartbeat_interval
                .max(Duration::from_millis(200));
            loop {
                tokio::time::sleep(interval).await;
                state_heartbeat.send_heartbeat_once().await;
            }
        });
    }

    pub async fn send_heartbeat_once(&self) {
        let (config_revision, fx_revision) = self.current_revisions();
        let body = HeartbeatBody {
            node_id: self.config.node_id.clone(),
            config_revision,
            fx_revision,
            started_at: self.started_at.to_rfc3339(),
        };
        if let Err(err) = send_heartbeat(&self.http, &self.config, &body).await {
            tracing::debug!(error = %err, "gateway heartbeat failed (ignored)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn state_with_limits(max_concurrent: usize, queue_timeout_ms: u64) -> Arc<AppState> {
        let mut config = GatewayConfig::for_tests("redis://127.0.0.1:1/0".to_owned(), [7u8; 32]);
        config.max_concurrent_requests = max_concurrent;
        config.queue_timeout_ms = queue_timeout_ms;
        // AppState::new 不实际连接 Redis（无 DATABASE_URL），可直接构造。
        AppState::new(config).await.expect("state")
    }

    #[tokio::test]
    async fn admission_rejects_with_server_busy_after_queue_timeout() {
        let state = state_with_limits(1, 30).await;
        let first = state.acquire_admission().await.expect("first permit");
        assert!(matches!(first, AdmissionPermit::Limited(_)));
        let error = state
            .acquire_admission()
            .await
            .err()
            .expect("second request rejected");
        assert_eq!(error.status.as_u16(), 503);
        assert_eq!(error.code, "server_busy");
        assert_eq!(error.retry_after, Some(1));
        assert_eq!(state.metrics.current_queue_depth(), 0);
        drop(first);
    }

    #[tokio::test]
    async fn admission_waits_for_release_and_zero_is_unlimited() {
        let state = state_with_limits(1, 500).await;
        let first = state.acquire_admission().await.expect("first permit");
        let state_clone = Arc::clone(&state);
        let waiter = tokio::spawn(async move { state_clone.acquire_admission().await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(state.metrics.current_queue_depth(), 1);
        drop(first);
        let second = waiter.await.expect("join").expect("acquired after release");
        assert!(matches!(second, AdmissionPermit::Limited(_)));
        assert_eq!(state.metrics.current_queue_depth(), 0);

        let unlimited = state_with_limits(0, 10).await;
        let permits: Vec<_> = (0..8).map(|_| unlimited.acquire_admission()).collect();
        for permit in permits {
            assert!(matches!(
                permit.await.expect("unlimited admission"),
                AdmissionPermit::Unlimited
            ));
        }
    }
}
