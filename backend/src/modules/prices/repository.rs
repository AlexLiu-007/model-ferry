use crate::modules::common::like_pattern;
use crate::modules::prices::validation::ValidatedPriceItem;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct ModelPriceItemSummary {
    pub id: Uuid,
    pub item_code: String,
    pub per_units: i64,
    pub prices: Value,
    pub cost_prices: Value,
    pub cost_mode: String,
    pub cost_mapping: Value,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelPriceSummary {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub alias_name: String,
    pub version_id: Uuid,
    pub version: String,
    pub is_active_version: bool,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
    pub schedule_id: Option<Uuid>,
    pub schedule_name: Option<String>,
    pub items: Vec<ModelPriceItemSummary>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
pub struct ModelPriceRow {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub alias_name: String,
    pub version_id: Uuid,
    pub version: String,
    pub is_active_version: bool,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
    pub schedule_id: Option<Uuid>,
    pub schedule_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ModelPriceRow {
    pub fn into_summary(self, items: Vec<ModelPriceItemSummary>) -> ModelPriceSummary {
        ModelPriceSummary {
            id: self.id,
            alias_id: self.alias_id,
            alias_name: self.alias_name,
            version_id: self.version_id,
            version: self.version,
            is_active_version: self.is_active_version,
            currency: self.currency,
            tier_scheme: self.tier_scheme,
            schedule: self.schedule,
            schedule_id: self.schedule_id,
            schedule_name: self.schedule_name,
            items,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(FromRow)]
struct ItemRow {
    id: Uuid,
    price_id: Uuid,
    item_code: String,
    per_units: i64,
    prices: Value,
    cost_prices: Value,
    cost_mode: String,
    cost_mapping: Value,
    status: String,
}

impl ItemRow {
    fn into_summary(self) -> (Uuid, ModelPriceItemSummary) {
        (
            self.price_id,
            ModelPriceItemSummary {
                id: self.id,
                item_code: self.item_code,
                per_units: self.per_units,
                prices: self.prices,
                cost_prices: self.cost_prices,
                cost_mode: self.cost_mode,
                cost_mapping: self.cost_mapping,
                status: self.status,
            },
        )
    }
}

const SUMMARY_SELECT: &str = "SELECT p.id, p.alias_id, a.name AS alias_name, \
     p.version_id, v.version, (v.status = 'active') AS is_active_version, p.currency, \
     p.tier_scheme, p.schedule_id, s.name AS schedule_name, \
     CASE WHEN s.id IS NULL THEN '{}'::jsonb ELSE jsonb_build_object( \
         'timezone', s.timezone, 'holiday_calendar', s.holiday_calendar, 'rules', s.rules \
     ) END AS schedule, \
     p.created_at, p.updated_at \
     FROM model_prices p JOIN model_aliases a ON a.id = p.alias_id \
     JOIN model_versions v ON v.id = p.version_id \
     LEFT JOIN billing_schedules s ON s.id = p.schedule_id";

const ITEM_COLUMNS: &str = "id, price_id, item_code, per_units, prices, cost_prices, \
     cost_mode, cost_mapping, status";

pub async fn count_model_prices(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    alias_id: Option<Uuid>,
    version_id: Option<Uuid>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM model_prices p JOIN model_aliases a ON a.id = p.alias_id \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR p.currency ILIKE $1) \
           AND ($2::uuid IS NULL OR p.alias_id = $2) \
           AND ($3::uuid IS NULL OR p.version_id = $3)",
    )
    .bind(pattern)
    .bind(alias_id)
    .bind(version_id)
    .fetch_one(connection)
    .await
}

pub async fn list_model_price_rows(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    alias_id: Option<Uuid>,
    version_id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ModelPriceRow>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR p.currency ILIKE $1) \
           AND ($2::uuid IS NULL OR p.alias_id = $2) \
           AND ($3::uuid IS NULL OR p.version_id = $3) \
         ORDER BY p.created_at DESC, p.id DESC \
         LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, ModelPriceRow>(&query)
        .bind(pattern)
        .bind(alias_id)
        .bind(version_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_model_price_row(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ModelPriceRow>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE p.id = $1");
    sqlx::query_as::<_, ModelPriceRow>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn list_items_for_prices(
    connection: &mut PgConnection,
    price_ids: &[Uuid],
) -> Result<Vec<(Uuid, ModelPriceItemSummary)>, sqlx::Error> {
    if price_ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = format!(
        "SELECT {ITEM_COLUMNS} FROM model_price_items \
         WHERE price_id = ANY($1) \
         ORDER BY price_id ASC, created_at ASC, item_code ASC"
    );
    let rows = sqlx::query_as::<_, ItemRow>(&query)
        .bind(price_ids)
        .fetch_all(connection)
        .await?;
    Ok(rows.into_iter().map(ItemRow::into_summary).collect())
}

pub async fn lock_model_price(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM model_prices WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn alias_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_aliases WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn price_exists_for_version(
    connection: &mut PgConnection,
    version_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_prices WHERE version_id = $1)")
        .bind(version_id)
        .fetch_one(connection)
        .await
}

pub async fn existing_item_codes(
    connection: &mut PgConnection,
    codes: &[String],
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT code FROM billing_items WHERE code = ANY($1)")
        .bind(codes)
        .fetch_all(connection)
        .await
}

pub async fn schedule_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_schedules WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn insert_model_price(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
    currency: &str,
    tier_scheme: &Value,
    schedule_id: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme, schedule_id) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(currency)
    .bind(tier_scheme)
    .bind(schedule_id)
    .fetch_one(connection)
    .await
}

pub async fn update_model_price(
    connection: &mut PgConnection,
    id: Uuid,
    currency: Option<&str>,
    tier_scheme: Option<&Value>,
    schedule_id: Option<Option<Uuid>>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_prices SET \
            currency = COALESCE($2, currency), \
            tier_scheme = COALESCE($3, tier_scheme), \
            schedule_id = CASE WHEN $4::boolean THEN $5::uuid ELSE schedule_id END, \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(currency)
    .bind(tier_scheme)
    .bind(schedule_id.is_some())
    .bind(schedule_id.flatten())
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_items_for_price(
    connection: &mut PgConnection,
    price_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM model_price_items WHERE price_id = $1")
        .bind(price_id)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn insert_item(
    connection: &mut PgConnection,
    price_id: Uuid,
    item: &ValidatedPriceItem,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO model_price_items \
         (price_id, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(price_id)
    .bind(&item.item_code)
    .bind(item.per_units)
    .bind(&item.prices)
    .bind(&item.cost_prices)
    .bind(&item.cost_mode)
    .bind(&item.cost_mapping)
    .bind(&item.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_model_price(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM model_prices WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
