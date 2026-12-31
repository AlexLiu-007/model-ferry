//! REQ-035 迁移集成测试（需要可连接的 PostgreSQL）：设置 `MF_TEST_DATABASE_URL`
//! 指向任意可建库的维护库（如 postgres://postgres:postgres@127.0.0.1:5432/postgres）。
//! 未设置时跳过，不阻塞无数据库环境。

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::path::{Path, PathBuf};
use std::str::FromStr;

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req035_{label}_{}", uuid::Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance_url)
        .await
        .expect("connect maintenance database");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create isolated database");
    admin.close().await;

    let options = PgConnectOptions::from_str(maintenance_url)
        .expect("parse maintenance url")
        .database(&db_name);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("connect isolated database");
    (pool, db_name)
}

async fn drop_isolated_database(maintenance_url: &str, pool: PgPool, db_name: &str) {
    pool.close().await;
    if let Ok(admin) = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance_url)
        .await
    {
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS \"{db_name}\" WITH (FORCE)"
        ))
        .execute(&admin)
        .await;
        admin.close().await;
    }
}

async fn apply_migration_files(connection: &mut PgConnection, from: u32, to: u32) {
    let mut files: Vec<(u32, PathBuf)> = std::fs::read_dir(migrations_dir())
        .expect("read migrations dir")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.ends_with(".sql") {
                return None;
            }
            let version = name.get(..4)?.parse::<u32>().ok()?;
            Some((version, path))
        })
        .filter(|(version, _)| (from..=to).contains(version))
        .collect();
    files.sort_by_key(|(version, _)| *version);
    assert_eq!(
        files.first().map(|(version, _)| *version),
        Some(from),
        "missing start migration"
    );
    assert_eq!(
        files.last().map(|(version, _)| *version),
        Some(to),
        "missing end migration"
    );
    for (version, path) in files {
        let sql = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        sqlx::raw_sql(&sql)
            .execute(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("apply migration {version}: {error}"));
    }
}

