//! REQ-055 后端测试：
//! 1. 7 标准协议模板补齐项求值（Responses image_gen/web_search/output 计数、Chat/Gemini web_search、
//!    Images output 明细/回退与 text_output、Audio text_output 扣 audio 与 duration optional）；
//! 2. 迁移 0040 fresh 1..40、upgrade 1..39→40、0040 原文重跑×2 幂等、DB 模板与
//!    `builtin_templates()` 完全一致、其它协议行与 alias 覆盖保留。
//!
//! DB 测试需要设置 `MF_TEST_DATABASE_URL`；未设置时跳过。

use mf_admin::modules::usage_mappings::templates::builtin_templates;
use mf_billing::{compile_mapping, eval_micro, UsageDoc};
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use uuid::Uuid;

fn template_items(protocol: &str) -> BTreeMap<String, Value> {
    builtin_templates()
        .into_iter()
        .find(|template| template.protocol_code == protocol)
        .unwrap_or_else(|| panic!("missing template {protocol}"))
        .items
        .into_iter()
        .map(|item| (item.item_code.to_owned(), item.config))
        .collect()
}

fn eval_item(protocol: &str, item_code: &str, doc: &UsageDoc) -> (i64, bool) {
    let items = template_items(protocol);
    let config = items
        .get(item_code)
        .unwrap_or_else(|| panic!("missing {protocol}/{item_code}"));
    let mapping = compile_mapping(config).expect("compile mapping");
    eval_micro(&mapping, doc).expect("eval mapping")
}

fn qty(value: i64) -> i64 {
    value * 1_000_000
}

