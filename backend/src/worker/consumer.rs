//! Redis Stream 消费：consumer group、XREADGROUP 批次消费、XACK、XPENDING/XCLAIM 重试、
//! 超过重试上限/非法事件进入 DLQ。

use crate::worker::config::WorkerConfig;
use crate::worker::event::UsageEvent;
use crate::worker::persist::{persist_event, PersistOutcome};
use crate::worker::redis_util;
use anyhow::{anyhow, Result};
use chrono::Utc;
use redis::aio::MultiplexedConnection;
use redis::Script;
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub const USAGE_STREAM: &str = "mf-usage:stream";
pub const USAGE_DLQ: &str = "mf-usage:dlq";

#[derive(Clone, Debug)]
pub struct ConsumerSettings {
    pub stream: String,
    pub dlq: String,
    pub group: String,
    pub consumer: String,
    pub batch_size: usize,
    pub block_ms: u64,
    pub retry_max: u32,
    pub claim_idle_ms: u64,
}

impl ConsumerSettings {
    pub fn from_config(config: &WorkerConfig) -> Self {
        Self {
            stream: USAGE_STREAM.to_owned(),
            dlq: USAGE_DLQ.to_owned(),
            group: config.group.clone(),
            consumer: config.consumer_name.clone(),
            batch_size: config.batch_size,
            block_ms: config.block_ms,
            retry_max: config.retry_max,
            claim_idle_ms: config.claim_idle_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamEntry {
    pub id: String,
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsumerStats {
    pub processed: u64,
    pub duplicates: u64,
    pub failed: u64,
    pub dead_lettered: u64,
    pub claimed: u64,
    pub acked: u64,
    pub spooled: u64,
    pub replayed: u64,
}

impl ConsumerStats {
    pub fn merge(&mut self, other: ConsumerStats) {
        self.processed += other.processed;
        self.duplicates += other.duplicates;
        self.failed += other.failed;
        self.dead_lettered += other.dead_lettered;
        self.claimed += other.claimed;
        self.acked += other.acked;
        self.spooled += other.spooled;
        self.replayed += other.replayed;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessOutcome {
    Acked,
    Duplicate,
    DeadLettered(String),
    Pending,
}

/// 确保 consumer group 存在（`XGROUP CREATE <stream> <group> $ MKSTREAM`，BUSYGROUP 忽略）。
pub async fn ensure_group(
    conn: &mut MultiplexedConnection,
    stream: &str,
    group: &str,
) -> Result<()> {
    let result: redis::RedisResult<String> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(stream)
        .arg(group)
        .arg("$")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;
    match result {
        Ok(_) => Ok(()),
        Err(err) if err.to_string().contains("BUSYGROUP") => Ok(()),
        Err(err) => Err(anyhow!("XGROUP CREATE {stream} {group}: {err}")),
    }
}

pub async fn read_batch(
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
) -> Result<Vec<StreamEntry>> {
    let reply: redis::Value = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(&settings.group)
        .arg(&settings.consumer)
        .arg("COUNT")
        .arg(settings.batch_size as i64)
        .arg("BLOCK")
        .arg(settings.block_ms as i64)
        .arg("STREAMS")
        .arg(&settings.stream)
        .arg(">")
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XREADGROUP {}: {err}", settings.stream))?;
    Ok(parse_xread_reply(&reply))
}

pub fn parse_xread_reply(value: &redis::Value) -> Vec<StreamEntry> {
    let mut entries = Vec::new();
    for key_row in redis_util::value_as_array(value) {
        let parts = redis_util::value_as_array(key_row);
        if let Some(entries_value) = parts.get(1) {
            entries.extend(parse_entries_list(entries_value));
        }
    }
    entries
}

pub fn parse_entries_list(value: &redis::Value) -> Vec<StreamEntry> {
    redis_util::value_as_array(value)
        .iter()
        .filter_map(parse_entry)
        .collect()
}

fn parse_entry(value: &redis::Value) -> Option<StreamEntry> {
    let parts = redis_util::value_as_array(value);
    let id = parts.first().and_then(redis_util::value_to_string)?;
    let field_values = parts.get(1).map(redis_util::value_as_array).unwrap_or(&[]);
    let mut fields = BTreeMap::new();
    let mut index = 0;
    while index + 1 < field_values.len() {
        if let (Some(key), Some(val)) = (
            redis_util::value_to_string(&field_values[index]),
            redis_util::value_to_string(&field_values[index + 1]),
        ) {
            fields.insert(key, val);
        }
        index += 2;
    }
    Some(StreamEntry { id, fields })
}

pub async fn consume_batch(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    stats: &mut ConsumerStats,
) -> Result<usize> {
    let entries = read_batch(conn, settings).await?;
    let count = entries.len();
    for entry in entries {
        process_entry(pool, conn, settings, entry, stats).await?;
    }
    Ok(count)
}

/// 并发处理一个已读取批次：每条事件独立事务/幂等落库，限制最大并发避免瞬时打满 PG；
/// 所有任务完成后返回，保证优雅停机等待当前批次落库/ACK。
pub async fn process_batch_concurrent(
    pool: &PgPool,
    conn: &MultiplexedConnection,
    settings: &ConsumerSettings,
    entries: Vec<StreamEntry>,
    concurrency: usize,
    stats: &mut ConsumerStats,
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let semaphore = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut set = JoinSet::new();
    for entry in entries {
        let semaphore = Arc::clone(&semaphore);
        let pool = pool.clone();
        let mut task_conn = conn.clone();
        let settings = settings.clone();
        set.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .map_err(|_| anyhow!("worker concurrency semaphore closed"))?;
            let mut local = ConsumerStats::default();
            process_entry(&pool, &mut task_conn, &settings, entry, &mut local)
                .await
                .map(|_| local)
        });
    }
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(local)) => stats.merge(local),
            Ok(Err(err)) => {
                stats.failed += 1;
                tracing::error!(
                    error = %err,
                    error_class = "worker_task",
                    "process usage stream entry failed"
                );
            }
            Err(err) => {
                stats.failed += 1;
                tracing::error!(
                    error = %err,
                    error_class = "worker_task",
                    "usage stream worker task failed"
                );
            }
        }
    }
    Ok(())
}

/// 处理单条 stream 消息：解析 → 幂等落库 → ACK；非法事件/超限进 DLQ；落库失败保留 pending 待重试。
pub async fn process_entry(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    entry: StreamEntry,
    stats: &mut ConsumerStats,
) -> Result<ProcessOutcome> {
    if let Some(schema_version) = entry.fields.get("schema_version") {
        if schema_version.trim() != "1" {
            return dead_letter(
                conn,
                settings,
                &entry,
                &format!("unsupported stream schema_version {schema_version:?}"),
                "invalid",
                false,
                stats,
            )
            .await;
        }
    }
    let Some(payload) = entry.fields.get("payload").cloned() else {
        return dead_letter(
            conn,
            settings,
            &entry,
            "missing payload field",
            "invalid",
            false,
            stats,
        )
        .await;
    };
    if payload.trim().is_empty() {
        return dead_letter(
            conn,
            settings,
            &entry,
            "empty payload field",
            "invalid",
            false,
            stats,
        )
        .await;
    }
    let event = match UsageEvent::parse(&payload) {
        Ok(event) => event,
        Err(err) => {
            return dead_letter(
                conn,
                settings,
                &entry,
                &format!("invalid usage event: {err}"),
                "invalid",
                false,
                stats,
            )
            .await;
        }
    };
    if let Some(field_request_id) = entry.fields.get("request_id") {
        let field_request_id = field_request_id.trim();
        if !field_request_id.is_empty() && field_request_id != event.request_id {
            return dead_letter(
                conn,
                settings,
                &entry,
                &format!(
                    "request_id mismatch between stream field ({field_request_id}) and payload ({})",
                    event.request_id
                ),
                "invalid",
                false,
                stats,
            )
            .await;
        }
    }
    for warning in &event.warnings {
        tracing::warn!(request_id = %event.request_id, "{warning}");
    }
    match persist_event(pool, &event).await {
        Ok(PersistOutcome::Inserted {
            attempts,
            items,
            ledger_rows,
        }) => {
            xack(conn, settings, &entry.id).await?;
            stats.processed += 1;
            stats.acked += 1;
            tracing::info!(
                request_id = %event.request_id,
                stream_id = %entry.id,
                attempts,
                items,
                ledger_rows,
                "usage event persisted"
            );
            Ok(ProcessOutcome::Acked)
        }
        Ok(PersistOutcome::Duplicate) => {
            xack(conn, settings, &entry.id).await?;
            stats.duplicates += 1;
            stats.acked += 1;
            tracing::info!(
                request_id = %event.request_id,
                stream_id = %entry.id,
                "duplicate usage event skipped (already persisted)"
            );
            Ok(ProcessOutcome::Duplicate)
        }
        Err(err) => {
            stats.failed += 1;
            tracing::error!(
                request_id = %event.request_id,
                stream_id = %entry.id,
                error = %err,
                error_class = "persist",
                "persist usage event failed; leaving pending for retry"
            );
            Ok(ProcessOutcome::Pending)
        }
    }
}

async fn dead_letter(
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    entry: &StreamEntry,
    reason: &str,
    error_kind: &str,
    replayable: bool,
    stats: &mut ConsumerStats,
) -> Result<ProcessOutcome> {
    add_dlq(conn, settings, entry, reason, error_kind, replayable).await?;
    xack(conn, settings, &entry.id).await?;
    stats.dead_lettered += 1;
    stats.acked += 1;
    tracing::warn!(
        request_id = entry.fields.get("request_id").map(String::as_str).unwrap_or(""),
        stream_id = %entry.id,
        reason,
        error_class = error_kind,
        "usage stream message moved to DLQ"
    );
    Ok(ProcessOutcome::DeadLettered(reason.to_owned()))
}

async fn add_dlq(
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    entry: &StreamEntry,
    reason: &str,
    error_kind: &str,
    replayable: bool,
) -> Result<()> {
    let mut command = redis::cmd("XADD");
    command.arg(&settings.dlq).arg("*");
    for (key, value) in &entry.fields {
        if key != "replay_count" {
            command.arg(key).arg(value);
        }
    }
    command.arg("replay_count").arg(
        entry
            .fields
            .get("replay_count")
            .map(String::as_str)
            .unwrap_or("0"),
    );
    command.arg("error").arg(reason);
    command.arg("error_kind").arg(error_kind);
    command
        .arg("replayable")
        .arg(if replayable { "1" } else { "0" });
    command.arg("source_stream").arg(&settings.stream);
    command.arg("source_id").arg(&entry.id);
    command.arg("failed_at").arg(Utc::now().to_rfc3339());
    let _: String = command
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XADD {}: {err}", settings.dlq))?;
    Ok(())
}

async fn xack(
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    id: &str,
) -> Result<()> {
    let _: i64 = redis::cmd("XACK")
        .arg(&settings.stream)
        .arg(&settings.group)
        .arg(id)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XACK {} {id}: {err}", settings.stream))?;
    // 已 ACK 的消息不再需要保留在 stream；删除可避免 worker 落后/长期运行时无限增长，
    // 同时保留 pending 与 DLQ 中的未完成/失败事件。
    let delete_result: redis::RedisResult<i64> = redis::cmd("XDEL")
        .arg(&settings.stream)
        .arg(id)
        .query_async(conn)
        .await;
    if let Err(err) = delete_result {
        tracing::warn!(stream_id = %id, error = %err, "XDEL acknowledged usage stream entry failed (best effort)");
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct PendingInfo {
    id: String,
    deliveries: u32,
}

/// 扫描空闲超过 `claim_idle_ms` 的 pending 消息：超重试上限 → DLQ + XACK；
/// 其余 XCLAIM 到当前 consumer 重新处理（失败保持 pending）。
pub async fn retry_pending_once(
    pool: &PgPool,
    conn: &mut MultiplexedConnection,
    settings: &ConsumerSettings,
    stats: &mut ConsumerStats,
) -> Result<usize> {
    let reply: redis::Value = redis::cmd("XPENDING")
        .arg(&settings.stream)
        .arg(&settings.group)
        .arg("IDLE")
        .arg(settings.claim_idle_ms as i64)
        .arg("-")
        .arg("+")
        .arg(settings.batch_size as i64)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XPENDING {}: {err}", settings.stream))?;
    let pending = parse_pending(&reply);
    if pending.is_empty() {
        return Ok(0);
    }

    let mut processed = 0usize;
    let mut claimable: Vec<String> = Vec::new();
    for info in pending {
        if info.deliveries >= settings.retry_max {
            let entry = fetch_entry(conn, &settings.stream, &info.id).await?;
            add_dlq(
                conn,
                settings,
                &entry,
                &format!(
                    "retry limit exceeded (deliveries={}, max={})",
                    info.deliveries, settings.retry_max
                ),
                "retry_exhausted",
                true,
            )
            .await?;
            xack(conn, settings, &info.id).await?;
            stats.dead_lettered += 1;
            stats.acked += 1;
            processed += 1;
            tracing::warn!(
                request_id = entry.fields.get("request_id").map(String::as_str).unwrap_or(""),
                stream_id = %info.id,
                deliveries = info.deliveries,
                retry_max = settings.retry_max,
                error_class = "retry_exhausted",
                "pending usage message exceeded retry limit; moved to DLQ"
            );
        } else {
            claimable.push(info.id);
        }
    }

    if !claimable.is_empty() {
        let mut command = redis::cmd("XCLAIM");
        command
            .arg(&settings.stream)
            .arg(&settings.group)
            .arg(&settings.consumer)
            .arg(settings.claim_idle_ms as i64);
        for id in &claimable {
            command.arg(id);
        }
        let reply: redis::Value = command
            .query_async(conn)
            .await
            .map_err(|err| anyhow!("XCLAIM {}: {err}", settings.stream))?;
        let claimed = parse_entries_list(&reply);
        for entry in claimed {
            stats.claimed += 1;
            process_entry(pool, conn, settings, entry, stats).await?;
            processed += 1;
        }
    }
    Ok(processed)
}

/// DLQ 重投配置：仅自动重投 `replayable=1`（持久化失败耗尽重试的消息），
/// 非法事件/结构错误永久标记 `replayable=0`，不会被循环重投。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaySettings {
    pub batch: usize,
    pub max_attempts: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayReport {
    pub scanned: usize,
    pub replayed: usize,
    pub skipped: usize,
    pub failed: usize,
}

/// DLQ → 主 Stream 原子重投：XADD 主 Stream 与 XDEL DLQ 在同一 Lua 中完成；
/// 崩溃时不会出现“已投递但仍留在 DLQ”或反之；消费侧仍按 request_id 幂等去重。
const REPLAY_LUA: &str = r#"
local fields = {}
for i = 2, #ARGV do
  fields[#fields + 1] = ARGV[i]
end
local new_id = redis.call('XADD', KEYS[1], '*', unpack(fields))
redis.call('XDEL', KEYS[2], ARGV[1])
return new_id
"#;

pub async fn replay_dlq_once(
    conn: &mut MultiplexedConnection,
    stream: &str,
    dlq: &str,
    settings: &ReplaySettings,
) -> Result<ReplayReport> {
    let mut report = ReplayReport::default();
    if settings.batch == 0 {
        return Ok(report);
    }
    let reply: redis::Value = redis::cmd("XRANGE")
        .arg(dlq)
        .arg("-")
        .arg("+")
        .arg("COUNT")
        .arg(settings.batch as i64)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XRANGE {dlq}: {err}"))?;
    for entry in parse_entries_list(&reply) {
        report.scanned += 1;
        let Some(payload) = entry.fields.get("payload").cloned() else {
            report.skipped += 1;
            continue;
        };
        if payload.trim().is_empty() {
            report.skipped += 1;
            continue;
        }
        // 兼容旧 DLQ 无 replayable 字段：仅 retry limit 消息允许重投。
        let replayable = match entry.fields.get("replayable").map(String::as_str) {
            Some("1") => true,
            Some(_) => false,
            None => entry
                .fields
                .get("error")
                .is_some_and(|error| error.contains("retry limit exceeded")),
        };
        if !replayable {
            report.skipped += 1;
            continue;
        }
        let replay_count = entry
            .fields
            .get("replay_count")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        if replay_count >= settings.max_attempts {
            report.skipped += 1;
            tracing::warn!(
                dlq_id = %entry.id,
                request_id = entry.fields.get("request_id").map(String::as_str).unwrap_or(""),
                replay_count,
                max_attempts = settings.max_attempts,
                "DLQ entry reached max replay attempts; keeping in DLQ"
            );
            continue;
        }
        let schema_version = entry
            .fields
            .get("schema_version")
            .map(String::as_str)
            .unwrap_or("1");
        let request_id = entry
            .fields
            .get("request_id")
            .map(String::as_str)
            .unwrap_or("");
        let next_count = replay_count.saturating_add(1);
        let script = Script::new(REPLAY_LUA);
        let mut invocation = script.key(stream);
        invocation
            .key(dlq)
            .arg(&entry.id)
            .arg("schema_version")
            .arg(schema_version);
        if !request_id.is_empty() {
            invocation.arg("request_id").arg(request_id);
        }
        let result: redis::RedisResult<String> = invocation
            .arg("payload")
            .arg(&payload)
            .arg("replay_count")
            .arg(next_count.to_string())
            .invoke_async(conn)
            .await;
        match result {
            Ok(new_id) => {
                report.replayed += 1;
                tracing::info!(
                    dlq_id = %entry.id,
                    stream_id = %new_id,
                    request_id,
                    replay_count = next_count,
                    "DLQ entry replayed into usage stream"
                );
            }
            Err(err) => {
                report.failed += 1;
                tracing::warn!(
                    dlq_id = %entry.id,
                    request_id,
                    error = %err,
                    error_class = "dlq_replay",
                    "DLQ replay failed; keeping entry"
                );
            }
        }
    }
    Ok(report)
}

fn parse_pending(value: &redis::Value) -> Vec<PendingInfo> {
    let mut pending = Vec::new();
    for row in redis_util::value_as_array(value) {
        let parts = redis_util::value_as_array(row);
        if parts.len() < 4 {
            continue;
        }
        let Some(id) = redis_util::value_to_string(&parts[0]) else {
            continue;
        };
        let deliveries = redis_util::value_to_i64(&parts[3]).unwrap_or(0).max(0) as u32;
        pending.push(PendingInfo { id, deliveries });
    }
    pending
}

async fn fetch_entry(
    conn: &mut MultiplexedConnection,
    stream: &str,
    id: &str,
) -> Result<StreamEntry> {
    let reply: redis::Value = redis::cmd("XRANGE")
        .arg(stream)
        .arg(id)
        .arg(id)
        .query_async(conn)
        .await
        .map_err(|err| anyhow!("XRANGE {stream} {id}: {err}"))?;
    Ok(parse_entries_list(&reply)
        .into_iter()
        .next()
        .unwrap_or_else(|| StreamEntry {
            id: id.to_owned(),
            fields: BTreeMap::new(),
        }))
}
