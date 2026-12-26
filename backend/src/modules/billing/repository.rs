use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct VersionRow {
    pub id: Uuid,
    pub version: String,
}

#[derive(Debug, FromRow)]
pub struct PriceRow {
    pub id: Uuid,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
}

#[derive(Debug, FromRow)]
pub struct PriceItemRow {
    pub item_code: String,
    pub unit: String,
    pub category: String,
    pub per_units: i64,
    pub prices: Value,
    pub cost_prices: Value,
    pub cost_mode: String,
    pub cost_mapping: Value,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct MappingRow {
    pub item_code: String,
    pub config: Value,
    pub is_alias: bool,
}

#[derive(Debug, FromRow)]
pub struct FxRow {
    pub id: Uuid,
    pub base_currency: String,
    pub market_rate: String,
    pub source: String,
    pub fetched_at: DateTime<Utc>,
}

pub async fn find_alias_name(pool: &PgPool, alias_id: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM model_aliases WHERE id = $1")
        .bind(alias_id)
        .fetch_optional(pool)
        .await
}

pub async fn find_active_version(
    pool: &PgPool,
    alias_id: Uuid,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT id, version FROM model_versions \
         WHERE alias_id = $1 AND status = 'active'",
    )
    .bind(alias_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_version_by_id(
    pool: &PgPool,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT id, version FROM model_versions WHERE alias_id = $1 AND id = $2",
    )
    .bind(alias_id)
    .bind(version_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_price_for_version(
    pool: &PgPool,
    version_id: Uuid,
) -> Result<Option<PriceRow>, sqlx::Error> {
    sqlx::query_as::<_, PriceRow>(
        "SELECT p.id, p.currency, p.tier_scheme, \
                CASE WHEN s.id IS NULL THEN '{}'::jsonb ELSE \
                    jsonb_build_object('timezone', s.timezone, 'rules', s.rules) || \
                    CASE WHEN s.holiday_calendar <> '' \
                         THEN jsonb_build_object('holiday_calendar', s.holiday_calendar) \
                         ELSE '{}'::jsonb END \
                END AS schedule \
         FROM model_prices p \
         LEFT JOIN billing_schedules s ON s.id = p.schedule_id \
         WHERE p.version_id = $1",
    )
    .bind(version_id)
    .fetch_optional(pool)
    .await
}

pub async fn list_price_items(
    pool: &PgPool,
    price_id: Uuid,
) -> Result<Vec<PriceItemRow>, sqlx::Error> {
    sqlx::query_as::<_, PriceItemRow>(
        "SELECT i.item_code, b.unit, b.category, i.per_units, i.prices, i.cost_prices, \
                i.cost_mode, i.cost_mapping, i.status \
         FROM model_price_items i \
         JOIN billing_items b ON b.code = i.item_code \
         WHERE i.price_id = $1 AND i.channel_id IS NULL \
         ORDER BY i.created_at ASC, i.item_code ASC",
    )
    .bind(price_id)
    .fetch_all(pool)
    .await
}

/// 返回 alias 覆盖与协议模板映射；调用方按 alias > protocol 合并（排序保证 alias 后写入）。
pub async fn list_active_mappings(
    pool: &PgPool,
    alias_id: Uuid,
    protocol_code: &str,
) -> Result<Vec<MappingRow>, sqlx::Error> {
    sqlx::query_as::<_, MappingRow>(
        "SELECT item_code, config, (alias_id IS NOT NULL) AS is_alias \
         FROM usage_mappings \
         WHERE status = 'active' \
           AND (alias_id = $1 OR (protocol_code = $2 AND alias_id IS NULL)) \
         ORDER BY (alias_id IS NOT NULL) ASC, item_code ASC",
    )
    .bind(alias_id)
    .bind(protocol_code)
    .fetch_all(pool)
    .await
}

/// 指定版本首条路由目标声明的首个上游协议（按 priority/created_at/id 排序）；无路由返回 None。
pub async fn first_route_protocol(
    pool: &PgPool,
    version_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT protocols[1] FROM route_targets \
         WHERE version_id = $1 \
         ORDER BY priority ASC, created_at ASC, id ASC \
         LIMIT 1",
    )
    .bind(version_id)
    .fetch_optional(pool)
    .await
}

/// 每个币种对最新一条汇率（quote_currency=CNY），market_rate 以文本读取避免浮点。
pub async fn list_current_fx(pool: &PgPool) -> Result<Vec<FxRow>, sqlx::Error> {
    sqlx::query_as::<_, FxRow>(
        "SELECT DISTINCT ON (base_currency) id, base_currency, market_rate::text AS market_rate, \
                source, fetched_at \
         FROM fx_rates \
         WHERE quote_currency = 'CNY' \
         ORDER BY base_currency ASC, fetched_at DESC, id DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_holiday_dates(pool: &PgPool) -> Result<Vec<NaiveDate>, sqlx::Error> {
    sqlx::query_scalar("SELECT date FROM holiday_calendar ORDER BY date ASC")
        .fetch_all(pool)
        .await
}

pub async fn find_group_multiplier(
    pool: &PgPool,
    group_id: Uuid,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar("SELECT multiplier_bp FROM groups WHERE id = $1")
        .bind(group_id)
        .fetch_optional(pool)
        .await
}

pub async fn find_fx_markup_setting(pool: &PgPool) -> Result<Option<Value>, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'fx_markup'")
        .fetch_optional(pool)
        .await
}
