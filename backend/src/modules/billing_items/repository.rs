use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct BillingItem {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    pub description: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewBillingItem<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub unit: &'a str,
    pub category: &'a str,
    pub description: &'a str,
    pub status: &'a str,
}

pub struct BillingItemUpdate<'a> {
    pub name: Option<&'a str>,
    pub unit: Option<&'a str>,
    pub category: Option<&'a str>,
    pub description: Option<&'a str>,
    pub status: Option<&'a str>,
}

const COLUMNS: &str = "id, code, name, unit, category, description, status, created_at, updated_at";

pub async fn count_items(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM billing_items i \
         WHERE ($1::text IS NULL OR i.code ILIKE $1 OR i.name ILIKE $1) \
           AND ($2::text IS NULL OR i.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_items(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<BillingItem>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {COLUMNS} FROM billing_items i \
         WHERE ($1::text IS NULL OR i.code ILIKE $1 OR i.name ILIKE $1) \
           AND ($2::text IS NULL OR i.status = $2) \
         ORDER BY i.created_at ASC, i.code ASC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, BillingItem>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_item(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<BillingItem>, sqlx::Error> {
    let query = format!("SELECT {COLUMNS} FROM billing_items WHERE id = $1");
    sqlx::query_as::<_, BillingItem>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_item(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM billing_items WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn code_exists(connection: &mut PgConnection, code: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_items WHERE lower(code) = lower($1))")
        .bind(code)
        .fetch_one(connection)
        .await
}

pub async fn insert_item(
    connection: &mut PgConnection,
    item: &NewBillingItem<'_>,
) -> Result<BillingItem, sqlx::Error> {
    let query = format!(
        "INSERT INTO billing_items (code, name, unit, category, description, status) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {COLUMNS}"
    );
    sqlx::query_as::<_, BillingItem>(&query)
        .bind(item.code)
        .bind(item.name)
        .bind(item.unit)
        .bind(item.category)
        .bind(item.description)
        .bind(item.status)
        .fetch_one(connection)
        .await
}

pub async fn update_item(
    connection: &mut PgConnection,
    id: Uuid,
    update: &BillingItemUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE billing_items SET \
            name = COALESCE($2, name), \
            unit = COALESCE($3, unit), \
            category = COALESCE($4, category), \
            description = COALESCE($5, description), \
            status = COALESCE($6, status), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.unit)
    .bind(update.category)
    .bind(update.description)
    .bind(update.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn reference_counts(
    connection: &mut PgConnection,
    code: &str,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT (SELECT count(*) FROM usage_mappings WHERE item_code = $1), \
                (SELECT count(*) FROM model_price_items WHERE item_code = $1)",
    )
    .bind(code)
    .fetch_one(connection)
    .await
}

pub async fn delete_item(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM billing_items WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
