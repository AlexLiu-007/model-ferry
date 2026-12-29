//! REQ-051 后端集成测试：迁移 0038（openai_chat / openai_responses 补齐
//! cache_write_m / cache_write_h 并扣减 text_input 的 cache_write_tokens）。
//! 覆盖 fresh 1..41、upgrade 1..37→38→40、0038/0040 原文重跑×2 幂等、DB 模板与
//! `builtin_templates()` 一致、alias 覆盖行保留。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use mf_admin::modules::usage_mappings::templates::builtin_templates;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use uuid::Uuid;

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
    let db_name = format!("mf_req051_{label}_{}", Uuid::new_v4().simple());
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
        .max_connections(4)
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
    assert_eq!(files.first().map(|(version, _)| *version), Some(from));
    assert_eq!(files.last().map(|(version, _)| *version), Some(to));
    for (version, path) in files {
        let sql = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        sqlx::raw_sql(&sql)
            .execute(&mut *connection)
            .await
            .unwrap_or_else(|error| panic!("apply migration {version}: {error}"));
    }
}

fn migration_0038_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0038_openai_cache_write_mappings.sql"))
        .expect("read 0038")
}

fn migration_0040_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0040_preset_mapping_completeness.sql"))
        .expect("read 0040")
}

fn migration_0046_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0046_bill_reasoning_as_output.sql"))
        .expect("read 0046")
}

fn builtin_map() -> BTreeMap<String, BTreeMap<String, Value>> {
    builtin_templates()
        .into_iter()
        .map(|template| {
            (
                template.protocol_code.to_owned(),
                template
                    .items
                    .into_iter()
                    .map(|item| (item.item_code.to_owned(), item.config))
                    .collect(),
            )
        })
        .collect()
}

async fn db_protocol_map(pool: &PgPool) -> BTreeMap<String, BTreeMap<String, Value>> {
    let rows: Vec<(String, String, Value)> = sqlx::query_as(
        "SELECT protocol_code, item_code, config FROM usage_mappings \
         WHERE protocol_code IS NOT NULL ORDER BY protocol_code, item_code",
    )
    .fetch_all(pool)
    .await
    .expect("protocol rows");
    let mut map: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    for (protocol, item, config) in rows {
        map.entry(protocol).or_default().insert(item, config);
    }
    map
}

fn expected_openai_text_inputs() -> (Value, Value) {
    (
        json!({
            "sources": [
                {"paths": ["usage.prompt_tokens"], "sign": 1},
                {"paths": ["usage.prompt_tokens_details.cached_tokens"], "sign": -1, "optional": true},
                {"paths": ["usage.prompt_tokens_details.image_tokens"], "sign": -1, "optional": true},
                {"paths": ["usage.prompt_tokens_details.audio_tokens"], "sign": -1, "optional": true},
                {"paths": ["usage.prompt_tokens_details.cache_write_tokens"], "sign": -1, "optional": true}
            ]
        }),
        json!({
            "sources": [
                {"paths": ["usage.input_tokens"], "sign": 1},
                {"paths": ["usage.input_tokens_details.cached_tokens"], "sign": -1, "optional": true},
                {"paths": ["usage.input_tokens_details.cache_write_tokens"], "sign": -1, "optional": true},
                {"paths": ["response.tool_usage.image_gen.input_tokens_details.text_tokens"], "sign": 1, "optional": true}
            ]
        }),
    )
}

