//! `mf-worker` 主循环：stream 消费 + 周期 FX 检查 + 周期对账 + 可选 spool 补投 + 优雅停机。

use crate::worker::config::WorkerConfig;
use crate::worker::consumer::{self, ConsumerSettings, ConsumerStats, ReplaySettings};
use crate::worker::fx::FxRunner;
use crate::worker::metrics::{self, WorkerMetrics};
use crate::worker::reconcile;
use crate::worker::redis_util;
use crate::worker::spool;
use anyhow::{Context, Result};
use redis::aio::MultiplexedConnection;
use sqlx::PgPool;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// 阻塞读取超过 `block_ms + 该宽限` 仍未返回时，判定 Redis 连接已失效并重连。
/// 连接层同时配置 `stream_connection_config` 响应超时，覆盖 XPENDING/XREADGROUP 等所有流命令。
const READ_TIMEOUT_GRACE_MS: u64 = redis_util::STREAM_TIMEOUT_GRACE_MS;

#[derive(Debug, Clone, Default)]
pub struct WorkerRunSummary {
    pub stats: ConsumerStats,
    pub fx_ticks: u64,
    pub reconcile_ticks: u64,
}

/// 启动 `mf-worker`：连接 Redis、确保 consumer group、启动周期任务并消费流；
/// `shutdown` resolve 后完成当前批次并退出（同时停止周期任务）。
pub async fn run_worker<F>(
    pool: PgPool,
    config: WorkerConfig,
    shutdown: F,
) -> Result<WorkerRunSummary>
where
    F: Future<Output = ()> + Send,
{
    let metrics = Arc::new(WorkerMetrics::new());
    run_worker_with_metrics(pool, config, shutdown, metrics).await
}

