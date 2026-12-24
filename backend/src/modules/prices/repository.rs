use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct ModelPriceSummary {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub alias_name: String,
    pub currency: String,
    pub sale_input_per_million: i64,
    pub sale_output_per_million: i64,
    pub sale_cached_input_per_million: i64,
    pub sale_cache_write_per_million: i64,
    pub sale_reasoning_per_million: i64,
    pub cost_input_per_million: i64,
    pub cost_output_per_million: i64,
    pub cost_cached_input_per_million: i64,
    pub cost_cache_write_per_million: i64,
    pub cost_reasoning_per_million: i64,
    pub per_request: i64,
    pub tiers: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewModelPrice<'a> {
    pub alias_id: Uuid,
    pub currency: &'a str,
    pub sale_input_per_million: i64,
    pub sale_output_per_million: i64,
    pub sale_cached_input_per_million: i64,
    pub sale_cache_write_per_million: i64,
    pub sale_reasoning_per_million: i64,
    pub cost_input_per_million: i64,
    pub cost_output_per_million: i64,
    pub cost_cached_input_per_million: i64,
    pub cost_cache_write_per_million: i64,
    pub cost_reasoning_per_million: i64,
    pub per_request: i64,
    pub tiers: &'a Value,
}

pub struct ModelPriceUpdate<'a> {
    pub currency: Option<&'a str>,
    pub sale_input_per_million: Option<i64>,
    pub sale_output_per_million: Option<i64>,
    pub sale_cached_input_per_million: Option<i64>,
    pub sale_cache_write_per_million: Option<i64>,
    pub sale_reasoning_per_million: Option<i64>,
    pub cost_input_per_million: Option<i64>,
    pub cost_output_per_million: Option<i64>,
    pub cost_cached_input_per_million: Option<i64>,
    pub cost_cache_write_per_million: Option<i64>,
    pub cost_reasoning_per_million: Option<i64>,
    pub per_request: Option<i64>,
    pub tiers: Option<&'a Value>,
}

const SUMMARY_COLUMNS: &str = "p.id, p.alias_id, a.name AS alias_name, p.currency, \
     p.sale_input_per_million, p.sale_output_per_million, p.sale_cached_input_per_million, \
     p.sale_cache_write_per_million, p.sale_reasoning_per_million, \
     p.cost_input_per_million, p.cost_output_per_million, p.cost_cached_input_per_million, \
     p.cost_cache_write_per_million, p.cost_reasoning_per_million, \
     p.per_request, p.tiers, p.created_at, p.updated_at";

pub async fn count_model_prices(
    connection: &mut PgConnection,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM model_prices p JOIN model_aliases a ON a.id = p.alias_id \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR p.currency ILIKE $1)",
    )
    .bind(pattern)
    .fetch_one(connection)
    .await
}

pub async fn list_model_prices(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ModelPriceSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM model_prices p \
         JOIN model_aliases a ON a.id = p.alias_id \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR p.currency ILIKE $1) \
         ORDER BY p.created_at DESC, p.id DESC \
         LIMIT $2 OFFSET $3"
    );
    sqlx::query_as::<_, ModelPriceSummary>(&query)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_model_price(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ModelPriceSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM model_prices p \
         JOIN model_aliases a ON a.id = p.alias_id \
         WHERE p.id = $1"
    );
    sqlx::query_as::<_, ModelPriceSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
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

pub async fn price_exists_for_alias(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_prices WHERE alias_id = $1)")
        .bind(alias_id)
        .fetch_one(connection)
        .await
}

pub async fn insert_model_price(
    connection: &mut PgConnection,
    price: &NewModelPrice<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO model_prices (\
            alias_id, currency, \
            sale_input_per_million, sale_output_per_million, sale_cached_input_per_million, \
            sale_cache_write_per_million, sale_reasoning_per_million, \
            cost_input_per_million, cost_output_per_million, cost_cached_input_per_million, \
            cost_cache_write_per_million, cost_reasoning_per_million, \
            per_request, tiers\
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) RETURNING id",
    )
    .bind(price.alias_id)
    .bind(price.currency)
    .bind(price.sale_input_per_million)
    .bind(price.sale_output_per_million)
    .bind(price.sale_cached_input_per_million)
    .bind(price.sale_cache_write_per_million)
    .bind(price.sale_reasoning_per_million)
    .bind(price.cost_input_per_million)
    .bind(price.cost_output_per_million)
    .bind(price.cost_cached_input_per_million)
    .bind(price.cost_cache_write_per_million)
    .bind(price.cost_reasoning_per_million)
    .bind(price.per_request)
    .bind(price.tiers.clone())
    .fetch_one(connection)
    .await
}

pub async fn update_model_price(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ModelPriceUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_prices SET \
            currency = COALESCE($2, currency), \
            sale_input_per_million = COALESCE($3, sale_input_per_million), \
            sale_output_per_million = COALESCE($4, sale_output_per_million), \
            sale_cached_input_per_million = COALESCE($5, sale_cached_input_per_million), \
            sale_cache_write_per_million = COALESCE($6, sale_cache_write_per_million), \
            sale_reasoning_per_million = COALESCE($7, sale_reasoning_per_million), \
            cost_input_per_million = COALESCE($8, cost_input_per_million), \
            cost_output_per_million = COALESCE($9, cost_output_per_million), \
            cost_cached_input_per_million = COALESCE($10, cost_cached_input_per_million), \
            cost_cache_write_per_million = COALESCE($11, cost_cache_write_per_million), \
            cost_reasoning_per_million = COALESCE($12, cost_reasoning_per_million), \
            per_request = COALESCE($13, per_request), \
            tiers = COALESCE($14, tiers), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.currency)
    .bind(update.sale_input_per_million)
    .bind(update.sale_output_per_million)
    .bind(update.sale_cached_input_per_million)
    .bind(update.sale_cache_write_per_million)
    .bind(update.sale_reasoning_per_million)
    .bind(update.cost_input_per_million)
    .bind(update.cost_output_per_million)
    .bind(update.cost_cached_input_per_million)
    .bind(update.cost_cache_write_per_million)
    .bind(update.cost_reasoning_per_million)
    .bind(update.per_request)
    .bind(update.tiers.cloned())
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
