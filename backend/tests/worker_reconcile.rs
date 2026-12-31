//! REQ-038 worker 对账集成测试：Redis 热键修复、钱包/账本不变量告警、孤儿预留回收（幂等）、
//! 最近 24h 用量请求与明细金额不一致告警。
//! 需要 PostgreSQL（`MF_TEST_DATABASE_URL`）与 Redis（`MF_TEST_REDIS_URL`/`REDIS_URL`，默认 6380）。

#![recursion_limit = "256"]

mod worker_support;

use chrono::Utc;
use mf_admin::worker::reconcile::{reconcile_once, ReconcileReport};
use mf_admin::worker::redis_util;
use redis::aio::MultiplexedConnection;
use uuid::Uuid;
use worker_support as support;

#[derive(Debug, sqlx::FromRow)]
struct OrphanLedgerRow {
    idempotency_key: String,
    kind: String,
    amount: i64,
    balance_after: i64,
    frozen_delta: i64,
    note: String,
    operator_type: String,
    operator_id: String,
}

async fn set_value(conn: &mut MultiplexedConnection, key: &str, value: i64) {
    let _: String = redis::cmd("SET")
        .arg(key)
        .arg(value)
        .query_async(conn)
        .await
        .expect("redis SET");
}

async fn get_value(conn: &mut MultiplexedConnection, key: &str) -> Option<i64> {
    let raw: Option<String> = redis::cmd("GET")
        .arg(key)
        .query_async(conn)
        .await
        .expect("redis GET");
    raw.and_then(|value| value.trim().parse::<i64>().ok())
}

async fn exists(conn: &mut MultiplexedConnection, key: &str) -> bool {
    let count: i64 = redis::cmd("EXISTS")
        .arg(key)
        .query_async(conn)
        .await
        .expect("redis EXISTS");
    count > 0
}

async fn ttl(conn: &mut MultiplexedConnection, key: &str) -> i64 {
    redis::cmd("TTL")
        .arg(key)
        .query_async(conn)
        .await
        .expect("redis TTL")
}

async fn expire(conn: &mut MultiplexedConnection, key: &str, seconds: i64) {
    let _: i64 = redis::cmd("EXPIRE")
        .arg(key)
        .arg(seconds)
        .query_async(conn)
        .await
        .expect("redis EXPIRE");
}

async fn set_rsv(
    conn: &mut MultiplexedConnection,
    request_id: &str,
    tenant_id: Uuid,
    amount: i64,
    expires_at_ms: i64,
    ttl_seconds: Option<i64>,
) {
    let key = format!("mf-rsv:{request_id}");
    let _: i64 = redis::cmd("HSET")
        .arg(&key)
        .arg("tenant_id")
        .arg(tenant_id.to_string())
        .arg("amount")
        .arg(amount)
        .arg("mode")
        .arg("strict")
        .arg("gen")
        .arg("1")
        .arg("expires_at")
        .arg(expires_at_ms)
        .arg("created_at")
        .arg(expires_at_ms - 900_000)
        .query_async(conn)
        .await
        .expect("HSET rsv");
    match ttl_seconds {
        Some(ttl) => {
            let _: i64 = redis::cmd("EXPIRE")
                .arg(&key)
                .arg(ttl)
                .query_async(conn)
                .await
                .expect("EXPIRE rsv");
        }
        None => {
            let _: i64 = redis::cmd("PERSIST")
                .arg(&key)
                .query_async(conn)
                .await
                .expect("PERSIST rsv");
        }
    }
}

fn assert_no_wallet_invariant_mismatch(report: &ReconcileReport) {
    assert_eq!(
        report.invariant_mismatches, 0,
        "unexpected invariant mismatches: {:?}",
        report.warnings
    );
}