pub async fn run_worker_with_metrics<F>(
    pool: PgPool,
    config: WorkerConfig,
    shutdown: F,
    metrics: Arc<WorkerMetrics>,
) -> Result<WorkerRunSummary>
where
    F: Future<Output = ()> + Send,
{
    let redis_client =
        redis::Client::open(config.redis_url.as_str()).context("open worker redis client")?;
    let mut conn = redis_util::connect_stream(&redis_client, config.block_ms).await?;
    let settings = ConsumerSettings::from_config(&config);
    consumer::ensure_group(&mut conn, &settings.stream, &settings.group).await?;
    tracing::info!(
        stream = %settings.stream,
        group = %settings.group,
        consumer = %settings.consumer,
        batch_size = settings.batch_size,
        block_ms = settings.block_ms,
        retry_max = settings.retry_max,
        claim_idle_ms = settings.claim_idle_ms,
        concurrency = config.worker_concurrency,
        dlq_replay_enabled = config.dlq_replay_enabled,
        dlq_replay_interval_seconds = config.dlq_replay_interval_seconds,
        dlq_replay_batch = config.dlq_replay_batch,
        dlq_replay_max_attempts = config.dlq_replay_max_attempts,
        fx_check_seconds = config.fx_check_seconds,
        reconcile_seconds = config.reconcile_seconds,
        spool_dir = ?config.spool_dir,
        metrics_addr = %config.metrics_addr,
        "mf-worker started"
    );

    let refresh_handle = metrics::spawn_gauge_refresh(
        Arc::clone(&metrics),
        redis_client.clone(),
        pool.clone(),
        settings.clone(),
        config.spool_dir.clone(),
    );
    let fx_runner = FxRunner::new(config.fx_http_timeout_seconds).map_err(anyhow::Error::msg)?;
    let (cancel_tx, cancel_rx) = watch::channel(false);
    let fx_ticks = Arc::new(AtomicU64::new(0));
    let reconcile_ticks = Arc::new(AtomicU64::new(0));

    let fx_handle = spawn_fx_task(
        pool.clone(),
        redis_client.clone(),
        fx_runner,
        config.fx_check_seconds.max(1),
        cancel_rx.clone(),
        Arc::clone(&fx_ticks),
        Arc::clone(&metrics),
    );
    let reconcile_handle = spawn_reconcile_task(
        pool.clone(),
        redis_client.clone(),
        config.reconcile_seconds.max(1),
        cancel_rx.clone(),
        Arc::clone(&reconcile_ticks),
        Arc::clone(&metrics),
    );

    let replay_settings = ReplaySettings {
        batch: config.dlq_replay_batch,
        max_attempts: config.dlq_replay_max_attempts,
    };
    let replay_interval = Duration::from_secs(config.dlq_replay_interval_seconds.max(1));
    let mut next_replay_at = Instant::now();
    let mut last_summary_at = Instant::now();
    let mut stats = ConsumerStats::default();
    tokio::pin!(shutdown);
    loop {
        if *cancel_rx.borrow() {
            break;
        }
        metrics.record_heartbeat();

        if config.dlq_replay_enabled && Instant::now() >= next_replay_at {
            match consumer::replay_dlq_once(
                &mut conn,
                &settings.stream,
                &settings.dlq,
                &replay_settings,
            )
            .await
            {
                Ok(report) => {
                    metrics.record_dlq_replay(report.replayed, report.failed);
                    if report.replayed > 0 || report.failed > 0 {
                        stats.replayed += report.replayed as u64;
                        tracing::info!(
                            scanned = report.scanned,
                            replayed = report.replayed,
                            skipped = report.skipped,
                            failed = report.failed,
                            "DLQ replay pass completed"
                        );
                    }
                }
                Err(err) => {
                    metrics.record_dlq_replay(0, 1);
                    tracing::warn!(
                        error = %err,
                        error_class = "dlq_replay",
                        "DLQ replay pass failed"
                    );
                }
            }
            next_replay_at = Instant::now() + replay_interval;
        }

        let retry_before = stats.clone();
        if let Err(err) =
            consumer::retry_pending_once(&pool, &mut conn, &settings, &mut stats).await
        {
            tracing::warn!(
                error = %err,
                error_class = "retry_pending",
                "retry pending usage entries failed"
            );
        }
        metrics.record_stats_delta(&retry_before, &stats);

        if let Some(spool_dir) = config.spool_dir.as_ref() {
            match spool::scan_spool_once(&mut conn, spool_dir, &settings.stream).await {
                Ok(report) => {
                    metrics.record_spool_report(report.scanned, report.ingested, report.failed);
                    if report.ingested > 0 {
                        stats.spooled += report.ingested as u64;
                        tracing::info!(
                            scanned = report.scanned,
                            ingested = report.ingested,
                            invalid = report.invalid,
                            failed = report.failed,
                            "spool replay pass completed"
                        );
                    }
                }
                Err(err) => {
                    metrics.record_spool_report(0, 0, 1);
                    tracing::warn!(
                        error = %err,
                        error_class = "spool_scan",
                        "spool scan failed"
                    );
                }
            }
        }

        let read_timeout = Duration::from_millis(
            settings
                .block_ms
                .saturating_add(READ_TIMEOUT_GRACE_MS)
                .max(1_000),
        );
        let read_future = consumer::read_batch(&mut conn, &settings);
        let read_started = Instant::now();
        let read_result = tokio::select! {
            biased;
            _ = &mut shutdown => {
                tracing::info!("mf-worker shutdown requested; stopping before next batch");
                let _ = cancel_tx.send(true);
                break;
            }
            result = tokio::time::timeout(read_timeout, read_future) => result,
        };
        let entries = match read_result {
            Ok(Ok(entries)) => {
                metrics.record_read_success();
                entries
            }
            Ok(Err(err)) => {
                metrics.record_batch(0, read_started.elapsed(), "error");
                tracing::warn!(
                    error = %err,
                    error_class = "read",
                    "XREADGROUP failed; backing off"
                );
                tokio::time::sleep(Duration::from_millis(500)).await;
                reconnect_stream_connection(
                    &redis_client,
                    &settings,
                    &mut conn,
                    &metrics,
                    "read_error",
                )
                .await;
                continue;
            }
            Err(_) => {
                metrics.record_read_timeout();
                metrics.record_batch(0, read_started.elapsed(), "error");
                tracing::warn!(
                    timeout_ms = read_timeout.as_millis() as u64,
                    error_class = "read_timeout",
                    "XREADGROUP timed out; reconnecting redis"
                );
                reconnect_stream_connection(
                    &redis_client,
                    &settings,
                    &mut conn,
                    &metrics,
                    "timeout",
                )
                .await;
                continue;
            }
        };

        // 优雅停机：完成当前批次后再退出；批次内按配置并发落库。
        let entry_count = entries.len();
        if entry_count == 0 {
            metrics.record_batch(0, read_started.elapsed(), "empty");
        }
        let batch_before = stats.clone();
        let batch_started = Instant::now();
        consumer::process_batch_concurrent(
            &pool,
            &conn,
            &settings,
            entries,
            config.worker_concurrency,
            &mut stats,
        )
        .await?;
        metrics.record_stats_delta(&batch_before, &stats);
        if entry_count > 0 {
            metrics.record_batch(entry_count, batch_started.elapsed(), "ok");
        }

        let post_batch_before = stats.clone();
        if let Err(err) =
            consumer::retry_pending_once(&pool, &mut conn, &settings, &mut stats).await
        {
            tracing::warn!(
                error = %err,
                error_class = "retry_pending",
                "retry pending usage entries failed"
            );
        }
        metrics.record_stats_delta(&post_batch_before, &stats);

        if last_summary_at.elapsed() >= Duration::from_secs(60) {
            metrics::log_periodic_summary(&metrics, &stats);
            last_summary_at = Instant::now();
        }
    }

    let _ = cancel_tx.send(true);
    refresh_handle.abort();
    fx_handle.abort();
    reconcile_handle.abort();
    let _ = refresh_handle.await;
    let _ = fx_handle.await;
    let _ = reconcile_handle.await;

    let summary = WorkerRunSummary {
        stats,
        fx_ticks: fx_ticks.load(Ordering::Relaxed),
        reconcile_ticks: reconcile_ticks.load(Ordering::Relaxed),
    };
    tracing::info!(
        processed = summary.stats.processed,
        duplicates = summary.stats.duplicates,
        failed = summary.stats.failed,
        dead_lettered = summary.stats.dead_lettered,
        claimed = summary.stats.claimed,
        spooled = summary.stats.spooled,
        replayed = summary.stats.replayed,
        metrics = %metrics.summary_line(),
        "mf-worker stopped"
    );
    Ok(summary)
}