#[tokio::test]
async fn migration_0038_fresh_1_to_38_matches_builtin_and_idempotent() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-051 fresh migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("apply embedded migrations");
    mf_store::run_migrations(&pool)
        .await
        .expect("re-run embedded migrations");

    let mut versions: Vec<u32> = std::fs::read_dir(migrations_dir())
        .expect("read migrations")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            name.ends_with(".sql")
                .then(|| name.get(..4)?.parse::<u32>().ok())
                .flatten()
        })
        .collect();
    versions.sort_unstable();
    assert_eq!(versions, (1..=52).collect::<Vec<u32>>());
    let latest_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("latest version");
    assert_eq!(latest_version, 52);

    let db = db_protocol_map(&pool).await;
    assert_eq!(db, builtin_map());
    let (chat_text_input, responses_text_input) = expected_openai_text_inputs();
    assert_eq!(db["openai_chat"]["text_input"], chat_text_input);
    assert_eq!(
        db["openai_chat"]["cache_write_m"],
        json!({
            "sources": [{"paths": ["usage.prompt_tokens_details.cache_write_tokens"], "sign": 1}],
            "optional": true
        })
    );
    assert_eq!(
        db["openai_chat"]["cache_write_h"],
        json!({
            "sources": [{"paths": ["usage.prompt_tokens_details.cache_write_tokens_details.ttl_12h_tokens"], "sign": 1}],
            "optional": true
        })
    );
    assert_eq!(db["openai_responses"]["text_input"], responses_text_input);
    assert_eq!(
        db["openai_responses"]["cache_write_m"],
        json!({
            "sources": [{"paths": [
                "usage.input_tokens_details.cache_write_tokens_details.ttl_30m_tokens",
                "usage.input_tokens_details.cache_write_tokens"
            ], "sign": 1}],
            "optional": true
        })
    );
    assert_eq!(
        db["openai_responses"]["cache_write_h"],
        json!({
            "sources": [{"paths": ["usage.input_tokens_details.cache_write_tokens_details.ttl_12h_tokens"], "sign": 1}],
            "optional": true
        })
    );

    // 0040 原文重跑×2 幂等。
    let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
        .fetch_one(&pool)
        .await
        .expect("count before");
    for _ in 0..2 {
        sqlx::raw_sql(&migration_0040_sql())
            .execute(&pool)
            .await
            .expect("re-apply 0040");
    }
    sqlx::raw_sql(&migration_0046_sql())
        .execute(&pool)
        .await
        .expect("re-apply 0046");
    assert_eq!(db_protocol_map(&pool).await, db);
    let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
        .fetch_one(&pool)
        .await
        .expect("count after");
    assert_eq!(count_after, count_before);

    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn migration_0038_upgrade_from_37_preserves_alias_and_idempotent() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-051 upgrade migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 37).await;

        // 升级前：两协议无 cache_write 行，text_input 不含 cache_write_tokens。
        let before = db_protocol_map(&pool).await;
        for protocol in ["openai_chat", "openai_responses"] {
            assert!(!before[protocol].contains_key("cache_write_m"));
            assert!(!before[protocol].contains_key("cache_write_h"));
            assert!(!before[protocol]["text_input"]
                .to_string()
                .contains("cache_write_tokens"));
        }

        // alias 覆盖行必须在迁移后原样保留。
        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req051-alias') RETURNING id",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias");
        sqlx::query(
            "INSERT INTO usage_mappings (alias_id, item_code, config) \
             VALUES ($1, 'text_output', '{\"constant\": 7}'::jsonb)",
        )
        .bind(alias_id)
        .execute(&mut *connection)
        .await
        .expect("alias override");

        sqlx::raw_sql(&migration_0038_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0038");

        let after = db_protocol_map(&pool).await;
        for protocol in ["openai_chat", "openai_responses"] {
            assert!(after[protocol].contains_key("cache_write_m"), "{protocol}");
            assert!(after[protocol].contains_key("cache_write_h"), "{protocol}");
        }
        // 其它 5 个标准协议模板不受 0038 影响。
        for protocol in [
            "anthropic_messages",
            "gemini_generate_content",
            "bedrock_converse",
            "openai_images",
            "openai_audio",
        ] {
            assert_eq!(after[protocol], before[protocol], "{protocol}");
        }
        let alias_row: (String, Value) = sqlx::query_as(
            "SELECT item_code, config FROM usage_mappings WHERE alias_id IS NOT NULL",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias override preserved");
        assert_eq!(
            alias_row,
            ("text_output".to_owned(), json!({"constant": 7}))
        );

        // 0038 原文重跑×2 幂等。
        let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count before rerun");
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0038_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0038");
        }
        assert_eq!(db_protocol_map(&pool).await, after);
        let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count after rerun");
        assert_eq!(count_after, count_before);

        // 继续升级到 0040 + 0046：模板与内置矩阵一致，重跑×2 幂等且 alias 覆盖保留。
        sqlx::raw_sql(&migration_0040_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0040");
        let after_0040 = db_protocol_map(&pool).await;
        let count_0040: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count after 0040");
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0040_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0040");
        }
        assert_eq!(db_protocol_map(&pool).await, after_0040);
        let count_0040_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count after 0040 rerun");
        assert_eq!(count_0040_after, count_0040);

        sqlx::raw_sql(&migration_0046_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0046");
        assert_eq!(db_protocol_map(&pool).await, builtin_map());
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0046_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0046");
        }
        assert_eq!(db_protocol_map(&pool).await, builtin_map());
        let alias_rows: i64 =
            sqlx::query_scalar("SELECT count(*) FROM usage_mappings WHERE alias_id IS NOT NULL")
                .fetch_one(&mut *connection)
                .await
                .expect("alias rows");
        assert_eq!(alias_rows, 1);
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}