#[tokio::test]
async fn reconcile_repairs_redis_hot_keys_and_reports_invariant_mismatch() {
    let Some(fixture) = support::setup_pg("reconcile_main").await else {
        eprintln!("skipping worker_reconcile main test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_reconcile main test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mut conn = redis_util::connect(redis).await.expect("redis conn");
    let seed = support::seed_tenant(pool, "reconcile-main", 500_000, 100_000, 50_000).await;
    let tenant = seed.tenant_id.to_string();
    let bal_key = format!("mf-bal:{tenant}");
    let frozen_key = format!("mf-frozen:{tenant}");
    let gen_key = format!("mf-gen:{tenant}");

    // 故意制造偏离：bal 错误、frozen 缺失；修复时必须失效旧 mf-gen 并恢复 TTL。
    set_value(&mut conn, &bal_key, 999).await;
    let _: i64 = redis::cmd("DEL")
        .arg(&frozen_key)
        .query_async(&mut conn)
        .await
        .expect("DEL frozen");
    let _: String = redis::cmd("SET")
        .arg(&gen_key)
        .arg("keep-me")
        .query_async(&mut conn)
        .await
        .expect("SET gen");

    let report = reconcile_once(pool, redis).await.expect("reconcile");
    assert!(report.wallets_scanned >= 1);
    assert_eq!(report.redis_repaired, 2, "warnings={:?}", report.warnings);
    assert_eq!(report.redis_skipped, 0, "warnings={:?}", report.warnings);
    assert_no_wallet_invariant_mismatch(&report);
    assert_eq!(report.orphans_reclaimed, 0);
    assert_eq!(report.usage_mismatches, 0);
    let available = 500_000 + 50_000 - 100_000;
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(available));
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(100_000));
    assert!(
        !exists(&mut conn, &gen_key).await,
        "repair must invalidate old mf-gen (keep-me)"
    );
    let bal_ttl = ttl(&mut conn, &bal_key).await;
    let frozen_ttl = ttl(&mut conn, &frozen_key).await;
    assert!(
        bal_ttl > 0 && bal_ttl <= 300,
        "bal ttl must fall back to gateway default 300s, got {bal_ttl}"
    );
    assert!(
        frozen_ttl > 0 && frozen_ttl <= 300,
        "frozen ttl must fall back to gateway default 300s, got {frozen_ttl}"
    );

    // 修复后再次对账：无修复、无不一致；TTL 与旧 gen 失效状态保持。
    let clean = reconcile_once(pool, redis).await.expect("clean reconcile");
    assert_eq!(clean.redis_repaired, 0);
    assert_no_wallet_invariant_mismatch(&clean);
    assert!(!exists(&mut conn, &gen_key).await);
    assert!(ttl(&mut conn, &bal_key).await > 0);
    assert!(ttl(&mut conn, &frozen_key).await > 0);

    // 破坏钱包/账本不变量（PG 为准修 Redis，并告警）；frozen 保留无 TTL 且与 PG 一致，
    // 避免活跃热账本保护；bal 为缺失/无过期热键，可在无在途预留时修复。
    sqlx::query("UPDATE wallets SET balance = 600_000 WHERE id = $1")
        .bind(seed.wallet_id)
        .execute(pool)
        .await
        .expect("break invariant");
    set_value(&mut conn, &frozen_key, 100_000).await;
    set_value(&mut conn, &bal_key, 1).await;
    let _: String = redis::cmd("SET")
        .arg(&gen_key)
        .arg("gen-before-partial-repair")
        .query_async(&mut conn)
        .await
        .expect("SET gen before broken reconcile");
    let broken = reconcile_once(pool, redis).await.expect("broken reconcile");
    assert_eq!(broken.redis_repaired, 1, "warnings={:?}", broken.warnings);
    assert_eq!(broken.redis_skipped, 0, "warnings={:?}", broken.warnings);
    assert!(broken.invariant_mismatches >= 1);
    assert!(
        broken
            .warnings
            .iter()
            .any(|warning| warning.contains("invariant mismatch")),
        "warnings={:?}",
        broken.warnings
    );
    assert_eq!(
        get_value(&mut conn, &bal_key).await,
        Some(600_000 + 50_000 - 100_000)
    );
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(100_000));
    assert!(
        !exists(&mut conn, &gen_key).await,
        "partial repair (only bal mismatch) must also rotate mf-gen"
    );
    let bal_ttl = ttl(&mut conn, &bal_key).await;
    let frozen_ttl = ttl(&mut conn, &frozen_key).await;
    assert!(bal_ttl > 0 && bal_ttl <= 300, "bal ttl={bal_ttl}");
    assert!(
        frozen_ttl > 0 && frozen_ttl <= 300,
        "frozen ttl={frozen_ttl}"
    );

    // 活跃热账本（带 TTL）即使与 PG 不一致也绝不被覆盖，只报告 warning。
    set_value(&mut conn, &bal_key, 1).await;
    expire(&mut conn, &bal_key, 60).await;
    sqlx::query("UPDATE wallets SET balance = 700_000 WHERE id = $1")
        .bind(seed.wallet_id)
        .execute(pool)
        .await
        .expect("update wallet");
    let active = reconcile_once(pool, redis)
        .await
        .expect("active hot key reconcile");
    assert_eq!(active.redis_repaired, 0, "warnings={:?}", active.warnings);
    assert!(active.redis_skipped >= 1);
    assert!(
        active
            .warnings
            .iter()
            .any(|warning| warning.contains("active redis hot key")),
        "warnings={:?}",
        active.warnings
    );
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(1));
    assert!(ttl(&mut conn, &bal_key).await > 0);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn orphan_reservation_reclaimed_idempotently_and_live_rsv_kept() {
    let Some(fixture) = support::setup_pg("reconcile_orphan").await else {
        eprintln!("skipping worker_reconcile orphan test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_reconcile orphan test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mut conn = redis_util::connect(redis).await.expect("redis conn");
    let seed = support::seed_tenant(pool, "reconcile-orphan", 400_000, 300_000, 0).await;
    let tenant = seed.tenant_id.to_string();
    let bal_key = format!("mf-bal:{tenant}");
    let frozen_key = format!("mf-frozen:{tenant}");
    set_value(&mut conn, &bal_key, 100_000).await;
    set_value(&mut conn, &frozen_key, 300_000).await;

    let now_ms = Utc::now().timestamp_millis();
    // 过期（expires_at 已过，TTL 仍在）的孤儿预留。
    set_rsv(
        &mut conn,
        "req-orphan-1",
        seed.tenant_id,
        200_000,
        now_ms - 1_000,
        Some(900),
    )
    .await;
    // 缺少 TTL（PERSIST）的孤儿预留。
    set_rsv(
        &mut conn,
        "req-orphan-ttl",
        seed.tenant_id,
        50_000,
        now_ms + 900_000,
        None,
    )
    .await;
    // 仍在有效期内的预留：不得回收。
    set_rsv(
        &mut conn,
        "req-live",
        seed.tenant_id,
        25_000,
        now_ms + 900_000,
        Some(900),
    )
    .await;

    let report = reconcile_once(pool, redis)
        .await
        .expect("reconcile orphans");
    assert_eq!(
        report.orphans_reclaimed, 2,
        "warnings={:?}",
        report.warnings
    );
    assert_eq!(report.orphan_skips, 0);
    assert_no_wallet_invariant_mismatch(&report);
    assert_eq!(report.usage_mismatches, 0);

    // 钱包与账本：frozen 300k - 200k - 50k = 50k；balance 不变。
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (400_000, 50_000, 2)
    );
    let ledger: Vec<OrphanLedgerRow> = sqlx::query_as(
        "SELECT idempotency_key, kind, amount, balance_after, frozen_delta, note, \
                COALESCE(operator_type, '') AS operator_type, \
                COALESCE(operator_id, '') AS operator_id \
         FROM quota_ledger WHERE ref_id = ANY($1) ORDER BY idempotency_key",
    )
    .bind(vec!["req-orphan-1".to_owned(), "req-orphan-ttl".to_owned()])
    .fetch_all(pool)
    .await
    .expect("orphan ledger rows");
    assert_eq!(ledger.len(), 2);
    assert_eq!(ledger[0].idempotency_key, "usage:req-orphan-1:refund");
    assert_eq!(ledger[0].kind, "refund");
    assert_eq!(ledger[0].amount, 0);
    assert_eq!(ledger[0].balance_after, 400_000);
    assert_eq!(ledger[0].frozen_delta, -200_000);
    assert_eq!(ledger[0].note, "orphan reservation");
    assert_eq!(ledger[0].operator_type, "system");
    assert_eq!(ledger[0].operator_id, "mf-worker");
    assert_eq!(ledger[1].idempotency_key, "usage:req-orphan-ttl:refund");
    assert_eq!(ledger[1].kind, "refund");
    assert_eq!(ledger[1].amount, 0);
    assert_eq!(ledger[1].balance_after, 400_000);
    assert_eq!(ledger[1].frozen_delta, -50_000);
    assert_eq!(ledger[1].note, "orphan reservation");
    let frozen_after_values: Vec<i64> = sqlx::query_scalar(
        "SELECT frozen_after FROM quota_ledger WHERE ref_id = ANY($1) ORDER BY frozen_after",
    )
    .bind(vec!["req-orphan-1".to_owned(), "req-orphan-ttl".to_owned()])
    .fetch_all(pool)
    .await
    .expect("frozen_after values");
    assert_eq!(frozen_after_values.len(), 2);
    assert_eq!(frozen_after_values[0], 50_000);
    assert!(frozen_after_values[1] > 50_000);

    // 不变量：balance == Σ amount、frozen == Σ frozen_delta。
    let (sum_amount, sum_frozen): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount), 0)::bigint, COALESCE(SUM(frozen_delta), 0)::bigint \
         FROM quota_ledger WHERE wallet_id = $1",
    )
    .bind(seed.wallet_id)
    .fetch_one(pool)
    .await
    .expect("ledger sums");
    assert_eq!((sum_amount, sum_frozen), (400_000, 50_000));

    // 仍有在途预留（req-live）时绝不覆盖热账本：孤儿 rsv 删除、DB 已回补冻结额，
    // 但 Redis bal/frozen/gen 保持原值，并报告 warning。
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(100_000));
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(300_000));
    assert!(!exists(&mut conn, "mf-rsv:req-orphan-1").await);
    assert!(!exists(&mut conn, "mf-rsv:req-orphan-ttl").await);
    assert!(exists(&mut conn, "mf-rsv:req-live").await);
    let gen_key = format!("mf-gen:{tenant}");
    assert!(!exists(&mut conn, &gen_key).await);
    assert_eq!(report.redis_repaired, 0, "warnings={:?}", report.warnings);
    assert!(report.redis_skipped >= 2, "warnings={:?}", report.warnings);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("in-flight mf-rsv")),
        "warnings={:?}",
        report.warnings
    );

    // 幂等重复：相同 request_id 的孤儿预留再次出现（已写 refund 账本）→ 跳过钱包变更，仅清理 rsv/修复。
    set_rsv(
        &mut conn,
        "req-orphan-1",
        seed.tenant_id,
        200_000,
        now_ms - 1_000,
        Some(900),
    )
    .await;
    let repeat = reconcile_once(pool, redis).await.expect("repeat reconcile");
    assert_eq!(repeat.orphans_reclaimed, 0);
    assert!(repeat.orphan_skips >= 1);
    assert_no_wallet_invariant_mismatch(&repeat);
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (400_000, 50_000, 2)
    );
    let refund_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM quota_ledger WHERE idempotency_key = 'usage:req-orphan-1:refund'",
    )
    .fetch_one(pool)
    .await
    .expect("refund count");
    assert_eq!(refund_count, 1);
    assert!(!exists(&mut conn, "mf-rsv:req-orphan-1").await);
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(100_000));
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(300_000));

    // 无孤儿时再次运行：无钱包/热账本副作用。
    let final_pass = reconcile_once(pool, redis).await.expect("final reconcile");
    assert_eq!(final_pass.orphans_reclaimed, 0);
    assert_eq!(final_pass.orphan_skips, 0);
    assert_eq!(final_pass.redis_repaired, 0);
    assert_eq!(
        support::wallet_state(pool, seed.wallet_id).await,
        (400_000, 50_000, 2)
    );

    // 在途预留结束后（热键为无过期/缺失态），下次对账按 PG 重建热账本并恢复 TTL。
    let _: i64 = redis::cmd("DEL")
        .arg("mf-rsv:req-live")
        .query_async(&mut conn)
        .await
        .expect("DEL live rsv");
    let recovered = reconcile_once(pool, redis)
        .await
        .expect("recover reconcile");
    assert_eq!(
        recovered.redis_repaired, 2,
        "warnings={:?}",
        recovered.warnings
    );
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(350_000));
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(50_000));
    assert!(ttl(&mut conn, &bal_key).await > 0);
    assert!(ttl(&mut conn, &frozen_key).await > 0);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn usage_request_items_mismatch_detected_within_24h() {
    let Some(fixture) = support::setup_pg("reconcile_usage").await else {
        eprintln!("skipping worker_reconcile usage mismatch test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_reconcile usage mismatch test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let seed = support::seed_tenant(pool, "reconcile-usage", 0, 0, 0).await;
    sqlx::query(
        "INSERT INTO usage_requests (request_id, tenant_id, status, cost_micro, upstream_cost_micro, created_at) \
         VALUES ('req-mismatch', $1, 'success', 123, 456, now()), \
                ('req-ok', $1, 'success', 0, 0, now())",
    )
    .bind(seed.tenant_id)
    .execute(pool)
    .await
    .expect("seed usage requests");

    let report = reconcile_once(pool, redis)
        .await
        .expect("reconcile mismatch");
    assert_eq!(report.usage_mismatches, 1, "warnings={:?}", report.warnings);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("req-mismatch")),
        "warnings={:?}",
        report.warnings
    );
    assert_no_wallet_invariant_mismatch(&report);

    // 补齐明细且金额仍不一致 → 继续告警。
    sqlx::query(
        "INSERT INTO usage_request_items (\
            request_id, tenant_id, item_code, unit, per_units, pricing_currency, \
            amount_cny_micro, cost_amount_cny_micro\
         ) VALUES ('req-mismatch', $1, 'text_input', 'token', 1000000, 'CNY', 100, 400)",
    )
    .bind(seed.tenant_id)
    .execute(pool)
    .await
    .expect("seed item");
    let still = reconcile_once(pool, redis)
        .await
        .expect("reconcile still mismatched");
    assert_eq!(still.usage_mismatches, 1);

    // 修正明细金额 → 不再告警。
    sqlx::query(
        "UPDATE usage_request_items SET amount_cny_micro = 123, cost_amount_cny_micro = 456 \
         WHERE request_id = 'req-mismatch'",
    )
    .execute(pool)
    .await
    .expect("fix item amounts");
    let fixed = reconcile_once(pool, redis).await.expect("reconcile fixed");
    assert_eq!(fixed.usage_mismatches, 0, "warnings={:?}", fixed.warnings);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn repair_rotates_generation_so_inflight_strict_commit_and_refund_match_pg() {
    let Some(fixture) = support::setup_pg("reconcile_bug083").await else {
        eprintln!("skipping worker_reconcile BUG-083 test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_reconcile BUG-083 test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mut conn = redis_util::connect(redis).await.expect("redis conn");

    let seed_commit = support::seed_tenant(pool, "bug083-commit", 1_000_000, 0, 0).await;
    let seed_refund = support::seed_tenant(pool, "bug083-refund", 1_000_000, 0, 0).await;
    let tenant_commit = seed_commit.tenant_id.to_string();
    let tenant_refund = seed_refund.tenant_id.to_string();
    let req_commit = "req-bug083-commit";
    let req_refund = "req-bug083-refund";
    let reserve = 400_000i64;
    let actual = 300_000i64;
    let hot_ttl = 300i64;
    let now_ms = Utc::now().timestamp_millis();

    // 1) gateway strict reserve：initial 1,000,000，R=400,000 → bal 600,000 / frozen 400,000。
    let receipt_commit = support::gateway_lua::gateway_reserve(
        &mut conn,
        &tenant_commit,
        req_commit,
        1_000_000,
        0,
        reserve,
        900,
        hot_ttl,
        now_ms,
    )
    .await;
    let receipt_refund = support::gateway_lua::gateway_reserve(
        &mut conn,
        &tenant_refund,
        req_refund,
        1_000_000,
        0,
        reserve,
        900,
        hot_ttl,
        now_ms,
    )
    .await;
    assert_eq!(receipt_commit, "1");
    assert_eq!(receipt_refund, "1");
    for (tenant, request_id) in [(&tenant_commit, req_commit), (&tenant_refund, req_refund)] {
        let bal_key = format!("mf-bal:{tenant}");
        let frozen_key = format!("mf-frozen:{tenant}");
        let gen_key = format!("mf-gen:{tenant}");
        let rsv_key = format!("mf-rsv:{request_id}");
        assert_eq!(get_value(&mut conn, &bal_key).await, Some(600_000));
        assert_eq!(get_value(&mut conn, &frozen_key).await, Some(400_000));
        assert!(exists(&mut conn, &rsv_key).await);
        let gen_value: String = redis::cmd("GET")
            .arg(&gen_key)
            .query_async(&mut conn)
            .await
            .expect("GET gen");
        assert_eq!(gen_value, "1");
        // 人为设置较短 TTL，验证对账修复保留原 TTL 而非一律回退 300s。
        expire(&mut conn, &bal_key, 123).await;
        expire(&mut conn, &frozen_key, 123).await;
    }

    // 2) worker 对账：reservation 存活期间执行对账，绝不能覆盖活跃热账本；
    //    Redis bal/frozen/gen 保持 gateway reserve 后的状态，并报告 warning。
    let report = reconcile_once(pool, redis)
        .await
        .expect("reconcile after reserve");
    assert_eq!(report.redis_repaired, 0, "warnings={:?}", report.warnings);
    assert!(report.redis_skipped >= 4, "warnings={:?}", report.warnings);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("in-flight mf-rsv")),
        "warnings={:?}",
        report.warnings
    );
    assert_no_wallet_invariant_mismatch(&report);
    assert_eq!(report.orphans_reclaimed, 0);
    for (tenant, request_id) in [(&tenant_commit, req_commit), (&tenant_refund, req_refund)] {
        let bal_key = format!("mf-bal:{tenant}");
        let frozen_key = format!("mf-frozen:{tenant}");
        let gen_key = format!("mf-gen:{tenant}");
        let rsv_key = format!("mf-rsv:{request_id}");
        assert_eq!(get_value(&mut conn, &bal_key).await, Some(600_000));
        assert_eq!(get_value(&mut conn, &frozen_key).await, Some(400_000));
        let gen_value: String = redis::cmd("GET")
            .arg(&gen_key)
            .query_async(&mut conn)
            .await
            .expect("GET gen");
        assert_eq!(gen_value, "1", "mf-gen must not rotate while inflight");
        assert!(ttl(&mut conn, &bal_key).await > 0);
        assert!(ttl(&mut conn, &frozen_key).await > 0);
        assert!(
            exists(&mut conn, &rsv_key).await,
            "unexpired mf-rsv must be kept for settlement/orphan fallback"
        );
    }

    // 3) 重复对账仍跳过（预留仍在），不修改热键/gen。
    let repeat = reconcile_once(pool, redis).await.expect("repeat reconcile");
    assert_eq!(repeat.redis_repaired, 0, "warnings={:?}", repeat.warnings);
    assert!(repeat.redis_skipped >= 4, "warnings={:?}", repeat.warnings);
    assert_no_wallet_invariant_mismatch(&repeat);
    for (tenant, request_id) in [(&tenant_commit, req_commit), (&tenant_refund, req_refund)] {
        let bal_key = format!("mf-bal:{tenant}");
        let frozen_key = format!("mf-frozen:{tenant}");
        let gen_key = format!("mf-gen:{tenant}");
        let rsv_key = format!("mf-rsv:{request_id}");
        assert_eq!(get_value(&mut conn, &bal_key).await, Some(600_000));
        assert_eq!(get_value(&mut conn, &frozen_key).await, Some(400_000));
        let gen_value: String = redis::cmd("GET")
            .arg(&gen_key)
            .query_async(&mut conn)
            .await
            .expect("GET gen");
        assert_eq!(gen_value, "1");
        assert!(exists(&mut conn, &rsv_key).await);
    }

    // 4) 预留按原代际 commit：bal = 600,000 + 400,000 - 300,000 = 700,000；frozen 归零。
    let (bal_after_commit, frozen_after_commit, gen_after_commit) =
        support::gateway_lua::gateway_commit(
            &mut conn,
            &tenant_commit,
            req_commit,
            1_000_000,
            0,
            reserve,
            actual,
            &receipt_commit,
            hot_ttl,
        )
        .await;
    assert_eq!(
        bal_after_commit, 700_000,
        "inflight strict commit must settle to 700,000"
    );
    assert_eq!(frozen_after_commit, 0);
    assert_eq!(gen_after_commit, receipt_commit);
    assert!(!exists(&mut conn, &format!("mf-rsv:{req_commit}")).await);
    assert!(ttl(&mut conn, &format!("mf-bal:{tenant_commit}")).await > 0);
    assert!(ttl(&mut conn, &format!("mf-frozen:{tenant_commit}")).await > 0);

    // 5) 预留按原代际 refund：bal = 600,000 + 400,000 = 1,000,000；frozen 归零。
    let (bal_after_refund, frozen_after_refund, gen_after_refund) =
        support::gateway_lua::gateway_refund(
            &mut conn,
            &tenant_refund,
            req_refund,
            1_000_000,
            0,
            reserve,
            &receipt_refund,
            hot_ttl,
        )
        .await;
    assert_eq!(
        bal_after_refund, 1_000_000,
        "inflight strict refund must settle to 1,000,000"
    );
    assert_eq!(frozen_after_refund, 0);
    assert_eq!(gen_after_refund, receipt_refund);
    assert!(!exists(&mut conn, &format!("mf-rsv:{req_refund}")).await);
    assert!(ttl(&mut conn, &format!("mf-bal:{tenant_refund}")).await > 0);
    assert!(ttl(&mut conn, &format!("mf-frozen:{tenant_refund}")).await > 0);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}

#[tokio::test]
async fn stream_pending_or_lag_blocks_hot_key_repair() {
    let Some(fixture) = support::setup_pg("reconcile_stream").await else {
        eprintln!("skipping worker_reconcile stream test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let Some(redis_lease) = support::acquire_redis().await else {
        fixture.cleanup().await;
        eprintln!("skipping worker_reconcile stream test: Redis unreachable");
        return;
    };
    let pool = &fixture.pool;
    let redis = redis_lease.client();
    let mut conn = redis_util::connect(redis).await.expect("redis conn");
    let seed = support::seed_tenant(pool, "reconcile-stream", 500_000, 0, 0).await;
    let tenant = seed.tenant_id.to_string();
    let bal_key = format!("mf-bal:{tenant}");
    let frozen_key = format!("mf-frozen:{tenant}");

    let stream = "mf-usage:stream";
    let _: String = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(stream)
        .arg("mf-worker")
        .arg("$")
        .arg("MKSTREAM")
        .query_async(&mut conn)
        .await
        .expect("XGROUP CREATE");
    let _: String = redis::cmd("XADD")
        .arg(stream)
        .arg("*")
        .arg("request_id")
        .arg("pending-1")
        .query_async(&mut conn)
        .await
        .expect("XADD pending");

    let blocked = reconcile_once(pool, redis)
        .await
        .expect("reconcile with stream lag");
    assert_eq!(blocked.redis_repaired, 0, "warnings={:?}", blocked.warnings);
    assert!(
        blocked.redis_skipped >= 2,
        "warnings={:?}",
        blocked.warnings
    );
    assert!(
        blocked
            .warnings
            .iter()
            .any(|warning| warning.contains("pending/lag")),
        "warnings={:?}",
        blocked.warnings
    );
    assert_eq!(get_value(&mut conn, &bal_key).await, None);
    assert_eq!(get_value(&mut conn, &frozen_key).await, None);

    let _: i64 = redis::cmd("DEL")
        .arg(stream)
        .query_async(&mut conn)
        .await
        .expect("DEL stream");
    let repaired = reconcile_once(pool, redis)
        .await
        .expect("reconcile after stream drain");
    assert_eq!(
        repaired.redis_repaired, 2,
        "warnings={:?}",
        repaired.warnings
    );
    assert_eq!(get_value(&mut conn, &bal_key).await, Some(500_000));
    assert_eq!(get_value(&mut conn, &frozen_key).await, Some(0));
    assert!(ttl(&mut conn, &bal_key).await > 0);
    assert!(ttl(&mut conn, &frozen_key).await > 0);

    redis_lease.cleanup().await;
    fixture.cleanup().await;
}
