//! REQ-048 后端测试：
//! 1. 7 标准协议模板矩阵求值与 optional 语义（无数据库）；
//! 2. 迁移 0036 fresh/upgrade/重跑幂等、video_output_tokens、vendor 清理与 alias 覆盖保留；
//! 3. AC-009 试算：plain usage 下 openai_chat 无 mapping_miss、数量/金额正确，vendor 协议回退。
//!
//! DB 测试需要设置 `MF_TEST_DATABASE_URL`；未设置时跳过。

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use mf_admin::build_app;
use mf_admin::modules::auth::token::TokenIssuer;
use mf_admin::modules::usage_mappings::templates::builtin_templates;
use mf_admin::state::AppState;
use mf_billing::{compile_mapping, eval_micro, UsageDoc};
use mf_config::Config;
use mf_store::DbPools;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use tower::ServiceExt;
use uuid::Uuid;

const JWT_SECRET: &str = "test-only-jwt-secret-0123456789abcdef";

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

fn eval_item(protocol: &str, item_code: &str, usage: Value) -> (i64, bool) {
    let items = template_items(protocol);
    let config = items
        .get(item_code)
        .unwrap_or_else(|| panic!("missing {protocol}/{item_code}"));
    let mapping = compile_mapping(config).expect("compile mapping");
    let doc = UsageDoc::new(usage);
    eval_micro(&mapping, &doc).expect("eval mapping")
}

fn qty(value: i64) -> i64 {
    value * 1_000_000
}

