//! REQ-038 worker 消费链路集成测试：consumer group、幂等 ACK、重复事件、多 consumer 不重复、
//! 非法事件/超重试上限进 DLQ、XPENDING/XCLAIM 重试、spool 补投、run_worker 优雅停机。

#![recursion_limit = "256"]

mod worker_support;

use mf_admin::worker::config::WorkerConfig;
use mf_admin::worker::consumer::{
    self, ConsumerSettings, ConsumerStats, ProcessOutcome, USAGE_DLQ, USAGE_STREAM,
};
use mf_admin::worker::redis_util;
use mf_admin::worker::run_worker;
use mf_admin::worker::spool;
use redis::aio::MultiplexedConnection;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;
use worker_support as support;

fn consumer_settings(
    group: &str,
    consumer_name: &str,
    retry_max: u32,
    claim_idle_ms: u64,
) -> ConsumerSettings {
    ConsumerSettings {
        stream: USAGE_STREAM.to_owned(),
        dlq: USAGE_DLQ.to_owned(),
        group: group.to_owned(),
        consumer: consumer_name.to_owned(),
        batch_size: 10,
        block_ms: 20,
        retry_max,
        claim_idle_ms,
    }
}

async fn xadd_event(conn: &mut MultiplexedConnection, payload: &Value, request_id: &str) -> String {
    redis::cmd("XADD")
        .arg(USAGE_STREAM)
        .arg("*")
        .arg("schema_version")
        .arg("1")
        .arg("request_id")
        .arg(request_id)
        .arg("payload")
        .arg(payload.to_string())
        .query_async(conn)
        .await
        .expect("XADD usage stream")
}

async fn xadd_raw(
    conn: &mut MultiplexedConnection,
    schema_version: &str,
    request_id: &str,
    payload: &str,
) -> String {
    redis::cmd("XADD")
        .arg(USAGE_STREAM)
        .arg("*")
        .arg("schema_version")
        .arg(schema_version)
        .arg("request_id")
        .arg(request_id)
        .arg("payload")
        .arg(payload)
        .query_async(conn)
        .await
        .expect("XADD usage stream raw")
}

async fn pending_count(conn: &mut MultiplexedConnection, stream: &str, group: &str) -> i64 {
    let reply: redis::Value = redis::cmd("XPENDING")
        .arg(stream)
        .arg(group)
        .query_async(conn)
        .await
        .expect("XPENDING summary");
    let parts = redis_util::value_as_array(&reply);
    parts
        .first()
        .and_then(redis_util::value_to_i64)
        .unwrap_or(-1)
}

async fn xlen(conn: &mut MultiplexedConnection, key: &str) -> i64 {
    redis::cmd("XLEN")
        .arg(key)
        .query_async(conn)
        .await
        .expect("XLEN")
}

async fn read_entries(conn: &mut MultiplexedConnection, key: &str) -> Vec<consumer::StreamEntry> {
    let mut start = "-".to_owned();
    let mut all = Vec::new();
    loop {
        let reply: redis::Value = redis::cmd("XRANGE")
            .arg(key)
            .arg(&start)
            .arg("+")
            .query_async(conn)
            .await
            .expect("XRANGE");
        let entries = consumer::parse_entries_list(&reply);
        if entries.is_empty() {
            break;
        }
        let last_id = entries.last().map(|entry| entry.id.clone());
        all.extend(entries);
        let Some(last_id) = last_id else { break };
        start = format!("({last_id}");
    }
    all
}

