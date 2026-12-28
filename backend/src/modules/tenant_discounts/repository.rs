use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct TenantDiscountSummary {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub alias_id: Uuid,
    pub model_name: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: Option<String>,
    pub channel_key_id: Option<Uuid>,
    pub channel_key_label: Option<String>,
    pub discount_bp: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewTenantDiscount {
    pub tenant_id: Uuid,
    pub alias_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
    pub status: String,
}

pub struct TenantDiscountScope {
    pub tenant_id: Uuid,
    pub alias_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
    pub status: String,
}

const SUMMARY_COLUMNS: &str = "d.id, d.tenant_id, t.name AS tenant_name, d.alias_id, \
     a.name AS model_name, d.channel_id, c.name AS channel_name, d.channel_key_id, \
     k.label AS channel_key_label, d.discount_bp, d.status, d.created_at, d.updated_at";

const SUMMARY_FROM: &str = "FROM tenant_discounts d \
     JOIN tenants t ON t.id = d.tenant_id \
     JOIN model_aliases a ON a.id = d.alias_id \
     LEFT JOIN channels c ON c.id = d.channel_id \
     LEFT JOIN channel_keys k ON k.id = d.channel_key_id";

pub async fn count_tenant_discounts(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT count(*) {SUMMARY_FROM} \
         WHERE ($1::text IS NULL OR t.name ILIKE $1 OR a.name ILIKE $1 \
                OR c.name ILIKE $1 OR k.label ILIKE $1) \
           AND ($2::text IS NULL OR d.status = $2)"
    );
    sqlx::query_scalar(&query)
        .bind(pattern)
        .bind(status)
        .fetch_one(connection)
        .await
}

pub async fn list_tenant_discounts(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TenantDiscountSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} {SUMMARY_FROM} \
         WHERE ($1::text IS NULL OR t.name ILIKE $1 OR a.name ILIKE $1 \
                OR c.name ILIKE $1 OR k.label ILIKE $1) \
           AND ($2::text IS NULL OR d.status = $2) \
         ORDER BY d.created_at DESC, d.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, TenantDiscountSummary>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_tenant_discount(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<TenantDiscountSummary>, sqlx::Error> {
    let query = format!("SELECT {SUMMARY_COLUMNS} {SUMMARY_FROM} WHERE d.id = $1");
    sqlx::query_as::<_, TenantDiscountSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_tenant_discount(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM tenant_discounts WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn tenant_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM tenants WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn alias_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_aliases WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn channel_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channels WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn channel_key_matches(
    connection: &mut PgConnection,
    channel_id: Uuid,
    key_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM channel_keys WHERE id = $1 AND channel_id = $2)",
    )
    .bind(key_id)
    .bind(channel_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_tenant_discount(
    connection: &mut PgConnection,
    discount: &NewTenantDiscount,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO tenant_discounts \
            (tenant_id, alias_id, channel_id, channel_key_id, discount_bp, status) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(discount.tenant_id)
    .bind(discount.alias_id)
    .bind(discount.channel_id)
    .bind(discount.channel_key_id)
    .bind(discount.discount_bp)
    .bind(&discount.status)
    .fetch_one(connection)
    .await
}

pub async fn update_tenant_discount(
    connection: &mut PgConnection,
    id: Uuid,
    discount: &TenantDiscountScope,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE tenant_discounts SET tenant_id = $2, alias_id = $3, channel_id = $4, \
            channel_key_id = $5, discount_bp = $6, status = $7, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(discount.tenant_id)
    .bind(discount.alias_id)
    .bind(discount.channel_id)
    .bind(discount.channel_key_id)
    .bind(discount.discount_bp)
    .bind(&discount.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_tenant_discount(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM tenant_discounts WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
