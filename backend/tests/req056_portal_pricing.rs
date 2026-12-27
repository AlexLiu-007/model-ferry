//! REQ-056 后端集成测试：门户模型价格摘要（默认档位、多档位 levels、明细 items、每百万换算、无价 null）。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use mf_admin::modules::models::repository::list_active_portal_models;
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Postgres, Transaction};
use std::str::FromStr;
use uuid::Uuid;

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

async fn create_isolated_pool(maintenance_url: &str) -> (PgPool, String) {
    let db_name = format!("mf_req056_{}", Uuid::new_v4().simple());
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

async fn insert_portal_model(
    tx: &mut Transaction<'_, Postgres>,
    provider_id: Uuid,
    channel_id: Uuid,
    name: &str,
) -> (Uuid, Uuid) {
    let alias_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, owned_by, provider_id) \
         VALUES ($1, 'TestOrg', $2) RETURNING id",
    )
    .bind(name)
    .bind(provider_id)
    .fetch_one(&mut **tx)
    .await
    .expect("insert alias");
    let version_id: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now()) RETURNING id",
    )
    .bind(alias_id)
    .fetch_one(&mut **tx)
    .await
    .expect("insert version");
    sqlx::query(
        "INSERT INTO route_targets \
            (alias_id, version_id, channel_id, upstream_model, protocols) \
         VALUES ($1, $2, $3, 'upstream', ARRAY['openai_chat']::text[])",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(channel_id)
    .execute(&mut **tx)
    .await
    .expect("insert target");
    (alias_id, version_id)
}

async fn insert_price(
    tx: &mut Transaction<'_, Postgres>,
    alias_id: Uuid,
    version_id: Uuid,
    currency: &str,
    tier_scheme: Value,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(currency)
    .bind(tier_scheme)
    .fetch_one(&mut **tx)
    .await
    .expect("insert price")
}

#[allow(clippy::too_many_arguments)]
async fn insert_item(
    tx: &mut Transaction<'_, Postgres>,
    price_id: Uuid,
    item_code: &str,
    per_units: i64,
    prices: Value,
    cost_prices: Value,
    status: &str,
    channel_id: Option<Uuid>,
) {
    sqlx::query(
        "INSERT INTO model_price_items \
            (price_id, item_code, per_units, prices, cost_prices, status, channel_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(price_id)
    .bind(item_code)
    .bind(per_units)
    .bind(prices)
    .bind(cost_prices)
    .bind(status)
    .bind(channel_id)
    .execute(&mut **tx)
    .await
    .expect("insert price item");
}

fn portal_item<'a>(portal: &'a Value, name: &str) -> &'a Value {
    portal
        .as_array()
        .expect("portal items")
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("missing portal model {name}"))
}

