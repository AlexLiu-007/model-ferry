use crate::modules::common::like_pattern;
use crate::modules::protocols::PROTOCOL_CODES;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct ModelAliasSummary {
    pub id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub provider_id: Option<Uuid>,
    pub provider_name: String,
    pub description: String,
    pub status: String,
    pub active_version_id: Option<Uuid>,
    pub active_version: Option<String>,
    pub version_count: i64,
    pub target_count: i64,
    pub is_listed: bool,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub supports_structured_output: bool,
    pub supports_tools: bool,
    pub max_context_tokens: Option<i32>,
    pub max_output_tokens: Option<i32>,
    pub thinking_enabled: bool,
    pub reasoning_efforts: Vec<String>,
    pub entry_protocols: Vec<String>,
    pub discount_bp: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct PortalModelSummary {
    pub id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub provider_id: Uuid,
    pub provider_name: String,
    pub description: String,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub supports_structured_output: bool,
    pub supports_tools: bool,
    pub max_context_tokens: Option<i32>,
    pub max_output_tokens: Option<i32>,
    pub thinking_enabled: bool,
    pub reasoning_efforts: Vec<String>,
    pub entry_protocols: Vec<String>,
    pub protocols: Vec<String>,
    #[sqlx(skip)]
    pub pricing: Option<PortalModelPricing>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortalModelPricing {
    pub currency: String,
    pub default_level: String,
    pub input_per_million_micro: Option<i64>,
    pub output_per_million_micro: Option<i64>,
    pub starting: bool,
    pub levels: Vec<PortalPricingLevel>,
    pub items: Vec<PortalPricingItem>,
    pub schedule: Option<PortalPricingSchedule>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortalPricingSchedule {
    pub name: String,
    pub description: String,
    pub timezone: String,
    pub rules: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortalPricingLevel {
    pub key: String,
    pub when: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortalPricingItem {
    pub item_code: String,
    pub name: String,
    pub unit: String,
    pub per_units: i64,
    pub prices: BTreeMap<String, i64>,
}

#[derive(Debug, FromRow)]
struct PortalPricingRow {
    alias_id: Uuid,
    currency: String,
    tier_scheme: Value,
    schedule_name: Option<String>,
    schedule_description: Option<String>,
    schedule_timezone: Option<String>,
    schedule_rules: Option<Value>,
    item_code: Option<String>,
    item_name: Option<String>,
    item_unit: Option<String>,
    per_units: Option<i64>,
    prices: Option<Value>,
}

pub struct NewModelAlias<'a> {
    pub name: &'a str,
    pub provider_id: Uuid,
    pub owned_by: &'a str,
    pub description: &'a str,
    pub status: &'a str,
    pub input_modalities: &'a [String],
    pub output_modalities: &'a [String],
    pub supports_structured_output: bool,
    pub supports_tools: bool,
    pub max_context_tokens: Option<i32>,
    pub max_output_tokens: Option<i32>,
    pub thinking_enabled: bool,
    pub reasoning_efforts: &'a [String],
    pub entry_protocols: &'a [String],
    pub discount_bp: i32,
}

pub struct ModelAliasUpdate<'a> {
    pub provider_id: Option<Uuid>,
    pub owned_by: Option<&'a str>,
    pub description: Option<&'a str>,
    pub status: Option<&'a str>,
    pub input_modalities: Option<&'a [String]>,
    pub output_modalities: Option<&'a [String]>,
    pub supports_structured_output: Option<bool>,
    pub supports_tools: Option<bool>,
    pub max_context_tokens: Option<Option<i32>>,
    pub max_output_tokens: Option<Option<i32>>,
    pub thinking_enabled: Option<bool>,
    pub reasoning_efforts: Option<&'a [String]>,
    pub entry_protocols: Option<&'a [String]>,
    pub discount_bp: Option<i32>,
}

const SUMMARY_COLUMNS: &str = "a.id, a.name, a.owned_by, a.provider_id, \
     COALESCE(p.name, '') AS provider_name, a.description, a.status, \
     a.input_modalities, a.output_modalities, a.supports_structured_output, a.supports_tools, \
     a.max_context_tokens, a.max_output_tokens, a.thinking_enabled, a.reasoning_efforts, \
     a.entry_protocols, a.discount_bp, \
     v.id AS active_version_id, v.version AS active_version, \
     (SELECT count(*) FROM model_versions mv WHERE mv.alias_id = a.id) AS version_count, \
     COALESCE((SELECT count(*) FROM route_targets t WHERE t.version_id = v.id), 0) AS target_count, \
     (v.id IS NOT NULL AND EXISTS (SELECT 1 FROM route_targets t WHERE t.version_id = v.id)) AS is_listed, \
     a.created_at, a.updated_at";

const SUMMARY_FROM: &str = "FROM model_aliases a \
     LEFT JOIN providers p ON p.id = a.provider_id \
     LEFT JOIN model_versions v ON v.alias_id = a.id AND v.status = 'active'";

pub async fn count_model_aliases(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM model_aliases a \
         LEFT JOIN providers p ON p.id = a.provider_id \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR a.owned_by ILIKE $1 OR p.name ILIKE $1) \
           AND ($2::text IS NULL OR a.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_model_aliases(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ModelAliasSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} {SUMMARY_FROM} \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR a.owned_by ILIKE $1 OR p.name ILIKE $1) \
           AND ($2::text IS NULL OR a.status = $2) \
         ORDER BY a.created_at DESC, a.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, ModelAliasSummary>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn list_active_portal_models(
    connection: &mut PgConnection,
    provider_id: Option<Uuid>,
) -> Result<Vec<PortalModelSummary>, sqlx::Error> {
    // REQ-042 上架派生：status=active 且 active 版本存在路由目标；无 active 版本或 active 版本无路由则不可见。
    // REQ-049：关联供应商输出 provider_id/provider_name；protocols 取 active 版本全部路由目标协议并集（白名单顺序在 Rust 排序）。
    let mut items = sqlx::query_as::<_, PortalModelSummary>(
        "SELECT a.id, a.name, COALESCE(p.name, a.owned_by) AS owned_by, \
                a.provider_id, p.name AS provider_name, a.description, \
                a.input_modalities, a.output_modalities, a.supports_structured_output, \
                a.supports_tools, a.max_context_tokens, a.max_output_tokens, \
                a.thinking_enabled, a.reasoning_efforts, a.entry_protocols, \
                ARRAY( \
                    SELECT DISTINCT protocol_entry.protocol \
                    FROM route_targets rt \
                    JOIN model_versions mv ON mv.id = rt.version_id \
                    CROSS JOIN LATERAL unnest(rt.protocols) AS protocol_entry(protocol) \
                    WHERE mv.alias_id = a.id AND mv.status = 'active' \
                ) AS protocols \
         FROM model_aliases a \
         JOIN providers p ON p.id = a.provider_id \
         WHERE a.status = 'active' \
           AND ($1::uuid IS NULL OR a.provider_id = $1) \
           AND EXISTS ( \
               SELECT 1 FROM route_targets rt \
               JOIN model_versions v ON v.id = rt.version_id \
               WHERE v.alias_id = a.id AND v.status = 'active' \
           ) \
         ORDER BY a.name ASC, a.id ASC",
    )
    .bind(provider_id)
    .fetch_all(&mut *connection)
    .await?;
    for item in &mut items {
        item.protocols.sort_by(|left, right| {
            protocol_order(left)
                .cmp(&protocol_order(right))
                .then_with(|| left.cmp(right))
        });
    }
    let alias_ids: Vec<Uuid> = items.iter().map(|item| item.id).collect();
    let mut pricing = load_portal_model_pricing(connection, &alias_ids).await?;
    for item in &mut items {
        item.pricing = pricing.remove(&item.id);
    }
    Ok(items)
}

async fn load_portal_model_pricing(
    connection: &mut PgConnection,
    alias_ids: &[Uuid],
) -> Result<HashMap<Uuid, PortalModelPricing>, sqlx::Error> {
    if alias_ids.is_empty() {
        return Ok(HashMap::new());
    }
    // 仅取 active 版本的别名级价格表与 active 的非渠道价格明细；不读取成本价。
    let rows = sqlx::query_as::<_, PortalPricingRow>(
        "SELECT a.id AS alias_id, p.currency, p.tier_scheme, \
                s.name AS schedule_name, s.description AS schedule_description, \
                s.timezone AS schedule_timezone, s.rules AS schedule_rules, \
                i.item_code, bi.name AS item_name, bi.unit AS item_unit, \
                i.per_units, i.prices \
         FROM model_aliases a \
         JOIN model_versions v ON v.alias_id = a.id AND v.status = 'active' \
         JOIN model_prices p ON p.version_id = v.id \
         LEFT JOIN billing_schedules s ON s.id = p.schedule_id \
         LEFT JOIN model_price_items i \
           ON i.price_id = p.id AND i.channel_id IS NULL AND i.status = 'active' \
         LEFT JOIN billing_items bi ON bi.code = i.item_code \
         WHERE a.id = ANY($1) \
         ORDER BY a.id ASC, i.item_code ASC",
    )
    .bind(alias_ids)
    .fetch_all(connection)
    .await?;

    let mut builders: HashMap<Uuid, PricingBuilder> = HashMap::new();
    for row in rows {
        let builder = builders
            .entry(row.alias_id)
            .or_insert_with(|| PricingBuilder {
                currency: row.currency.clone(),
                tier_scheme: row.tier_scheme.clone(),
                schedule: schedule_from_row(&row),
                items: HashMap::new(),
            });
        let Some(item_code) = row.item_code else {
            continue;
        };
        let Some(per_units) = row.per_units.filter(|value| *value > 0) else {
            continue;
        };
        let prices = row
            .prices
            .as_ref()
            .map(parse_pricing_map)
            .unwrap_or_default();
        if prices.is_empty() {
            continue;
        }
        builder.items.insert(
            item_code.clone(),
            PortalPricingItem {
                name: row.item_name.unwrap_or_else(|| item_code.clone()),
                unit: row.item_unit.unwrap_or_else(|| "custom".to_owned()),
                item_code,
                per_units,
                prices,
            },
        );
    }

    Ok(builders
        .into_iter()
        .filter_map(|(alias_id, builder)| builder.build().map(|pricing| (alias_id, pricing)))
        .collect())
}

struct PricingBuilder {
    currency: String,
    tier_scheme: Value,
    schedule: Option<PortalPricingSchedule>,
    items: HashMap<String, PortalPricingItem>,
}

fn schedule_from_row(row: &PortalPricingRow) -> Option<PortalPricingSchedule> {
    let name = row.schedule_name.as_ref()?;
    Some(PortalPricingSchedule {
        name: name.clone(),
        description: row.schedule_description.clone().unwrap_or_default(),
        timezone: row.schedule_timezone.clone().unwrap_or_default(),
        rules: row
            .schedule_rules
            .clone()
            .unwrap_or_else(|| Value::Array(Vec::new())),
    })
}

impl PricingBuilder {
    fn build(self) -> Option<PortalModelPricing> {
        if self.items.is_empty() {
            return None;
        }
        let levels = pricing_levels(&self.tier_scheme);
        let default_level = default_pricing_level(&levels);
        let mut items: Vec<PortalPricingItem> = self.items.into_values().collect();
        items.sort_by(|left, right| {
            pricing_item_order(&left.item_code)
                .cmp(&pricing_item_order(&right.item_code))
                .then_with(|| left.item_code.cmp(&right.item_code))
        });
        let default_price = |code: &str| {
            let item = items.iter().find(|item| item.item_code == code)?;
            let price = select_level_price(&item.prices, &default_level)?;
            convert_to_per_million(price, item.per_units)
        };
        let input_per_million_micro = default_price("text_input");
        let output_per_million_micro = default_price("text_output");
        let starting = levels.len() > 1;
        Some(PortalModelPricing {
            currency: self.currency,
            default_level,
            input_per_million_micro,
            output_per_million_micro,
            starting,
            levels,
            items,
            schedule: self.schedule,
        })
    }
}

fn parse_pricing_map(value: &Value) -> BTreeMap<String, i64> {
    value
        .as_object()
        .map(|object| {
            object
                .iter()
                .filter_map(|(key, price)| {
                    let micro = price.as_i64()?;
                    (micro >= 0).then(|| (key.clone(), micro))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn pricing_levels(tier_scheme: &Value) -> Vec<PortalPricingLevel> {
    let levels: Vec<PortalPricingLevel> = tier_scheme
        .get("levels")
        .and_then(Value::as_array)
        .map(|levels| {
            levels
                .iter()
                .filter_map(|level| {
                    let key = level.get("key").and_then(Value::as_str)?.trim();
                    if key.is_empty() {
                        return None;
                    }
                    let when = level
                        .get("when")
                        .filter(|when| when.is_object())
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    Some(PortalPricingLevel {
                        key: key.to_owned(),
                        when,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if levels.is_empty() {
        vec![PortalPricingLevel {
            key: "default".to_owned(),
            when: json!({}),
        }]
    } else {
        levels
    }
}

fn default_pricing_level(levels: &[PortalPricingLevel]) -> String {
    levels
        .iter()
        .rev()
        .find(|level| level.when.as_object().is_some_and(|when| when.is_empty()))
        .map(|level| level.key.clone())
        .unwrap_or_else(|| "default".to_owned())
}

fn select_level_price(prices: &BTreeMap<String, i64>, default_level: &str) -> Option<i64> {
    prices
        .get(default_level)
        .copied()
        .or_else(|| prices.get("default").copied())
        .or_else(|| prices.values().next().copied())
}

fn convert_to_per_million(price_micro: i64, per_units: i64) -> Option<i64> {
    if per_units <= 0 {
        return None;
    }
    let numerator = i128::from(price_micro).checked_mul(1_000_000)?;
    let denominator = i128::from(per_units);
    let rounded = (numerator + denominator / 2) / denominator;
    i64::try_from(rounded).ok()
}

fn pricing_item_order(code: &str) -> u8 {
    match code {
        "text_input" => 0,
        "text_output" => 1,
        "cache_read" => 2,
        "cache_write_m" => 3,
        "cache_write_h" => 4,
        _ => 5,
    }
}

fn protocol_order(code: &str) -> usize {
    PROTOCOL_CODES
        .iter()
        .position(|known| *known == code)
        .unwrap_or(PROTOCOL_CODES.len())
}

pub async fn find_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ModelAliasSummary>, sqlx::Error> {
    let query = format!("SELECT {SUMMARY_COLUMNS} {SUMMARY_FROM} WHERE a.id = $1");
    sqlx::query_as::<_, ModelAliasSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM model_aliases WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn provider_name(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM providers WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn name_exists_for_other_alias(
    connection: &mut PgConnection,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM model_aliases \
         WHERE lower(name) = lower($1) AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_model_alias(
    connection: &mut PgConnection,
    alias: &NewModelAlias<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO model_aliases (name, provider_id, owned_by, description, status, \
            input_modalities, output_modalities, supports_structured_output, supports_tools, \
            max_context_tokens, max_output_tokens, thinking_enabled, reasoning_efforts, \
            entry_protocols, discount_bp) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) RETURNING id",
    )
    .bind(alias.name)
    .bind(alias.provider_id)
    .bind(alias.owned_by)
    .bind(alias.description)
    .bind(alias.status)
    .bind(alias.input_modalities)
    .bind(alias.output_modalities)
    .bind(alias.supports_structured_output)
    .bind(alias.supports_tools)
    .bind(alias.max_context_tokens)
    .bind(alias.max_output_tokens)
    .bind(alias.thinking_enabled)
    .bind(alias.reasoning_efforts)
    .bind(alias.entry_protocols)
    .bind(alias.discount_bp)
    .fetch_one(&mut *connection)
    .await
}

pub async fn update_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ModelAliasUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_aliases SET \
            provider_id = CASE WHEN $2 THEN $3 ELSE provider_id END, \
            owned_by = CASE WHEN $4 THEN $5 ELSE owned_by END, \
            description = COALESCE($6, description), \
            status = COALESCE($7, status), \
            input_modalities = COALESCE($8, input_modalities), \
            output_modalities = COALESCE($9, output_modalities), \
            supports_structured_output = COALESCE($10, supports_structured_output), \
            supports_tools = COALESCE($11, supports_tools), \
            max_context_tokens = CASE WHEN $12 THEN $13 ELSE max_context_tokens END, \
            max_output_tokens = CASE WHEN $14 THEN $15 ELSE max_output_tokens END, \
            thinking_enabled = COALESCE($16, thinking_enabled), \
            reasoning_efforts = COALESCE($17, reasoning_efforts), \
            entry_protocols = COALESCE($18, entry_protocols), \
            discount_bp = COALESCE($19, discount_bp), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.provider_id.is_some())
    .bind(update.provider_id)
    .bind(update.owned_by.is_some())
    .bind(update.owned_by)
    .bind(update.description)
    .bind(update.status)
    .bind(update.input_modalities)
    .bind(update.output_modalities)
    .bind(update.supports_structured_output)
    .bind(update.supports_tools)
    .bind(update.max_context_tokens.is_some())
    .bind(update.max_context_tokens.flatten())
    .bind(update.max_output_tokens.is_some())
    .bind(update.max_output_tokens.flatten())
    .bind(update.thinking_enabled)
    .bind(update.reasoning_efforts)
    .bind(update.entry_protocols)
    .bind(update.discount_bp)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn reference_counts(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT (SELECT count(*) FROM route_targets WHERE alias_id = $1), \
                (SELECT count(*) FROM model_prices WHERE alias_id = $1)",
    )
    .bind(id)
    .fetch_one(connection)
    .await
}

pub async fn delete_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM model_aliases WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
