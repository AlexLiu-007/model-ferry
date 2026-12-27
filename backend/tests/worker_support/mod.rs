#![allow(dead_code)]

//! REQ-038 worker 集成测试共享夹具：隔离 PG（1..43 迁移）、隔离 Redis db（串行租约 + 清理）、
//! 租户/钱包/账本/设置种子辅助。

pub mod gateway_lua;

use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::str::FromStr;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::{Mutex, OwnedMutexGuard};
use uuid::Uuid;

pub fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

pub fn test_redis_url() -> String {
    std::env::var("MF_TEST_REDIS_URL")
        .or_else(|_| std::env::var("REDIS_URL"))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "redis://127.0.0.1:6380/0".to_owned())
}

fn redis_url_with_db(base_url: &str, db: u32) -> String {
    let mut url = reqwest::Url::parse(base_url).expect("parse redis url");
    url.set_path(&format!("/{db}"));
    url.to_string()
}

fn base_redis_db(base_url: &str) -> u32 {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|url| url.path().trim_start_matches('/').parse::<u32>().ok())
        .unwrap_or(0)
}

pub struct PgFixture {
    pub pool: PgPool,
    pub maintenance: String,
    pub db_name: String,
}

impl PgFixture {
    pub async fn cleanup(self) {
        self.pool.close().await;
        if let Ok(admin) = PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.maintenance)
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

pub async fn setup_pg(label: &str) -> Option<PgFixture> {
    let maintenance = maintenance_url()?;
    let db_name = format!("mf_req038_{label}_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&maintenance)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(&maintenance)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    mf_store::run_migrations(&pool)
        .await
        .expect("run embedded migrations");
    Some(PgFixture {
        pool,
        maintenance,
        db_name,
    })
}

static REDIS_LOCK: LazyLock<Arc<Mutex<()>>> = LazyLock::new(|| Arc::new(Mutex::new(())));

pub struct RedisLease {
    pub client: redis::Client,
    pub url: String,
    guard: Option<OwnedMutexGuard<()>>,
}

impl RedisLease {
    pub fn client(&self) -> &redis::Client {
        &self.client
    }

    pub async fn cleanup(mut self) {
        if let Ok(mut conn) = self.client.get_multiplexed_async_connection().await {
            let _: redis::RedisResult<String> = redis::cmd("FLUSHDB").query_async(&mut conn).await;
        }
        self.guard.take();
    }
}

/// 获取独占 Redis 测试 db（固定派生 db 13，避开默认 db0/网关测试 db15），每次租约开始/结束清理。
pub async fn acquire_redis() -> Option<RedisLease> {
    let base_url = test_redis_url();
    let base_db = base_redis_db(&base_url);
    let target_db = if base_db == 13 { 12 } else { 13 };
    let url = redis_url_with_db(&base_url, target_db);
    let client = redis::Client::open(url.as_str()).ok()?;
    // 先探测可达性，不可达则跳过测试，不阻塞锁。
    let reachable = tokio::time::timeout(Duration::from_secs(2), async {
        let Ok(mut conn) = client.get_multiplexed_async_connection().await else {
            return false;
        };
        redis::cmd("PING")
            .query_async::<String>(&mut conn)
            .await
            .is_ok()
    })
    .await
    .unwrap_or(false);
    if !reachable {
        return None;
    }
    let guard = REDIS_LOCK.clone().lock_owned().await;
    let mut conn = client.get_multiplexed_async_connection().await.ok()?;
    let _: String = redis::cmd("FLUSHDB").query_async(&mut conn).await.ok()?;
    Some(RedisLease {
        client,
        url,
        guard: Some(guard),
    })
}

pub struct TenantSeed {
    pub tenant_id: Uuid,
    pub wallet_id: Uuid,
    pub user_id: Uuid,
}

/// 创建租户 + 用户 + 钱包，并写入与 `balance`/`frozen` 一致的种子账本（不变量成立）。
pub async fn seed_tenant(
    pool: &PgPool,
    slug: &str,
    balance: i64,
    frozen: i64,
    credit_limit: i64,
) -> TenantSeed {
    let tenant_id: Uuid =
        sqlx::query_scalar("INSERT INTO tenants (name, slug) VALUES ($1, $2) RETURNING id")
            .bind(format!("Tenant {slug}"))
            .bind(slug)
            .fetch_one(pool)
            .await
            .expect("insert tenant");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(tenant_id)
    .bind(format!("{slug}@example.test"))
    .bind(format!("User {slug}"))
    .fetch_one(pool)
    .await
    .expect("insert user");
    let wallet_id: Uuid = sqlx::query_scalar(
        "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit, version, currency) \
         VALUES ($1, $2, $3, $4, 0, 'CNY') RETURNING id",
    )
    .bind(tenant_id)
    .bind(balance)
    .bind(frozen)
    .bind(credit_limit)
    .fetch_one(pool)
    .await
    .expect("insert wallet");
    if balance != 0 {
        sqlx::query(
            "INSERT INTO quota_ledger (idempotency_key, tenant_id, wallet_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note) \
             VALUES ($1, $2, $3, 'topup', $4, $4, 0, 0, $5, 'system', 'test-seed', 'seed topup')",
        )
        .bind(format!("seed:{slug}:topup"))
        .bind(tenant_id)
        .bind(wallet_id)
        .bind(balance)
        .bind(format!("seed-{slug}"))
        .execute(pool)
        .await
        .expect("insert seed topup ledger");
    }
    if frozen != 0 {
        sqlx::query(
            "INSERT INTO quota_ledger (idempotency_key, tenant_id, wallet_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note) \
             VALUES ($1, $2, $3, 'reserve', 0, $4, $5, $5, $6, 'system', 'test-seed', 'seed reserve')",
        )
        .bind(format!("seed:{slug}:reserve"))
        .bind(tenant_id)
        .bind(wallet_id)
        .bind(balance)
        .bind(frozen)
        .bind(format!("seed-{slug}"))
        .execute(pool)
        .await
        .expect("insert seed reserve ledger");
    }
    TenantSeed {
        tenant_id,
        wallet_id,
        user_id,
    }
}

pub async fn upsert_setting(pool: &PgPool, key: &str, value: Value) {
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES ($1, $2) \
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await
    .expect("upsert setting");
}

pub async fn wallet_state(pool: &PgPool, wallet_id: Uuid) -> (i64, i64, i64) {
    sqlx::query_as("SELECT balance, frozen, version FROM wallets WHERE id = $1")
        .bind(wallet_id)
        .fetch_one(pool)
        .await
        .expect("wallet state")
}

/// 构造最小可用计费事件（单条 text_input 明细，金额与 charge_cny 一致，upstream 成本 0）。
pub fn sample_event(
    request_id: &str,
    tenant_id: Uuid,
    user_id: Option<Uuid>,
    outcome: &str,
    reserve_mode: &str,
    reserve_amount: i64,
    charge_cny: i64,
) -> Value {
    let success = outcome == "success";
    let trace_id = format!("trace-{request_id}");
    let provider_id = Uuid::new_v4().to_string();
    let channel_id = Uuid::new_v4().to_string();
    let context = serde_json::json!({
        "model": "test-model",
        "upstream_model": "up-model",
        "provider_id": provider_id,
        "provider_code": "prov",
        "provider_name": "Provider One",
        "channel_id": channel_id,
        "channel_name": "channel-a",
        "trace_id": trace_id,
        "upstream_request_id": format!("up-req-{request_id}"),
        "error_class": if success { serde_json::Value::Null } else { serde_json::json!("upstream_unavailable") },
        "http_status": if success { serde_json::json!(200) } else { serde_json::json!(502) },
        "upstream_error": {}
    });
    let lines = if charge_cny > 0 {
        serde_json::json!([{
            "item_code": "text_input",
            "qty_micro": 100,
            "unit": "token",
            "level_key": "default",
            "unit_price_micro": 1000,
            "per_units": 1_000_000,
            "amount_pricing_micro": charge_cny,
            "cost_amount_pricing_micro": 0,
            "time_rule_key": null,
            "time_multiplier_bp": 10000,
            "group_multiplier_bp": 10000,
            "mapping_miss": false,
            "fx_rate_id": null,
            "fx_market_rate": "1.0000000000",
            "fx_effective_rate": "1.0000000000",
            "fx_markup_bp": 0,
            "fx_source": "",
            "fx_fetched_at": null,
            "amount_market_cny_micro": charge_cny,
            "amount_cny_micro": charge_cny,
            "fx_cost_cny_micro": 0,
            "cost_fx_rate": "1.0000000000",
            "cost_amount_cny_micro": 0,
            "context": context.clone(),
            "snapshot": {}
        }])
    } else {
        serde_json::json!([])
    };
    serde_json::json!({
        "schema_version": 1,
        "request_id": request_id,
        "trace_id": trace_id,
        "tenant_id": tenant_id,
        "key_id": Uuid::new_v4().to_string(),
        "key_prefix": "mf-test",
        "key_name": "test-key",
        "user_id": user_id,
        "alias": "test-model",
        "model": "test-model",
        "upstream_model": "up-model",
        "provider_id": provider_id,
        "provider_code": "prov",
        "provider_name": "Provider One",
        "channel_id": channel_id,
        "channel_name": "channel-a",
        "status": outcome,
        "outcome": outcome,
        "error_class": if success { serde_json::Value::Null } else { serde_json::json!("upstream_unavailable") },
        "http_status": if success { serde_json::json!(200) } else { serde_json::json!(502) },
        "upstream_request_id": format!("up-req-{request_id}"),
        "upstream_error": if success { serde_json::json!({}) } else { serde_json::json!({"message": "upstream failed"}) },
        "error": if success { serde_json::Value::Null } else { serde_json::json!({"message": "upstream failed"}) },
        "context": context,
        "requested_at": "2026-12-27T10:00:00Z",
        "completed_at": "2026-12-27T10:00:01Z",
        "stream": false,
        "attempt_count": 0,
        "queue_ms": 0,
        "ttft_ms": null,
        "duration_ms": 10,
        "upstream_duration_ms": 10,
        "output_tps": null,
        "gateway_node": "node-1",
        "inflight_at_start": 0,
        "perf": {},
        "raw_usage": {},
        "usage": {},
        "charge": {
            "alias_name": "test-model",
            "pricing_currency": "CNY",
            "lines": lines,
            "total_pricing_micro": charge_cny,
            "total_market_cny_micro": charge_cny,
            "charge_cny_micro": charge_cny,
            "fx_cost_cny_micro": 0,
            "cost_cny_micro": 0,
            "margin_cny_micro": charge_cny,
            "fx": {
                "market_rate": "1.0000000000",
                "effective_rate": "1.0000000000",
                "markup_bp": 0,
                "rate_id": null,
                "source": "",
                "fetched_at": null
            },
            "flags": {"estimated": false, "incomplete": false, "mapping_miss": false},
            "level_key": "default",
            "mapping_misses": [],
            "warnings": []
        },
        "reserve_amount_micro": reserve_amount,
        "reserve_mode": reserve_mode,
        "overdraft": false,
        "config_revision": 1,
        "fx_revision": 0,
        "snapshot_hash": "hash",
        "entry_protocol": "openai_chat",
        "protocol": "openai_chat",
        "model_version": "v1",
        "version_id": serde_json::Value::Null
    })
}