#[test]
fn standard_template_matrices_evaluate_expected_quantities() {
    // openai_chat：带明细（含 cache_write_tokens）
    let usage = json!({
        "prompt_tokens": 1000,
        "completion_tokens": 500,
        "prompt_tokens_details": {
            "cached_tokens": 100,
            "image_tokens": 50,
            "audio_tokens": 20,
            "cache_write_tokens": 70
        },
        "completion_tokens_details": {"reasoning_tokens": 100, "audio_tokens": 30}
    });
    assert_eq!(
        eval_item("openai_chat", "text_input", usage.clone()),
        (qty(760), false)
    );
    assert_eq!(
        eval_item("openai_chat", "text_output", usage.clone()),
        (qty(470), false)
    );
    assert_eq!(
        eval_item("openai_chat", "image_input_tokens", usage.clone()),
        (qty(50), false)
    );
    assert_eq!(
        eval_item("openai_chat", "audio_input_tokens", usage.clone()),
        (qty(20), false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_read", usage.clone()),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_write_m", usage.clone()),
        (qty(70), false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_write_h", usage.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_chat", "audio_output_tokens", usage.clone()),
        (qty(30), false)
    );
    assert_eq!(eval_item("openai_chat", "request", usage), (qty(1), false));

    // AC-009：plain usage 全部无 mapping_miss，cache_read=0
    let plain = json!({"prompt_tokens": 1000, "completion_tokens": 500});
    assert_eq!(
        eval_item("openai_chat", "text_input", plain.clone()),
        (qty(1000), false)
    );
    assert_eq!(
        eval_item("openai_chat", "text_output", plain.clone()),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_read", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_write_m", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_chat", "cache_write_h", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_chat", "image_input_tokens", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_chat", "audio_output_tokens", plain.clone()),
        (0, false)
    );
    assert_eq!(eval_item("openai_chat", "request", plain), (qty(1), false));

    // openai_responses：带 cache_write 明细（30m/12h）
    let usage = json!({
        "input_tokens": 1000,
        "input_tokens_details": {
            "cached_tokens": 100,
            "cache_write_tokens": 200,
            "cache_write_tokens_details": {"ttl_30m_tokens": 150, "ttl_12h_tokens": 50}
        },
        "output_tokens": 500,
        "output_tokens_details": {"reasoning_tokens": 50},
        "server_tool_use": {"web_search_requests": 2}
    });
    assert_eq!(
        eval_item("openai_responses", "text_input", usage.clone()),
        (qty(700), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_read", usage.clone()),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_m", usage.clone()),
        (qty(150), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_h", usage.clone()),
        (qty(50), false)
    );
    assert_eq!(
        eval_item("openai_responses", "text_output", usage.clone()),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("openai_responses", "web_search", usage.clone()),
        (qty(2), false)
    );
    assert_eq!(
        eval_item("openai_responses", "request", usage),
        (qty(1), false)
    );

    // openai_responses：无 cache_write_tokens_details 时回退 cache_write_tokens 总数
    let no_cache_write_details = json!({
        "input_tokens": 1000,
        "input_tokens_details": {"cached_tokens": 100, "cache_write_tokens": 200},
        "output_tokens": 500
    });
    assert_eq!(
        eval_item(
            "openai_responses",
            "text_input",
            no_cache_write_details.clone()
        ),
        (qty(700), false)
    );
    assert_eq!(
        eval_item(
            "openai_responses",
            "cache_write_m",
            no_cache_write_details.clone()
        ),
        (qty(200), false)
    );
    assert_eq!(
        eval_item(
            "openai_responses",
            "cache_write_h",
            no_cache_write_details.clone()
        ),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_read", no_cache_write_details),
        (qty(100), false)
    );

    // openai_responses：plain usage 无 mapping_miss，cache_write_m/h=0
    let plain = json!({"input_tokens": 1000, "output_tokens": 500});
    assert_eq!(
        eval_item("openai_responses", "text_input", plain.clone()),
        (qty(1000), false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_m", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_write_h", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item("openai_responses", "cache_read", plain),
        (0, false)
    );

    // anthropic_messages
    let usage = json!({
        "input_tokens": 1000,
        "output_tokens": 500,
        "output_tokens_details": {"thinking_tokens": 100},
        "cache_read_input_tokens": 200,
        "cache_creation": {"ephemeral_5m_input_tokens": 30, "ephemeral_1h_input_tokens": 40},
        "server_tool_use": {"web_search_requests": 2}
    });
    assert_eq!(
        eval_item("anthropic_messages", "text_input", usage.clone()),
        (qty(1000), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "text_output", usage.clone()),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "cache_read", usage.clone()),
        (qty(200), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "cache_write_m", usage.clone()),
        (qty(30), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "cache_write_h", usage.clone()),
        (qty(40), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "web_search", usage.clone()),
        (qty(2), false)
    );
    assert_eq!(
        eval_item("anthropic_messages", "request", usage),
        (qty(1), false)
    );

    // gemini_generate_content：带 details 与缓存
    let usage = json!({
        "promptTokenCount": 1000,
        "cachedContentTokenCount": 100,
        "candidatesTokenCount": 500,
        "thoughtsTokenCount": 100,
        "promptTokensDetails": [
            {"modality": "IMAGE", "tokenCount": 50},
            {"modality": "AUDIO", "tokenCount": 20},
            {"modality": "VIDEO", "tokenCount": 10}
        ],
        "cacheTokensDetails": [
            {"modality": "IMAGE", "tokenCount": 5},
            {"modality": "AUDIO", "tokenCount": 2},
            {"modality": "VIDEO", "tokenCount": 1}
        ],
        "candidatesTokensDetails": [
            {"modality": "IMAGE", "tokenCount": 30},
            {"modality": "AUDIO", "tokenCount": 20},
            {"modality": "VIDEO", "tokenCount": 10}
        ]
    });
    assert_eq!(
        eval_item("gemini_generate_content", "text_input", usage.clone()),
        (qty(828), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "image_input_tokens",
            usage.clone()
        ),
        (qty(45), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "audio_input_tokens",
            usage.clone()
        ),
        (qty(18), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "video_input_tokens",
            usage.clone()
        ),
        (qty(9), false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "cache_read", usage.clone()),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "text_output", usage.clone()),
        (qty(540), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "image_output_tokens",
            usage.clone()
        ),
        (qty(30), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "audio_output_tokens",
            usage.clone()
        ),
        (qty(20), false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "video_output_tokens",
            usage.clone()
        ),
        (qty(10), false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "request", usage),
        (qty(1), false)
    );

    // gemini_generate_content：无 details 回退总量且无 miss
    let plain = json!({"promptTokenCount": 1000, "candidatesTokenCount": 500});
    assert_eq!(
        eval_item("gemini_generate_content", "text_input", plain.clone()),
        (qty(1000), false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "text_output", plain.clone()),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "cache_read", plain.clone()),
        (0, false)
    );
    assert_eq!(
        eval_item(
            "gemini_generate_content",
            "image_input_tokens",
            plain.clone()
        ),
        (0, false)
    );
    assert_eq!(
        eval_item("gemini_generate_content", "video_output_tokens", plain),
        (0, false)
    );

    // bedrock_converse
    let usage = json!({
        "inputTokens": 1000,
        "cacheReadInputTokens": 200,
        "cacheWriteInputTokens": 100,
        "outputTokens": 500,
        "cacheDetails": [
            {"ttl": "5m", "inputTokens": 60},
            {"ttl": "1h", "inputTokens": 40}
        ]
    });
    assert_eq!(
        eval_item("bedrock_converse", "text_input", usage.clone()),
        (qty(700), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "text_output", usage.clone()),
        (qty(500), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "cache_read", usage.clone()),
        (qty(200), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "cache_write_m", usage.clone()),
        (qty(60), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "cache_write_h", usage.clone()),
        (qty(40), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "request", usage),
        (qty(1), false)
    );
    let plain = json!({"inputTokens": 1000, "outputTokens": 500});
    assert_eq!(
        eval_item("bedrock_converse", "text_input", plain.clone()),
        (qty(1000), false)
    );
    assert_eq!(
        eval_item("bedrock_converse", "cache_read", plain),
        (0, false)
    );

    // openai_images
    let usage = json!({
        "input_tokens": 600,
        "input_tokens_details": {"image_tokens": 100},
        "output_tokens": 200
    });
    let mut doc = UsageDoc::new(usage);
    doc.response = json!({"data": [{"b64_json": "a"}, {"b64_json": "b"}]});
    let items = template_items("openai_images");
    let compile = |item: &str| compile_mapping(&items[item]).expect("compile");
    assert_eq!(
        eval_micro(&compile("text_input"), &doc).unwrap(),
        (qty(500), false)
    );
    assert_eq!(
        eval_micro(&compile("image_input_tokens"), &doc).unwrap(),
        (qty(100), false)
    );
    assert_eq!(
        eval_micro(&compile("image_output_tokens"), &doc).unwrap(),
        (qty(200), false)
    );
    assert_eq!(
        eval_micro(&compile("image_output_count"), &doc).unwrap(),
        (qty(2), false)
    );
    assert_eq!(
        eval_micro(&compile("request"), &doc).unwrap(),
        (qty(1), false)
    );
    let plain = UsageDoc::new(json!({"input_tokens": 600}));
    assert_eq!(
        eval_micro(&compile("text_input"), &plain).unwrap(),
        (qty(600), false)
    );
    assert_eq!(
        eval_micro(&compile("image_output_count"), &plain).unwrap(),
        (0, false)
    );

    // openai_audio：text_tokens 优先，缺失时 input_tokens - audio_tokens
    let usage = json!({
        "input_token_details": {"text_tokens": 100, "audio_tokens": 50},
        "seconds": 12,
        "output_tokens": 80,
        "output_token_details": {"audio_tokens": 30}
    });
    assert_eq!(
        eval_item("openai_audio", "text_input", usage.clone()),
        (qty(100), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_input_tokens", usage.clone()),
        (qty(50), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_input_seconds", usage.clone()),
        (qty(12), false)
    );
    assert_eq!(
        eval_item("openai_audio", "text_output", usage.clone()),
        (qty(50), false)
    );
    assert_eq!(
        eval_item("openai_audio", "audio_output_tokens", usage.clone()),
        (qty(30), false)
    );
    assert_eq!(eval_item("openai_audio", "request", usage), (qty(1), false));
    let fallback = json!({
        "input_tokens": 200,
        "input_token_details": {"audio_tokens": 50},
        "output_tokens": 80
    });
    assert_eq!(
        eval_item("openai_audio", "text_input", fallback),
        (qty(150), false)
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

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
}

async fn create_isolated_pool(maintenance_url: &str, label: &str) -> (PgPool, String) {
    let db_name = format!("mf_req048_{label}_{}", Uuid::new_v4().simple());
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

fn migration_0036_sql() -> String {
    std::fs::read_to_string(migrations_dir().join("0036_usage_mapping_standard_protocols.sql"))
        .expect("read 0036")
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

async fn assert_video_output_item(pool: &PgPool) {
    let row: (String, String, String, String, String) = sqlx::query_as(
        "SELECT name, unit, category, description, status FROM billing_items \
         WHERE code = 'video_output_tokens'",
    )
    .fetch_one(pool)
    .await
    .expect("video_output_tokens billing item");
    assert_eq!(
        row,
        (
            "视频输出".to_owned(),
            "token".to_owned(),
            "output".to_owned(),
            "多模态视频输出 token".to_owned(),
            "active".to_owned()
        )
    );
}

#[tokio::test]
async fn migration_0036_fresh_upgrade_idempotence_and_alias_preserved() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-048 migration test: MF_TEST_DATABASE_URL not set");
        return;
    };

    // ---------- fresh：1..38 两次幂等 ----------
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
    assert_eq!(latest_version, 54);
    assert_video_output_item(&pool).await;
    assert_eq!(db_protocol_map(&pool).await, builtin_map());
    let alias_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM usage_mappings WHERE alias_id IS NOT NULL")
            .fetch_one(&pool)
            .await
            .expect("alias rows");
    assert_eq!(alias_rows, 0);
    drop_isolated_database(&maintenance, pool, &db_name).await;

    // ---------- upgrade：1..35 + 真实库场景（仅 vendor 模板 + alias 覆盖）→ 0036 ----------
    let (pool, db_name) = create_isolated_pool(&maintenance, "upgrade").await;
    {
        let mut connection = pool.acquire().await.expect("acquire connection");
        apply_migration_files(&mut connection, 1, 35).await;

        // 模拟真实库：7 标准协议模板行缺失，仅余 12 个 vendor 行 + 一条 alias 覆盖。
        sqlx::raw_sql(
            r#"
            DELETE FROM usage_mappings WHERE alias_id IS NULL;
            INSERT INTO model_aliases (name, owned_by) VALUES ('deepseek-flash', '');
            INSERT INTO usage_mappings (alias_id, item_code, config)
                SELECT id, 'text_output', '{"constant": 7}'::jsonb
                FROM model_aliases WHERE name = 'deepseek-flash';
            INSERT INTO usage_mappings (protocol_code, item_code, config) VALUES
                ('deepseek_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}'::jsonb),
                ('deepseek_chat', 'text_output', '"usage.completion_tokens"'::jsonb),
                ('deepseek_chat', 'cache_read', '"usage.prompt_cache_hit_tokens"'::jsonb),
                ('deepseek_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb),
                ('moonshot_chat', 'text_input', '"usage.prompt_tokens"'::jsonb),
                ('moonshot_chat', 'text_output', '"usage.completion_tokens"'::jsonb),
                ('moonshot_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb),
                ('moonshot_chat', 'cache_write_m', '"usage.prompt_tokens_details.cache_write_tokens"'::jsonb),
                ('xai_chat', 'text_input', '"usage.prompt_tokens"'::jsonb),
                ('xai_chat', 'text_output', '"usage.completion_tokens"'::jsonb),
                ('xai_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb),
                ('xai_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb);
            "#,
        )
        .execute(&mut *connection)
        .await
        .expect("seed real-db-like state");

        let vendor_before: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM usage_mappings WHERE alias_id IS NULL AND protocol_code IS NOT NULL",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("vendor rows before");
        assert_eq!(vendor_before, 12);

        sqlx::raw_sql(&migration_0036_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0036");

        let vendor_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM usage_mappings WHERE alias_id IS NULL AND protocol_code NOT IN (\
             'openai_chat','openai_responses','anthropic_messages','gemini_generate_content',\
             'bedrock_converse','openai_images','openai_audio')",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("vendor rows after");
        assert_eq!(vendor_after, 0);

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

        let before = db_protocol_map(&pool).await;
        assert!(!before["openai_chat"].contains_key("cache_write_m"));
        let count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&pool)
            .await
            .expect("count before rerun");

        // 重复执行 0036 两次幂等。
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0036_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0036");
        }
        let after = db_protocol_map(&pool).await;
        assert_eq!(after, before);
        let count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&pool)
            .await
            .expect("count after rerun");
        assert_eq!(count_after, count_before);
        assert_video_output_item(&pool).await;

        // 继续升级到 0038：cache_write 行补齐且重跑两次幂等；再升级 0040 与内置矩阵一致。
        sqlx::raw_sql(&migration_0038_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0038");
        let after_0038 = db_protocol_map(&pool).await;
        assert!(after_0038["openai_chat"].contains_key("cache_write_m"));
        assert!(after_0038["openai_responses"].contains_key("cache_write_h"));
        let count_0038: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&pool)
            .await
            .expect("count after 0038");
        for _ in 0..2 {
            sqlx::raw_sql(&migration_0038_sql())
                .execute(&mut *connection)
                .await
                .expect("re-apply 0038");
        }
        assert_eq!(db_protocol_map(&pool).await, after_0038);
        let count_0038_after: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&pool)
            .await
            .expect("count after 0038 rerun");
        assert_eq!(count_0038_after, count_0038);

        sqlx::raw_sql(&migration_0040_sql())
            .execute(&mut *connection)
            .await
            .expect("apply 0040");
        let after_0040 = db_protocol_map(&pool).await;
        let count_0040: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_mappings")
            .fetch_one(&pool)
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
            .fetch_one(&pool)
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
        let alias_row_after: (String, Value) = sqlx::query_as(
            "SELECT item_code, config FROM usage_mappings WHERE alias_id IS NOT NULL",
        )
        .fetch_one(&mut *connection)
        .await
        .expect("alias override preserved after 0040");
        assert_eq!(
            alias_row_after,
            ("text_output".to_owned(), json!({"constant": 7}))
        );
    }
    drop_isolated_database(&maintenance, pool, &db_name).await;
}

async fn issue_admin_token(pool: &PgPool, username: &str, role: &str) -> String {
    let admin_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (username, email, password_hash, display_name, role) \
         VALUES ($1, $2, 'phc', 'Test', $3) RETURNING id",
    )
    .bind(username)
    .bind(format!("{username}@example.local"))
    .bind(role)
    .fetch_one(pool)
    .await
    .expect("admin user");
    let issuer = TokenIssuer::new(JWT_SECRET.to_owned(), 3_600);
    let issued = issuer.issue(admin_id, role).expect("issue token");
    sqlx::query(
        "INSERT INTO admin_sessions (id, admin_user_id, token_jti, expires_at) \
         VALUES ($1, $1, $2, $3)",
    )
    .bind(admin_id)
    .bind(&issued.claims.jti)
    .bind(issued.expires_at)
    .execute(pool)
    .await
    .expect("admin session");
    issued.token
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&value).expect("serialize body"))
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("build request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let payload = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, payload)
}

#[tokio::test]
async fn preview_plain_openai_chat_has_no_mapping_miss_and_vendor_falls_back() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-048 preview test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance, "preview").await;
    let isolated = with_database(&maintenance, &db_name);
    let config = Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(isolated.clone()),
        "JWT_SECRET" => Some(JWT_SECRET.to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&isolated, None, Some(4)).expect("pools");
    mf_store::run_migrations(pools.writer())
        .await
        .expect("migrations");
    let state = AppState::new(pools, config).expect("state");
    let app = build_app(state);
    let token = issue_admin_token(&pool, "req048-admin", "admin").await;

    let provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name) VALUES ('deepseek', 'DeepSeek') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("provider");
    let channel_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) VALUES ('ds', 'https://api.deepseek.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel");
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by) \
         VALUES ('deepseek-flash', $1, 'DeepSeek') RETURNING id",
    )
    .bind(provider_id)
    .fetch_one(&pool)
    .await
    .expect("alias");
    let version_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(&pool)
    .await
    .expect("version");
    sqlx::query(
        "INSERT INTO route_targets (alias_id, version_id, channel_id, upstream_model, protocols) \
         VALUES ($1, $2, $3, 'deepseek-flash', ARRAY['openai_chat']::text[])",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(channel_id)
    .execute(&pool)
    .await
    .expect("route target");
    let price_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency) VALUES ($1, $2, 'CNY') RETURNING id",
    )
    .bind(alias_id)
    .bind(version_id)
    .fetch_one(&pool)
    .await
    .expect("price");
    sqlx::query(
        "INSERT INTO model_price_items (price_id, item_code, per_units, prices, cost_prices) VALUES \
         ($1, 'text_input', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb), \
         ($1, 'text_output', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb), \
         ($1, 'cache_read', 1000000, '{\"default\": 1000000}'::jsonb, '{\"default\": 0}'::jsonb)",
    )
    .bind(price_id)
    .execute(&pool)
    .await
    .expect("price items");

    // AC-009：deepseek-flash openai_chat plain usage 无 mapping_miss，数量/金额正确。
    let usage = json!({"prompt_tokens": 1000, "completion_tokens": 500});
    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({"alias_id": alias_id, "protocol": "openai_chat", "usage": usage})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{payload}");
    assert_eq!(payload["protocol"], "openai_chat");
    assert_eq!(payload["mapping_misses"], json!([]));
    assert_eq!(payload["warnings"], json!([]));
    assert_eq!(payload["charge"]["flags"]["mapping_miss"], false);
    let lines = payload["charge"]["lines"].as_array().expect("lines");
    let line = |item_code: &str| {
        lines
            .iter()
            .find(|line| line["item_code"] == item_code)
            .unwrap_or_else(|| panic!("missing line {item_code}"))
    };
    assert_eq!(line("text_input")["qty_micro"], 1_000_000_000i64);
    assert_eq!(line("text_input")["amount_pricing_micro"], 1000);
    assert_eq!(line("text_output")["qty_micro"], 500_000_000i64);
    assert_eq!(line("text_output")["amount_pricing_micro"], 500);
    assert_eq!(line("cache_read")["qty_micro"], 0);
    assert_eq!(line("cache_read")["amount_pricing_micro"], 0);

    // AC-004/AC-005 运行时回退：显式 vendor 协议 deepseek_chat 复用 openai_chat 模板。
    let (status, payload) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/billing/preview",
        &token,
        Some(json!({"alias_id": alias_id, "protocol": "deepseek_chat", "usage": usage})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{payload}");
    assert_eq!(payload["protocol"], "deepseek_chat");
    assert_eq!(payload["mapping_misses"], json!([]));
    assert_eq!(
        payload["charge"]["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .find(|line| line["item_code"] == "text_input")
            .expect("text_input")["qty_micro"],
        1_000_000_000i64
    );

    let super_token = issue_admin_token(&pool, "req048-super", "super_admin").await;
    // AC-005：协议模板 upsert 仅接受 7 标准协议；vendor → 400 invalid_request。
    for vendor in [
        "deepseek_chat",
        "moonshot_messages",
        "ark_images",
        "openai_realtime",
    ] {
        let (status, body) = send_json(
            &app,
            Method::POST,
            "/api/admin/v1/usage-mappings",
            &super_token,
            Some(json!({
                "protocol_code": vendor,
                "item_code": "text_input",
                "config": "usage.prompt_tokens"
            })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{vendor}: {body}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/admin/v1/usage-mappings",
        &super_token,
        Some(json!({
            "protocol_code": "openai_chat",
            "item_code": "text_input",
            "config": {"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(created["protocol_code"], "openai_chat");

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