async fn reconnect_stream_connection(
    redis_client: &redis::Client,
    settings: &ConsumerSettings,
    conn: &mut MultiplexedConnection,
    metrics: &WorkerMetrics,
    reason: &str,
) {
    metrics.record_reconnect(reason);
    match redis_util::connect_stream(redis_client, settings.block_ms).await {
        Ok(reconnected) => {
            *conn = reconnected;
            tracing::info!(reason, "redis connection re-established for usage stream");
            if let Err(group_err) =
                consumer::ensure_group(conn, &settings.stream, &settings.group).await
            {
                tracing::warn!(
                    error = %group_err,
                    error_class = "redis_group",
                    "ensure consumer group after redis reconnect failed"
                );
            }
        }
        Err(connect_err) => {
            tracing::warn!(
                error = %connect_err,
                error_class = "redis_reconnect",
                "redis reconnect failed; will retry"
            );
        }
    }
}

fn spawn_fx_task(
    pool: PgPool,
    redis_client: redis::Client,
    mut runner: FxRunner,
    interval_seconds: u64,
    mut cancel_rx: watch::Receiver<bool>,
    ticks: Arc<AtomicU64>,
    metrics: Arc<WorkerMetrics>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(interval_seconds));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                _ = cancel_rx.changed() => break,
                _ = ticker.tick() => {
                    if *cancel_rx.borrow() {
                        break;
                    }
                    ticks.fetch_add(1, Ordering::Relaxed);
                    match runner.run_once(&pool, &redis_client).await {
                        Ok(outcome) => {
                            metrics.record_fx_success();
                            if outcome.fetched || outcome.recalculated {
                                tracing::info!(
                                    fetched = outcome.fetched,
                                    recalculated = outcome.recalculated,
                                    rows = outcome.rows_written,
                                    revision = ?outcome.revision,
                                    stale = outcome.stale,
                                    "fx check tick applied"
                                );
                            } else {
                                tracing::debug!(
                                    fetch_failed = outcome.fetch_failed,
                                    stale = outcome.stale,
                                    "fx check tick completed without writes"
                                );
                            }
                        }
                        Err(err) => {
                            metrics.record_fx_failure();
                            tracing::warn!(
                                error = %err,
                                error_class = "fx_check",
                                "fx check tick failed"
                            );
                        }
                    }
                }
            }
        }
    })
}

fn spawn_reconcile_task(
    pool: PgPool,
    redis_client: redis::Client,
    interval_seconds: u64,
    mut cancel_rx: watch::Receiver<bool>,
    ticks: Arc<AtomicU64>,
    metrics: Arc<WorkerMetrics>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(interval_seconds));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                _ = cancel_rx.changed() => break,
                _ = ticker.tick() => {
                    if *cancel_rx.borrow() {
                        break;
                    }
                    ticks.fetch_add(1, Ordering::Relaxed);
                    match reconcile::reconcile_once(&pool, &redis_client).await {
                        Ok(report) => {
                            metrics.record_reconcile_success();
                            tracing::info!(
                                wallets_scanned = report.wallets_scanned,
                                redis_repaired = report.redis_repaired,
                                invariant_mismatches = report.invariant_mismatches,
                                orphans_reclaimed = report.orphans_reclaimed,
                                usage_mismatches = report.usage_mismatches,
                                "reconcile tick completed"
                            );
                        }
                        Err(err) => {
                            metrics.record_reconcile_failure();
                            tracing::warn!(
                                error = %err,
                                error_class = "reconcile",
                                "reconcile tick failed"
                            );
                        }
                    }
                }
            }
        }
    })
}