#[tokio::test]
async fn stream_consume_ack_duplicate_multi_consumer_dlq_and_spool() {
    let Some(fixture) = support::setup_pg("consumer_main").await else {
        eprintln!("skipping worker_consumer main test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_consumer main test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let seed = support::seed_tenant(pool, "consumer-main", 1_000_000, 0, 0).await;
    let mut conn = redis_util::connect(redis_lease.client())
        .await
        .expect("redis conn");
    let group = "mf-worker-test";
    consumer::ensure_group(&mut conn, USAGE_STREAM, group)
        .await
        .expect("ensure group");
    // 重复 ensure_group 幂等（BUSYGROUP 忽略）。
    consumer::ensure_group(&mut conn, USAGE_STREAM, group)
        .await
        .expect("ensure group again");

    let settings_a = consumer_settings(group, "consumer-a", 3, 0);
    let settings_b = consumer_settings(group, "consumer-b", 3, 0);
    let mut stats = ConsumerStats::default();

    // 正常消费 + ACK。
    let request_id = "req-consumer-ok";
    let payload = support::sample_event(
        request_id,
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        100_000,
    );
    let stream_id = xadd_event(&mut conn, &payload, request_id).await;
    let entries = consumer::read_batch(&mut conn, &settings_a)
        .await
        .expect("read batch");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, stream_id);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings_a,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process");
    assert_eq!(outcome, ProcessOutcome::Acked);
    assert_eq!(stats.processed, 1);
    assert_eq!(stats.acked, 1);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    let requests: i64 =
        sqlx::query_scalar("SELECT count(*) FROM usage_requests WHERE request_id = $1")
            .bind(request_id)
            .fetch_one(pool)
            .await
            .expect("request count");
    assert_eq!(requests, 1);
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (900_000, 0, 1)
    );

    // 重复事件（另一个 consumer）→ 直接 Duplicate + ACK，不重复写表/钱包。
    xadd_event(&mut conn, &payload, request_id).await;
    let entries = consumer::read_batch(&mut conn, &settings_b)
        .await
        .expect("read duplicate");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings_b,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process duplicate");
    assert_eq!(outcome, ProcessOutcome::Duplicate);
    assert_eq!(stats.duplicates, 1);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM usage_requests WHERE request_id = $1), \
                (SELECT count(*) FROM usage_request_items WHERE request_id = $1), \
                (SELECT count(*) FROM quota_ledger WHERE ref_id = $1)",
    )
    .bind(request_id)
    .fetch_one(pool)
    .await
    .expect("duplicate counts");
    assert_eq!(counts, (1, 1, 1));
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (900_000, 0, 1)
    );

    // 非法事件（非法 JSON）→ DLQ + ACK。
    let bad_id = xadd_raw(&mut conn, "1", "req-bad-json", "not-json").await;
    let entries = consumer::read_batch(&mut conn, &settings_a)
        .await
        .expect("read bad");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings_a,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process bad");
    assert!(matches!(outcome, ProcessOutcome::DeadLettered(_)));
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    assert_eq!(xlen(&mut conn, USAGE_DLQ).await, 1);
    let dlq_entries = read_entries(&mut conn, USAGE_DLQ).await;
    let dlq_fields = &dlq_entries[0].fields;
    assert_eq!(
        dlq_fields.get("request_id").map(String::as_str),
        Some("req-bad-json")
    );
    assert_eq!(
        dlq_fields.get("payload").map(String::as_str),
        Some("not-json")
    );
    assert_eq!(
        dlq_fields.get("source_id").map(String::as_str),
        Some(bad_id.as_str())
    );
    assert!(dlq_fields
        .get("error")
        .is_some_and(|error| error.contains("invalid")));

    // 不支持的 schema_version → DLQ + ACK。
    let bad_schema_payload = support::sample_event(
        "req-bad-schema",
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        10_000,
    );
    xadd_raw(
        &mut conn,
        "2",
        "req-bad-schema",
        &bad_schema_payload.to_string(),
    )
    .await;
    let entries = consumer::read_batch(&mut conn, &settings_a)
        .await
        .expect("read bad schema");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings_a,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process bad schema");
    assert!(matches!(outcome, ProcessOutcome::DeadLettered(_)));
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    assert_eq!(xlen(&mut conn, USAGE_DLQ).await, 2);

    // spool 补投：XADD 成功 → 归档到 done/，再消费落库。
    let spool_dir: PathBuf =
        std::env::temp_dir().join(format!("mf-req038-spool-{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&spool_dir)
        .await
        .expect("create spool dir");
    let spool_request_id = "req-spool-1";
    let spool_event = support::sample_event(
        spool_request_id,
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        50_000,
    );
    let spool_file = spool_dir.join(format!("{spool_request_id}.json"));
    tokio::fs::write(&spool_file, spool_event.to_string())
        .await
        .expect("write spool file");
    let report = spool::scan_spool_once(&mut conn, &spool_dir, USAGE_STREAM)
        .await
        .expect("scan spool");
    assert_eq!(report.scanned, 1);
    assert_eq!(report.ingested, 1);
    assert_eq!(report.invalid, 0);
    assert_eq!(report.failed, 0);
    assert!(!spool_file.exists(), "spool file should be moved/deleted");
    assert!(spool_dir
        .join("done")
        .join(format!("{spool_request_id}.json"))
        .exists());
    let entries = consumer::read_batch(&mut conn, &settings_a)
        .await
        .expect("read spooled");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings_a,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process spooled");
    assert_eq!(outcome, ProcessOutcome::Acked);
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (850_000, 0, 2)
    );
    let _ = tokio::fs::remove_dir_all(&spool_dir).await;

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn pending_retry_xclaim_succeeds_and_exceeding_retry_max_dead_letters() {
    let Some(fixture) = support::setup_pg("consumer_retry").await else {
        eprintln!("skipping worker_consumer retry test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_consumer retry test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let mut conn = redis_util::connect(redis_lease.client())
        .await
        .expect("redis conn");
    let group = "mf-worker-retry";
    consumer::ensure_group(&mut conn, USAGE_STREAM, group)
        .await
        .expect("ensure group");
    let settings = consumer_settings(group, "consumer-a", 2, 0);
    let mut stats = ConsumerStats::default();

    // 首次失败：tenant 尚未创建 → FK 失败 → 保留 pending。
    let tenant_id = Uuid::new_v4();
    let request_id = "req-retry-success";
    let payload = support::sample_event(request_id, tenant_id, None, "success", "soft", 0, 20_000);
    xadd_event(&mut conn, &payload, request_id).await;
    let entries = consumer::read_batch(&mut conn, &settings)
        .await
        .expect("read");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process first failure");
    assert_eq!(outcome, ProcessOutcome::Pending);
    assert_eq!(stats.failed, 1);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 1);

    // 补建租户 + 钱包后，经 XPENDING/XCLAIM 重试成功并 ACK。
    let tenant_slug = format!("retry-{}", tenant_id.simple());
    let wallet_balance = 500_000i64;
    sqlx::query("INSERT INTO tenants (id, name, slug) VALUES ($1, 'Retry', $2)")
        .bind(tenant_id)
        .bind(&tenant_slug)
        .execute(pool)
        .await
        .expect("insert tenant");
    let wallet_id: Uuid = sqlx::query_scalar(
        "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit, version, currency) \
         VALUES ($1, $2, 0, 0, 0, 'CNY') RETURNING id",
    )
    .bind(tenant_id)
    .bind(wallet_balance)
    .fetch_one(pool)
    .await
    .expect("insert wallet");
    let retried = consumer::retry_pending_once(pool, &mut conn, &settings, &mut stats)
        .await
        .expect("retry pending");
    assert!(retried >= 1);
    assert_eq!(stats.claimed, 1);
    assert_eq!(stats.processed, 1);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM usage_requests WHERE request_id = $1)")
            .bind(request_id)
            .fetch_one(pool)
            .await
            .expect("request exists");
    assert!(exists);
    assert_eq!(
        support::wallet_state(pool, wallet_id).await,
        (480_000, 0, 1)
    );

    // 超重试上限：持续失败的 pending 经 XPENDING 达上限后进 DLQ + ACK。
    let missing_tenant = Uuid::new_v4();
    let dead_id = "req-retry-dlq";
    let dead_payload =
        support::sample_event(dead_id, missing_tenant, None, "success", "soft", 0, 10_000);
    let dead_stream_id = xadd_event(&mut conn, &dead_payload, dead_id).await;
    let entries = consumer::read_batch(&mut conn, &settings)
        .await
        .expect("read dead");
    assert_eq!(entries.len(), 1);
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process dead initial");
    assert_eq!(outcome, ProcessOutcome::Pending);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 1);

    // deliveries=1 < retry_max=2 → XCLAIM 重试一次（仍失败，deliveries → 2）。
    let first_retry = consumer::retry_pending_once(pool, &mut conn, &settings, &mut stats)
        .await
        .expect("first retry");
    assert_eq!(first_retry, 1);
    assert_eq!(stats.claimed, 2);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 1);

    // deliveries=2 >= retry_max=2 → XRANGE + DLQ + XACK。
    let second_retry = consumer::retry_pending_once(pool, &mut conn, &settings, &mut stats)
        .await
        .expect("second retry");
    assert_eq!(second_retry, 1);
    assert_eq!(stats.dead_lettered, 1);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    assert_eq!(xlen(&mut conn, USAGE_DLQ).await, 1);
    let dlq = read_entries(&mut conn, USAGE_DLQ).await;
    let fields = &dlq[0].fields;
    assert_eq!(fields.get("request_id").map(String::as_str), Some(dead_id));
    assert_eq!(
        fields.get("source_id").map(String::as_str),
        Some(dead_stream_id.as_str())
    );
    assert!(fields
        .get("error")
        .is_some_and(|error| error.contains("retry limit exceeded")));
    let dead_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM usage_requests WHERE request_id = $1)")
            .bind(dead_id)
            .fetch_one(pool)
            .await
            .expect("dead request exists");
    assert!(!dead_exists);

    // DLQ 重投模式：补建租户/钱包后，将可重投事件原子回注主 Stream 并重新消费。
    let slug = format!("replay-{}", missing_tenant.simple());
    sqlx::query("INSERT INTO tenants (id, name, slug) VALUES ($1, 'Replay', $2)")
        .bind(missing_tenant)
        .bind(&slug)
        .execute(pool)
        .await
        .expect("insert replay tenant");
    let replay_wallet: Uuid = sqlx::query_scalar(
        "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit, version, currency) \
         VALUES ($1, 100000, 0, 0, 0, 'CNY') RETURNING id",
    )
    .bind(missing_tenant)
    .fetch_one(pool)
    .await
    .expect("insert replay wallet");
    let replay = consumer::replay_dlq_once(
        &mut conn,
        USAGE_STREAM,
        USAGE_DLQ,
        &consumer::ReplaySettings {
            batch: 10,
            max_attempts: 2,
        },
    )
    .await
    .expect("replay dlq");
    assert_eq!(replay.scanned, 1);
    assert_eq!(replay.replayed, 1);
    assert_eq!(replay.failed, 0);
    assert_eq!(xlen(&mut conn, USAGE_DLQ).await, 0);
    let entries = consumer::read_batch(&mut conn, &settings)
        .await
        .expect("read replayed");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].fields.get("replay_count").map(String::as_str),
        Some("1")
    );
    let outcome = consumer::process_entry(
        pool,
        &mut conn,
        &settings,
        entries.into_iter().next().unwrap(),
        &mut stats,
    )
    .await
    .expect("process replayed");
    assert_eq!(outcome, ProcessOutcome::Acked);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    let replayed_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM usage_requests WHERE request_id = $1)")
            .bind(dead_id)
            .fetch_one(pool)
            .await
            .expect("replayed request exists");
    assert!(replayed_exists);
    assert_eq!(
        support::wallet_state(pool, replay_wallet).await,
        (90_000, 0, 1)
    );

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