#[tokio::test]
async fn req056_portal_pricing_summary_and_details() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-056 portal pricing test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let (pool, db_name) = create_isolated_pool(&maintenance).await;
    mf_store::run_migrations(&pool)
        .await
        .expect("run migrations");

    let provider_id: Uuid = sqlx::query_scalar(
        "INSERT INTO providers (code, name) VALUES ('acme', 'Acme') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("provider");
    let channel_id: Uuid = sqlx::query_scalar(
        "INSERT INTO channels (name, base_url) \
         VALUES ('main', 'https://upstream.example.test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("channel");
    let deepseek_schedule_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM billing_schedules WHERE name = 'DeepSeek 分时（工作日高峰）'",
    )
    .fetch_one(&pool)
    .await
    .expect("deepseek schedule preset");

    let mut tx = pool.begin().await.expect("tx");

    // 1) CNY 固定价 default 档位 + 禁用/渠道级明细忽略 + 成本价不泄露。
    let (cny_alias, cny_version) =
        insert_portal_model(&mut tx, provider_id, channel_id, "deepseek-flash").await;
    let cny_price = insert_price(
        &mut tx,
        cny_alias,
        cny_version,
        "CNY",
        json!({"levels": []}),
    )
    .await;
    insert_item(
        &mut tx,
        cny_price,
        "text_input",
        1_000_000,
        json!({"default": 1_000_000}),
        json!({"default": 9_000_000}),
        "active",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        cny_price,
        "text_output",
        1_000_000,
        json!({"default": 2_000_000}),
        json!({"default": 8_000_000}),
        "active",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        cny_price,
        "cache_read",
        1_000_000,
        json!({"default": 100_000}),
        json!({"default": 50_000}),
        "active",
        None,
    )
    .await;
    // deepseek-flash 关联 DeepSeek 分时规则；gpt-6-2-sol 不关联（schedule=null）。
    sqlx::query("UPDATE model_prices SET schedule_id = $1 WHERE id = $2")
        .bind(deepseek_schedule_id)
        .bind(cny_price)
        .execute(&mut *tx)
        .await
        .expect("attach deepseek schedule");
    // 禁用明细与非别名级（channel_id 非空）明细均忽略。
    insert_item(
        &mut tx,
        cny_price,
        "cache_write_m",
        1_000_000,
        json!({"default": 500_000}),
        json!({"default": 0}),
        "disabled",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        cny_price,
        "image_input_count",
        1,
        json!({"default": 30_000}),
        json!({"default": 0}),
        "active",
        Some(channel_id),
    )
    .await;
    // 非生效版本价格不参与门户摘要。
    let inactive_version: Uuid = sqlx::query_scalar(
        "INSERT INTO model_versions (alias_id, version, status) VALUES ($1, 'v2', 'inactive') RETURNING id",
    )
    .bind(cny_alias)
    .fetch_one(&mut *tx)
    .await
    .expect("inactive version");
    let inactive_price = insert_price(
        &mut tx,
        cny_alias,
        inactive_version,
        "USD",
        json!({"levels": []}),
    )
    .await;
    insert_item(
        &mut tx,
        inactive_price,
        "text_input",
        1_000_000,
        json!({"default": 99_000_000}),
        json!({"default": 0}),
        "active",
        None,
    )
    .await;

    // 2) USD 多档位：默认档位取最后一个无条件档 short-context，价格取该档位；详情返回全部 levels/items。
    let (usd_alias, usd_version) =
        insert_portal_model(&mut tx, provider_id, channel_id, "gpt-6-2-sol").await;
    let usd_price = insert_price(
        &mut tx,
        usd_alias,
        usd_version,
        "USD",
        json!({
            "levels": [
                {"key": "long-context", "when": {"context": ">272000"}},
                {"key": "short-context", "when": {}}
            ]
        }),
    )
    .await;
    insert_item(
        &mut tx,
        usd_price,
        "text_input",
        1_000_000,
        json!({"long-context": 4_000_000, "short-context": 2_000_000}),
        json!({"long-context": 3_000_000, "short-context": 1_500_000}),
        "active",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        usd_price,
        "text_output",
        1_000_000,
        json!({"long-context": 20_000_000, "short-context": 10_000_000}),
        json!({"long-context": 15_000_000, "short-context": 7_500_000}),
        "active",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        usd_price,
        "cache_read",
        1_000_000,
        json!({"long-context": 500_000, "short-context": 250_000}),
        json!({"long-context": 0, "short-context": 0}),
        "active",
        None,
    )
    .await;

    // 3) 不同 per_units 换算（四舍五入）与非法价格值忽略。
    let (unit_alias, unit_version) =
        insert_portal_model(&mut tx, provider_id, channel_id, "per-unit-model").await;
    let unit_price = insert_price(
        &mut tx,
        unit_alias,
        unit_version,
        "USD",
        json!({"levels": [{"key": "base", "when": {}}]}),
    )
    .await;
    insert_item(
        &mut tx,
        unit_price,
        "text_input",
        1_000,
        json!({"base": 2_500}),
        json!({"base": 0}),
        "active",
        None,
    )
    .await;
    insert_item(
        &mut tx,
        unit_price,
        "text_output",
        3,
        json!({"base": 2, "negative": -5, "text": "100"}),
        json!({"base": 0}),
        "active",
        None,
    )
    .await;
    // 全部为非法价格值 → 不作为有价计费项返回。
    insert_item(
        &mut tx,
        unit_price,
        "web_search",
        1,
        json!({"bad": "100", "negative": -1}),
        json!({"default": 0}),
        "active",
        None,
    )
    .await;

    // 4) 无 model_prices → pricing null。
    let (_no_price_alias, _no_price_version) =
        insert_portal_model(&mut tx, provider_id, channel_id, "no-price-model").await;

    // 5) 有价格表但无有效明细 → pricing 存在且 input/output 为 null、items 为空。
    let (empty_alias, empty_version) =
        insert_portal_model(&mut tx, provider_id, channel_id, "empty-price-model").await;
    let empty_price = insert_price(
        &mut tx,
        empty_alias,
        empty_version,
        "CNY",
        json!({"levels": [{"key": "long", "when": {"context": ">1000"}}, {"key": "base", "when": {}}]}),
    )
    .await;
    insert_item(
        &mut tx,
        empty_price,
        "text_input",
        1_000_000,
        json!({"base": 1_000_000}),
        json!({"base": 0}),
        "disabled",
        None,
    )
    .await;

    tx.commit().await.expect("commit");

    let mut connection = pool.acquire().await.expect("connection");
    let models = list_active_portal_models(&mut connection, None)
        .await
        .expect("portal models");
    let portal = serde_json::to_value(&models).expect("serialize portal models");

    // CNY 固定价
    let cny = portal_item(&portal, "deepseek-flash");
    let pricing = &cny["pricing"];
    assert_eq!(pricing["currency"], "CNY");
    assert_eq!(pricing["default_level"], "default");
    assert_eq!(pricing["input_per_million_micro"], 1_000_000);
    assert_eq!(pricing["output_per_million_micro"], 2_000_000);
    assert_eq!(pricing["starting"], false);
    assert_eq!(pricing["levels"], json!([{"key": "default", "when": {}}]));
    let items = pricing["items"].as_array().expect("cny items");
    assert_eq!(
        items
            .iter()
            .map(|item| item["item_code"].as_str().expect("item code"))
            .collect::<Vec<_>>(),
        vec!["text_input", "text_output", "cache_read"]
    );
    assert_eq!(items[0]["name"], "文本输入");
    assert_eq!(items[0]["unit"], "token");
    assert_eq!(items[0]["per_units"], 1_000_000);
    assert_eq!(items[0]["prices"], json!({"default": 1_000_000}));
    assert!(items[0].get("cost_prices").is_none());
    assert!(items[0].get("cost_mode").is_none());
    assert!(items[0].get("cost_mapping").is_none());
    let schedule = &pricing["schedule"];
    assert_eq!(schedule["name"], "DeepSeek 分时（工作日高峰）");
    assert_eq!(
        schedule["description"],
        "高峰 2 倍（工作日 09:00-12:00、14:00-18:00），其余时段按基础价（空闲价）1×"
    );
    assert_eq!(schedule["timezone"], "Asia/Shanghai");
    assert_eq!(
        schedule["rules"],
        json!([
            {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000},
            {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
        ])
    );
    let schedule_object = schedule.as_object().expect("schedule object");
    assert_eq!(schedule_object.len(), 4);
    for internal in [
        "id",
        "holiday_calendar",
        "created_by",
        "updated_by",
        "created_at",
        "updated_at",
    ] {
        assert!(schedule_object.get(internal).is_none(), "{internal}");
    }

    // USD 多档位默认 short-context 价格 + 完整 levels/items
    let usd = portal_item(&portal, "gpt-6-2-sol");
    let pricing = &usd["pricing"];
    assert_eq!(pricing["currency"], "USD");
    assert_eq!(pricing["default_level"], "short-context");
    assert_eq!(pricing["input_per_million_micro"], 2_000_000);
    assert_eq!(pricing["output_per_million_micro"], 10_000_000);
    assert_eq!(pricing["starting"], true);
    assert!(pricing.get("schedule").is_some(), "schedule field present");
    assert!(pricing["schedule"].is_null(), "{usd}");
    assert_eq!(
        pricing["levels"],
        json!([
            {"key": "long-context", "when": {"context": ">272000"}},
            {"key": "short-context", "when": {}}
        ])
    );
    let items = pricing["items"].as_array().expect("usd items");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["item_code"], "text_input");
    assert_eq!(
        items[0]["prices"],
        json!({"long-context": 4_000_000, "short-context": 2_000_000})
    );
    assert_eq!(items[1]["item_code"], "text_output");
    assert_eq!(
        items[1]["prices"],
        json!({"long-context": 20_000_000, "short-context": 10_000_000})
    );
    assert_eq!(items[2]["item_code"], "cache_read");
    assert_eq!(items[2]["name"], "缓存读取");
    assert_eq!(
        items[2]["prices"],
        json!({"long-context": 500_000, "short-context": 250_000})
    );

    // per_units 换算与四舍五入、非法价格忽略
    let unit = portal_item(&portal, "per-unit-model");
    let pricing = &unit["pricing"];
    assert_eq!(pricing["default_level"], "base");
    assert_eq!(pricing["input_per_million_micro"], 2_500_000);
    // 2 * 1_000_000 / 3 = 666666.67 → 666667
    assert_eq!(pricing["output_per_million_micro"], 666_667);
    let items = pricing["items"].as_array().expect("unit items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["prices"], json!({"base": 2_500}));
    assert_eq!(items[1]["prices"], json!({"base": 2}));

    // 无价格 → null
    let no_price = portal_item(&portal, "no-price-model");
    assert!(no_price["pricing"].is_null(), "{no_price}");
    assert!(no_price.get("pricing").is_some());

    // 有价格表但无有效明细 → 视为无价返回 null
    let empty = portal_item(&portal, "empty-price-model");
    assert!(empty["pricing"].is_null(), "{empty}");

    drop_isolated_database(&maintenance, pool, &db_name).await;
}