#[test]
fn responses_image_gen_output_count_and_web_search_evaluate() {
    let usage = json!({
        "input_tokens": 1000,
        "input_tokens_details": {"cached_tokens": 100, "cache_write_tokens": 200},
        "output_tokens": 500,
        "output_tokens_details": {"reasoning_tokens": 100}
    });
    let response = json!({
        "tool_usage": {
            "image_gen": {
                "input_tokens": 300,
                "input_tokens_details": {"image_tokens": 200, "text_tokens": 100},
                "output_tokens": 150,
                "output_tokens_details": {"image_tokens": 120, "text_tokens": 30}
            },
            "web_search": {"num_requests": 3}
        },
        "output": [
            {"type": "image_generation_call"},
            {"type": "message"},
            {"type": "image_generation_call"}
        ]
    });
    let mut doc = UsageDoc::new(usage);
    doc.response = response;

    assert_eq!(
        eval_item("openai_responses", "text_input", &doc),
        (qty(800), false)
    );
    assert_eq!(
        eval_item("openai_responses", "text_output", &doc),
        (qty(530), false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_input_tokens", &doc),
        (qty(200), false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_output_tokens", &doc),
        (qty(120), false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_output_count", &doc),
        (qty(2), false)
    );
    assert_eq!(
        eval_item("openai_responses", "web_search", &doc),
        (qty(3), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_read", &doc),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_m", &doc),
        (qty(200), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_h", &doc),
        (0, false)
    );

    // 无 response 字段时：web_search 回退 usage.server_tool_use；image_gen 项 optional=0。
    let mut fallback = UsageDoc::new(json!({
        "input_tokens": 1000,
        "output_tokens": 500,
        "server_tool_use": {"web_search_requests": 2}
    }));
    assert_eq!(
        eval_item("openai_responses", "web_search", &fallback),
        (qty(2), false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_input_tokens", &fallback),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_output_tokens", &fallback),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_responses", "image_output_count", &fallback),
        (0, false)
    );
    fallback.response = json!({"output": [{"type": "message"}]});
    assert_eq!(
        eval_item("openai_responses", "image_output_count", &fallback),
        (0, false)
    );
}

#[test]
fn chat_and_gemini_web_search_optional_evaluate() {
    // Chat：缺失=0 无 mapping_miss；usage 优先；response.tool_usage 回退。
    let empty = UsageDoc::new(json!({"prompt_tokens": 10, "completion_tokens": 5}));
    assert_eq!(eval_item("openai_chat", "web_search", &empty), (0, false));
    let usage_doc = UsageDoc::new(json!({
        "prompt_tokens": 10,
        "completion_tokens": 5,
        "server_tool_use": {"web_search_requests": 2}
    }));
    assert_eq!(
        eval_item("openai_chat", "web_search", &usage_doc),
        (qty(2), false)
    );
    let mut response_doc = UsageDoc::new(json!({"prompt_tokens": 10, "completion_tokens": 5}));
    response_doc.response = json!({"tool_usage": {"web_search": {"num_requests": 4}}});
    assert_eq!(
        eval_item("openai_chat", "web_search", &response_doc),
        (qty(4), false)
    );

    // Gemini：candidates[0].groundingMetadata.webSearchQueries 数组计数；缺失=0 无 mapping_miss。
    let mut gemini = UsageDoc::new(json!({
        "promptTokenCount": 100,
        "candidatesTokenCount": 50
    }));
    assert_eq!(
        eval_item("gemini_generate_content", "web_search", &gemini),
        (0, false)
    );
    gemini.response = json!({
        "candidates": [
            {"groundingMetadata": {"webSearchQueries": ["a", "b", "c"]}}
        ]
    });
    assert_eq!(
        eval_item("gemini_generate_content", "web_search", &gemini),
        (qty(3), false)
    );
    gemini.response = json!({
        "candidates": [{"groundingMetadata": {"webSearchQueries": []}}]
    });
    assert_eq!(
        eval_item("gemini_generate_content", "web_search", &gemini),
        (0, false)
    );
}

#[test]
fn openai_images_output_details_and_text_output_evaluate() {
    let mut doc = UsageDoc::new(json!({
        "input_tokens": 1000,
        "input_tokens_details": {"image_tokens": 200, "text_tokens": 800},
        "output_tokens": 500,
        "output_tokens_details": {"image_tokens": 400, "text_tokens": 100}
    }));
    doc.response = json!({"data": [{}, {}, {}]});
    assert_eq!(
        eval_item("openai_images", "text_input", &doc),
        (qty(800), false)
    );
    assert_eq!(
        eval_item("openai_images", "image_input_tokens", &doc),
        (qty(200), false)
    );
    assert_eq!(
        eval_item("openai_images", "text_output", &doc),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("openai_images", "image_output_tokens", &doc),
        (qty(400), false)
    );
    assert_eq!(
        eval_item("openai_images", "image_output_count", &doc),
        (qty(3), false)
    );

    // 无 output_tokens_details：image_output_tokens 回退 output_tokens，text_output=0。
    let fallback = UsageDoc::new(json!({
        "input_tokens": 1000,
        "input_tokens_details": {"image_tokens": 200},
        "output_tokens": 500
    }));
    assert_eq!(
        eval_item("openai_images", "image_output_tokens", &fallback),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("openai_images", "text_output", &fallback),
        (0, false)
    );
}

#[test]
fn openai_audio_tokens_and_duration_optional_evaluate() {
    let usage = UsageDoc::new(json!({
        "input_tokens": 175,
        "input_token_details": {"text_tokens": 110, "audio_tokens": 65},
        "output_tokens": 65,
        "output_token_details": {"text_tokens": 35, "audio_tokens": 30}
    }));
    assert_eq!(
        eval_item("openai_audio", "text_input", &usage),
        (qty(110), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_input_tokens", &usage),
        (qty(65), false)
    );
    assert_eq!(
        eval_item("openai_audio", "text_output", &usage),
        (qty(35), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_output_tokens", &usage),
        (qty(30), false)
    );

    // 无 text_tokens：text_input=input_tokens-audio_tokens，text_output=output_tokens-audio_tokens。
    let fallback = UsageDoc::new(json!({
        "input_tokens": 175,
        "input_token_details": {"audio_tokens": 65},
        "output_tokens": 65,
        "output_token_details": {"audio_tokens": 30}
    }));
    assert_eq!(
        eval_item("openai_audio", "text_input", &fallback),
        (qty(110), false)
    );
    assert_eq!(
        eval_item("openai_audio", "text_output", &fallback),
        (qty(35), false)
    );

    // duration 类型：无 token 字段=0 且不记 mapping_miss；audio_input_seconds=seconds。
    let duration = UsageDoc::new(json!({"type": "duration", "seconds": 12}));
    assert_eq!(
        eval_item("openai_audio", "text_input", &duration),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_audio", "text_output", &duration),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_input_seconds", &duration),
        (qty(12), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_input_tokens", &duration),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_output_tokens", &duration),
        (0, false)
    );
}

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

fn migration_0040_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0040_preset_mapping_completeness.sql"))
        .expect("read 0040")
}

fn migration_0046_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0046_bill_reasoning_as_output.sql"))
        .expect("read 0046")
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req055_{label}_{}", Uuid::new_v4().simple());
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

#[tokio::test]
async fn migration_0040_fresh_1_to_40_matches_builtin() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-055 fresh migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "fresh").await;
    mf_store::run_migrations(&pool)
        .await
        .expect("apply embedded migrations");
    mf_store::run_migrations(&pool)
        .await
        .expect("re-run embedded migrations");
    let latest_version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .expect("latest version");
    assert_eq!(latest_version, 47);
    assert_eq!(db_protocol_map(&pool).await, builtin_map());
    let alias_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM usage_mappings WHERE alias_id IS NOT NULL")
            .fetch_one(&pool)
            .await
            .expect("alias rows");
    assert_eq!(alias_rows, 0);
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

#[tokio::test]
async fn migration_0040_upgrade_from_39_preserves_other_rows_and_alias() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-055 upgrade migration test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 39).await;

        let before = db_protocol_map(&pool).await;
        assert!(!before["openai_chat"].contains_key("web_search"));
        assert!(!before["openai_responses"].contains_key("image_input_tokens"));
        assert!(!before["openai_responses"].contains_key("image_output_tokens"));
        assert!(!before["openai_responses"].contains_key("image_output_count"));
        assert!(!before["gemini_generate_content"].contains_key("web_search"));
        assert!(!before["openai_images"].contains_key("text_output"));
        assert!(!before["openai_images"]["image_output_tokens"]
            .to_string()
            .contains("output_tokens_details"));

        // alias 覆盖行必须在迁移后原样保留。
        let alias_id: Uuid = sqlx::query_scalar(
            "INSERT INTO model_aliases (name) VALUES ('req055-alias') RETURNING id",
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

        sqlx::raw_sql(&migration_0040_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0040");

        let after = db_protocol_map(&pool).await;
        for protocol in ["anthropic_messages", "bedrock_converse"] {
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

        // 0040 原文重跑×2 幂等。
        let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count before rerun");
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0040_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0040");
        }
        let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&mut *connection)
            .await
            .expect("count after rerun");
        assert_eq!(count_after, count_before);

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