#[tokio::test]
async fn migrations_0027_to_0029_backfill_and_migrator_idempotence() {
    let Some(maintenance_url) = maintenance_url() else {
        eprintln!("skipping REQ-035 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };

    // 场景 A：先应用 0001~0026，写入旧「分」数据与旧固定列价格，再应用 0027~0029 断言回填。
    let (pool, db_name) = create_isolated_pool(&maintenance_url, "backfill").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 26).await;
        sqlx::raw_sql(
            r#"
            WITH t AS (
                INSERT INTO tenants (name, slug) VALUES ('Old', 'old') RETURNING id
            ), w AS (
                INSERT INTO wallets (tenant_id, balance, frozen, credit_limit, version, currency)
                SELECT id, 12345, 67, 8900, 0, 'CNY' FROM t RETURNING id, tenant_id
            )
            INSERT INTO quota_ledger (idempotency_key, tenant_id, wallet_id, kind, amount, balance_after, note)
            SELECT 'old-topup', t.id, w.id, 'topup', 12345, 12345, 'old' FROM t, w;

            INSERT INTO users (tenant_id, email, display_name)
            SELECT id, 'old@test.local', 'Old' FROM tenants;

            INSERT INTO recharge_orders (tenant_id, submitted_by, amount, transfer_ref)
            SELECT t.id, u.id, 1000, 'TR-OLD' FROM tenants t JOIN users u ON u.tenant_id = t.id;

            WITH a AS (
                INSERT INTO model_aliases (name) VALUES ('gpt-old') RETURNING id
            )
            INSERT INTO model_prices (alias_id, currency,
                sale_input_per_million, sale_output_per_million, sale_cached_input_per_million,
                sale_cache_write_per_million, sale_reasoning_per_million,
                cost_input_per_million, cost_output_per_million, cost_cached_input_per_million,
                cost_cache_write_per_million, cost_reasoning_per_million, per_request, tiers)
            SELECT id, 'USD', 100, 200, 30, 40, 50, 10, 20, 3, 4, 5, 7, '[]'::jsonb FROM a;
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed old data");
        apply_migration_files(&mut connection, 27, 29).await;

        let wallet: (i64, i64, i64) =
            sqlx::query_as("SELECT balance, frozen, credit_limit FROM wallets")
                .fetch_one(&mut *connection)
                .await
                .expect("wallet row");
        assert_eq!(wallet, (123_450_000, 670_000, 89_000_000));

        let ledger: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT amount, balance_after, frozen_delta, frozen_after FROM quota_ledger",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("ledger row");
        assert_eq!(ledger, (123_450_000, 123_450_000, 0, 0));

        let order_amount: i64 = sqlx::query_scalar("SELECT amount FROM recharge_orders")
            .fetch_one(&mut *connection)
            .await
            .expect("recharge row");
        assert_eq!(order_amount, 10_000_000);

        let billing_count: i64 = sqlx::query_scalar("SELECT count(*) FROM billing_items")
            .fetch_one(&mut *connection)
            .await
            .expect("billing count");
        assert_eq!(billing_count, 18);

        let item_count: i64 = sqlx::query_scalar("SELECT count(*) FROM model_price_items")
            .fetch_one(&mut *connection)
            .await
            .expect("price item count");
        assert_eq!(item_count, 6);

        let input_item: (i64, serde_json::Value, serde_json::Value) = sqlx::query_as(
            "SELECT per_units, prices, cost_prices FROM model_price_items WHERE item_code = 'text_input'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("text_input item");
        assert_eq!(input_item.0, 1_000_000);
        assert_eq!(input_item.1, serde_json::json!({"default": 100}));
        assert_eq!(input_item.2, serde_json::json!({"default": 10}));

        let request_item: (i64, serde_json::Value, serde_json::Value) = sqlx::query_as(
            "SELECT per_units, prices, cost_prices FROM model_price_items WHERE item_code = 'request'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("request item");
        assert_eq!(request_item.0, 1);
        assert_eq!(request_item.1, serde_json::json!({"default": 7}));
        assert_eq!(request_item.2, serde_json::json!({"default": 0}));

        let old_columns: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.columns WHERE table_name = 'model_prices' \
             AND column_name IN ('sale_input_per_million', 'sale_output_per_million', \
                 'sale_cached_input_per_million', 'sale_cache_write_per_million', \
                 'sale_reasoning_per_million', 'cost_input_per_million', 'cost_output_per_million', \
                 'cost_cached_input_per_million', 'cost_cache_write_per_million', \
                 'cost_reasoning_per_million', 'per_request', 'tiers')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("old columns count");
        assert_eq!(old_columns, 0);

        let tier_and_schedule: (serde_json::Value, serde_json::Value) =
            sqlx::query_as("SELECT tier_scheme, schedule FROM model_prices")
                .fetch_one(&mut *connection)
                .await
                .expect("tier/schedule defaults");
        assert_eq!(tier_and_schedule.0, serde_json::json!({"levels": []}));
        assert_eq!(tier_and_schedule.1, serde_json::json!({}));

        // CHECK 允许 reserve/refund（amount=0 且 frozen_delta<>0），拒绝两者都为 0。
        sqlx::query(
            "INSERT INTO quota_ledger (idempotency_key, tenant_id, wallet_id, kind, amount, \
             balance_after, frozen_delta, frozen_after) \
             SELECT 'reserve-1', tenant_id, id, 'reserve', 0, 0, 500, 500 FROM wallets LIMIT 1",
        )
        .execute(&mut *connection)
        .await
        .expect("reserve ledger row accepted");
        let both_zero = sqlx::query(
            "INSERT INTO quota_ledger (idempotency_key, tenant_id, wallet_id, kind, amount, \
             balance_after, frozen_delta, frozen_after) \
             SELECT 'zero-1', tenant_id, id, 'adjust', 0, 0, 0, 0 FROM wallets LIMIT 1",
        )
        .execute(&mut *connection)
        .await;
        assert!(
            both_zero.is_err(),
            "amount=0 and frozen_delta=0 must be rejected"
        );

        // 新配置表触发器写入 config_revisions。
        sqlx::query(
            "INSERT INTO billing_items (code, name, unit, category) \
             VALUES ('trigger_probe', 'Probe', 'token', 'input')",
        )
        .execute(&mut *connection)
        .await
        .expect("insert billing item");
        let revisions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM config_revisions WHERE table_name = 'billing_items'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("billing item revisions");
        assert_eq!(revisions, 1);
    }
    drop_isolated_database(&maintenance_url, pool, &db_name).await;

    // 场景 B：全新库用内嵌迁移器应用全部已嵌入迁移（至最新版本），并重复执行验证版本校验幂等。
    let (pool, db_name) = create_isolated_pool(&maintenance_url, "idempotent").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("apply embedded migrations");
    mf_store::run_migrations(&pool)
        .await
        .expect("re-run embedded migrations is idempotent");
    let billing_count: i64 = sqlx::query_scalar("SELECT count(*) FROM billing_items")
        .fetch_one(&pool)
        .await
        .expect("billing count");
    assert_eq!(billing_count, 19);
    let latest_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("latest migration version");
    assert_eq!(latest_version, 55);
    drop_isolated_database(&maintenance_url, pool, &db_name).await;
}

#[tokio::test]
async fn migration_0048_groups_existing_batches_and_is_idempotent() {
    let Some(maintenance_url) = maintenance_url() else {
        eprintln!("skipping REQ-0048 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance_url, "discount_batch").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 47).await;
        let tenant_id: uuid::Uuid = sqlx::query_scalar(
            "INSERT INTO tenants (name, slug) VALUES ('Batch', 'batch') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("insert tenant");
        let mut alias_ids = Vec::new();
        for index in 0..3 {
            let alias_id: uuid::Uuid = sqlx::query_scalar(
                "INSERT INTO model_aliases (name, owned_by) VALUES ($1, 'Batch') RETURNING id",
            )
            .bind(format!("batch-model-{index}"))
            .fetch_one(&mut *connection)
            .await
            .expect("insert alias");
            alias_ids.push(alias_id);
        }
        for (alias_id, created_at, discount_bp) in [
            (alias_ids[0], "2026-12-28T10:00:00Z", 9000),
            (alias_ids[1], "2026-12-28T10:00:00Z", 9000),
            (alias_ids[2], "2026-12-28T11:00:00Z", 8000),
        ] {
            sqlx::query(
                "INSERT INTO tenant_discounts \
                    (tenant_id, alias_id, discount_bp, status, created_at, updated_at) \
                 VALUES ($1, $2, $3, 'active', $4::timestamptz, $4::timestamptz)",
            )
            .bind(tenant_id)
            .bind(alias_id)
            .bind(discount_bp)
            .bind(created_at)
            .execute(&mut *connection)
            .await
            .expect("insert tenant discount");
        }

        apply_migration_files(&mut connection, 48, 48).await;
        apply_migration_files(&mut connection, 48, 48).await;

        let rows: Vec<(uuid::Uuid, i32)> = sqlx::query_as(
            "SELECT batch_id, discount_bp FROM tenant_discounts \
             WHERE tenant_id = $1 ORDER BY discount_bp",
        )
        .bind(tenant_id)
        .fetch_all(&mut *connection)
        .await
        .expect("read batches");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].0, rows[2].0, "same-timestamp rows share a batch");
        assert_ne!(rows[0].0, rows[1].0, "different timestamps stay separate");

        let comment: Option<String> = sqlx::query_scalar(
            "SELECT col_description('tenant_discounts'::regclass, attnum) \
             FROM pg_attribute \
             WHERE attrelid = 'tenant_discounts'::regclass AND attname = 'batch_id'",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("batch_id comment");
        assert!(comment.is_some_and(|value| !value.is_empty()));
        let index_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_indexes \
             WHERE tablename = 'tenant_discounts' AND indexname = 'tenant_discounts_batch_idx')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("batch index");
        assert!(index_exists);
    }
    drop_isolated_database(&maintenance_url, pool, &db_name).await;
}