async fn wait_for_requests(pool: &PgPool, request_ids: &[&str]) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM usage_requests WHERE request_id = ANY($1)")
                .bind(
                    request_ids
                        .iter()
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>(),
                )
                .fetch_one(pool)
                .await
                .expect("count requests");
        if count == request_ids.len() as i64 {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn run_worker_consumes_stream_and_spool_then_gracefully_stops() {
    let Some(fixture) = support::setup_pg("runtime").await else {
        eprintln!("skipping worker_consumer runtime test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_consumer runtime test: Redis unreachable");
        return;
    };
    let pool = fixture.pool.clone();
    let seed = support::seed_tenant(&pool, "runtime-main", 1_000_000, 0, 0).await;
    // 空态 FX 设置，避免运行期访问默认外网汇率源。
    support::upsert_setting(&pool, "fx_provider_url", json!("")).await;
    support::upsert_setting(&pool, "fx_manual_rates", json!({})).await;
    support::upsert_setting(&pool, "fx_markup", json!({"default_bp": 200})).await;

    let group = "mf-worker-runtime";
    let mut conn = redis_util::connect(redis_lease.client())
        .await
        .expect("redis conn");
    consumer::ensure_group(&mut conn, USAGE_STREAM, group)
        .await
        .expect("ensure group");
    let stream_request_id = "req-runtime-stream";
    let stream_event = support::sample_event(
        stream_request_id,
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        100_000,
    );
    xadd_event(&mut conn, &stream_event, stream_request_id).await;

    let spool_dir =
        std::env::temp_dir().join(format!("mf-req038-runtime-{}", Uuid::new_v4().simple()));
    tokio::fs::create_dir_all(&spool_dir)
        .await
        .expect("create spool dir");
    let spool_request_id = "req-runtime-spool";
    let spool_event = support::sample_event(
        spool_request_id,
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        50_000,
    );
    tokio::fs::write(
        spool_dir.join(format!("{spool_request_id}.json")),
        spool_event.to_string(),
    )
    .await
    .expect("write spool file");

    let config = WorkerConfig {
        database_url: "postgres://unused/unused".to_owned(),
        redis_url: redis_lease.url.clone(),
        group: group.to_owned(),
        consumer_name: "runtime-consumer".to_owned(),
        batch_size: 10,
        block_ms: 20,
        retry_max: 3,
        reconcile_seconds: 3600,
        fx_check_seconds: 3600,
        fx_http_timeout_seconds: 1,
        spool_dir: Some(spool_dir.clone()),
        claim_idle_ms: 0,
        worker_concurrency: 4,
        dlq_replay_enabled: true,
        dlq_replay_interval_seconds: 1,
        dlq_replay_batch: 50,
        dlq_replay_max_attempts: 3,
        db_max_connections: 10,
        db_acquire_timeout_secs: 5,
        db_idle_timeout_secs: 120,
        db_max_lifetime_secs: 900,
        metrics_addr: "127.0.0.1:0".to_owned(),
        metrics_token: None,
    };
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let worker_pool = pool.clone();
    let handle = tokio::spawn(async move {
        run_worker(worker_pool, config, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });

    let persisted = wait_for_requests(&pool, &[stream_request_id, spool_request_id]).await;
    assert!(
        persisted,
        "worker did not persist both stream and spool events in time"
    );
    shutdown_tx.send(()).expect("send shutdown");
    let summary = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("worker shutdown timeout")
        .expect("worker join")
        .expect("worker result");
    assert_eq!(summary.stats.processed, 2);
    assert_eq!(summary.stats.duplicates, 0);
    assert_eq!(summary.stats.dead_lettered, 0);
    assert!(summary.stats.spooled >= 1);
    assert!(summary.fx_ticks >= 1);
    assert!(summary.reconcile_ticks >= 1);
    assert_eq!(
        support::wallet_state(&pool, seed.wallet_id).await,
        (850_000, 0, 2)
    );
    assert!(spool_dir
        .join("done")
        .join(format!("{spool_request_id}.json"))
        .exists());
    // 空态 FX 未写入任何汇率/revision。
    let fx_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM fx_rates")
        .fetch_one(&pool)
        .await
        .expect("fx rows");
    assert_eq!(fx_rows, 0);
    let fx_rev: i64 = sqlx::query_scalar("SELECT revision FROM fx_state WHERE id = 1")
        .fetch_one(&pool)
        .await
        .expect("fx revision");
    assert_eq!(fx_rev, 0);

    let _ = tokio::fs::remove_dir_all(&spool_dir).await;
    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn default_block_ms_2000_does_not_timeout_empty_stream_or_delayed_event() {
    let Some(fixture) = support::setup_pg("consumer_default_block").await else {
        eprintln!("skipping worker_consumer default block test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_consumer default block test: Redis unreachable");
        return;
    };
    let pool = fixture.pool.clone();
    let seed = support::seed_tenant(&pool, "default-block", 1_000_000, 0, 0).await;
    support::upsert_setting(&pool, "fx_provider_url", json!("")).await;
    support::upsert_setting(&pool, "fx_manual_rates", json!({})).await;
    support::upsert_setting(&pool, "fx_markup", json!({"default_bp": 200})).await;
    let mut conn = redis_util::connect(redis_lease.client())
        .await
        .expect("redis conn");

    // A) 空流 XREADGROUP BLOCK 2000 必须等待约 2s 并返回空，而不是 500ms 客户端超时。
    let empty_group = "mf-worker-empty-block";
    consumer::ensure_group(&mut conn, USAGE_STREAM, empty_group)
        .await
        .expect("ensure empty group");
    let mut empty_settings = consumer_settings(empty_group, "consumer-empty", 3, 0);
    empty_settings.block_ms = 2000;
    let started = tokio::time::Instant::now();
    let entries = consumer::read_batch(&mut conn, &empty_settings)
        .await
        .expect("XREADGROUP BLOCK 2000 on empty stream must not time out");
    let elapsed = started.elapsed();
    assert!(entries.is_empty());
    assert!(
        elapsed >= Duration::from_millis(1_500),
        "expected ~2s BLOCK wait, elapsed={elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "BLOCK 2000 took too long: {elapsed:?}"
    );

    // B) 默认 block_ms=2000 启动 run_worker：空流等待 >600ms 后 worker 仍存活，
    //    再延迟 XADD（>500ms 默认响应超时）事件仍被消费/ACK（pending=0、DLQ=0）。
    let group = "mf-worker-default-block";
    consumer::ensure_group(&mut conn, USAGE_STREAM, group)
        .await
        .expect("ensure worker group");
    let config = WorkerConfig {
        database_url: "postgres://unused/unused".to_owned(),
        redis_url: redis_lease.url.clone(),
        group: group.to_owned(),
        consumer_name: "default-block-consumer".to_owned(),
        batch_size: 10,
        block_ms: 2000,
        retry_max: 3,
        reconcile_seconds: 3600,
        fx_check_seconds: 3600,
        fx_http_timeout_seconds: 1,
        spool_dir: None,
        claim_idle_ms: 0,
        worker_concurrency: 4,
        dlq_replay_enabled: true,
        dlq_replay_interval_seconds: 1,
        dlq_replay_batch: 50,
        dlq_replay_max_attempts: 3,
        db_max_connections: 10,
        db_acquire_timeout_secs: 5,
        db_idle_timeout_secs: 120,
        db_max_lifetime_secs: 900,
        metrics_addr: "127.0.0.1:0".to_owned(),
        metrics_token: None,
    };
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let worker_pool = pool.clone();
    let handle = tokio::spawn(async move {
        run_worker(worker_pool, config, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });

    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert!(
        !handle.is_finished(),
        "worker exited while waiting on empty stream with block_ms=2000"
    );
    let request_id = "req-default-block-2000";
    let event = support::sample_event(
        request_id,
        seed.tenant_id,
        Some(seed.user_id),
        "success",
        "soft",
        0,
        100_000,
    );
    let mut publisher = redis_util::connect(redis_lease.client())
        .await
        .expect("publisher conn");
    xadd_event(&mut publisher, &event, request_id).await;

    assert!(
        wait_for_requests(&pool, &[request_id]).await,
        "delayed event was not persisted with default block_ms=2000 (response timeout regression)"
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        if pending_count(&mut conn, USAGE_STREAM, group).await == 0 {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "delayed event stayed pending instead of being ACKed"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    shutdown_tx.send(()).expect("send shutdown");
    let summary = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("worker shutdown timeout")
        .expect("worker join")
        .expect("worker result");
    assert_eq!(summary.stats.processed, 1);
    assert_eq!(summary.stats.duplicates, 0);
    assert_eq!(summary.stats.failed, 0);
    assert_eq!(summary.stats.dead_lettered, 0);
    assert_eq!(pending_count(&mut conn, USAGE_STREAM, group).await, 0);
    assert_eq!(xlen(&mut conn, USAGE_DLQ).await, 0);
    assert_eq!(
        support::wallet_state(&pool, seed.wallet_id).await,
        (900_000, 0, 1)
    );

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}
