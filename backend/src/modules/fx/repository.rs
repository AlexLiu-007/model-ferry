use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct FxRateItem {
    pub id: Uuid,
    pub base_currency: String,
    pub quote_currency: String,
    pub market_rate: f64,
    pub markup_bp: i32,
    pub effective_rate: f64,
    pub source: String,
    pub fetched_at: DateTime<Utc>,
}

const RATE_COLUMNS: &str = "id, base_currency, quote_currency, \
     market_rate::float8 AS market_rate, markup_bp, \
     effective_rate::float8 AS effective_rate, source, fetched_at";

pub async fn list_current(pool: &PgPool) -> Result<Vec<FxRateItem>, sqlx::Error> {
    let query = format!(
        "SELECT DISTINCT ON (base_currency, quote_currency) {RATE_COLUMNS} \
         FROM fx_rates \
         ORDER BY base_currency ASC, quote_currency ASC, fetched_at DESC, id DESC"
    );
    sqlx::query_as::<_, FxRateItem>(&query)
        .fetch_all(pool)
        .await
}

pub async fn count_history(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM fx_rates")
        .fetch_one(pool)
        .await
}

pub async fn list_history(
    pool: &PgPool,
    limit: i64,
    offset: i64,
) -> Result<Vec<FxRateItem>, sqlx::Error> {
    let query = format!(
        "SELECT {RATE_COLUMNS} FROM fx_rates \
         ORDER BY fetched_at DESC, id DESC LIMIT $1 OFFSET $2"
    );
    sqlx::query_as::<_, FxRateItem>(&query)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}
