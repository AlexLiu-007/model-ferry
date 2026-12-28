use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct TenantDiscountModel {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub model_name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TenantDiscountGroup {
    pub batch_id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub models: Vec<TenantDiscountModel>,
    pub channel_id: Option<Uuid>,
    pub channel_name: Option<String>,
    pub channel_key_id: Option<Uuid>,
    pub channel_key_label: Option<String>,
    pub discount_bp: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow)]
pub struct TenantDiscountRow {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub alias_id: Uuid,
    pub model_name: String,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct TenantDiscountGroupRow {
    batch_id: Uuid,
    tenant_id: Uuid,
    tenant_name: String,
    ids: Vec<Uuid>,
    alias_ids: Vec<Uuid>,
    model_names: Vec<String>,
    channel_id: Option<Uuid>,
    channel_name: Option<String>,
    channel_key_id: Option<Uuid>,
    channel_key_label: Option<String>,
    discount_bp: i32,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TenantDiscountGroupRow {
    fn into_group(self) -> TenantDiscountGroup {
        let models = self
            .ids
            .into_iter()
            .zip(self.alias_ids)
            .zip(self.model_names)
            .map(|((id, alias_id), model_name)| TenantDiscountModel {
                id,
                alias_id,
                model_name,
            })
            .collect();
        TenantDiscountGroup {
            batch_id: self.batch_id,
            tenant_id: self.tenant_id,
            tenant_name: self.tenant_name,
            models,
            channel_id: self.channel_id,
            channel_name: self.channel_name,
            channel_key_id: self.channel_key_id,
            channel_key_label: self.channel_key_label,
            discount_bp: self.discount_bp,
            status: self.status,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

pub struct NewTenantDiscount {
    pub batch_id: Uuid,
    pub tenant_id: Uuid,
    pub alias_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
    pub status: String,
}

pub struct TenantDiscountScope {
    pub tenant_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
    pub status: String,
}

const GROUP_JOINS: &str = "FROM tenant_discounts d \
     JOIN tenants t ON t.id = d.tenant_id \
     JOIN model_aliases a ON a.id = d.alias_id \
     LEFT JOIN channels c ON c.id = d.channel_id \
     LEFT JOIN channel_keys k ON k.id = d.channel_key_id";

const GROUP_COLUMNS: &str = "d.batch_id, d.tenant_id, t.name AS tenant_name, \
     array_agg(d.id ORDER BY a.name ASC, d.id ASC) AS ids, \
     array_agg(d.alias_id ORDER BY a.name ASC, d.id ASC) AS alias_ids, \
     array_agg(a.name ORDER BY a.name ASC, d.id ASC) AS model_names, \
     d.channel_id, c.name AS channel_name, d.channel_key_id, k.label AS channel_key_label, \
     d.discount_bp, d.status, min(d.created_at) AS created_at, max(d.updated_at) AS updated_at";

const GROUP_BY: &str = "GROUP BY d.batch_id, d.tenant_id, t.name, d.channel_id, c.name, \
     d.channel_key_id, k.label, d.discount_bp, d.status";

const FILTER_KEYWORD: &str = "($1::text IS NULL OR t.name ILIKE $1 OR a.name ILIKE $1 \
     OR c.name ILIKE $1 OR k.label ILIKE $1)";

pub async fn count_tenant_discount_groups(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "WITH matched AS ( \
             SELECT d.batch_id {GROUP_JOINS} \
             WHERE {FILTER_KEYWORD} AND ($2::text IS NULL OR d.status = $2) \
             GROUP BY d.batch_id \
         ) SELECT count(*) FROM matched"
    );
    sqlx::query_scalar(&query)
        .bind(pattern)
        .bind(status)
        .fetch_one(connection)
        .await
}

pub async fn list_tenant_discount_groups(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TenantDiscountGroup>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "WITH matched AS ( \
             SELECT d.batch_id {GROUP_JOINS} \
             WHERE {FILTER_KEYWORD} AND ($2::text IS NULL OR d.status = $2) \
             GROUP BY d.batch_id \
         ) \
         SELECT {GROUP_COLUMNS} {GROUP_JOINS} \
         WHERE d.batch_id IN (SELECT batch_id FROM matched) \
         {GROUP_BY} \
         ORDER BY max(d.created_at) DESC, d.batch_id DESC \
         LIMIT $3 OFFSET $4"
    );
    let rows = sqlx::query_as::<_, TenantDiscountGroupRow>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await?;
    Ok(rows
        .into_iter()
        .map(TenantDiscountGroupRow::into_group)
        .collect())
}

pub async fn find_tenant_discount_group(
    connection: &mut PgConnection,
    batch_id: Uuid,
) -> Result<Option<TenantDiscountGroup>, sqlx::Error> {
    let query = format!(
        "SELECT {GROUP_COLUMNS} {GROUP_JOINS} \
         WHERE d.batch_id = $1 {GROUP_BY}"
    );
    sqlx::query_as::<_, TenantDiscountGroupRow>(&query)
        .bind(batch_id)
        .fetch_optional(connection)
        .await
        .map(|row| row.map(TenantDiscountGroupRow::into_group))
}

pub async fn lock_tenant_discount_batch(
    connection: &mut PgConnection,
    batch_id: Uuid,
) -> Result<Vec<TenantDiscountRow>, sqlx::Error> {
    sqlx::query_as::<_, TenantDiscountRow>(
        "SELECT d.id, d.batch_id, d.tenant_id, t.name AS tenant_name, d.alias_id, \
                a.name AS model_name, d.channel_id, d.channel_key_id, d.discount_bp, \
                d.status, d.created_at, d.updated_at \
         FROM tenant_discounts d \
         JOIN tenants t ON t.id = d.tenant_id \
         JOIN model_aliases a ON a.id = d.alias_id \
         WHERE d.batch_id = $1 \
         ORDER BY d.alias_id ASC \
         FOR UPDATE OF d",
    )
    .bind(batch_id)
    .fetch_all(connection)
    .await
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
            (batch_id, tenant_id, alias_id, channel_id, channel_key_id, discount_bp, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(discount.batch_id)
    .bind(discount.tenant_id)
    .bind(discount.alias_id)
    .bind(discount.channel_id)
    .bind(discount.channel_key_id)
    .bind(discount.discount_bp)
    .bind(&discount.status)
    .fetch_one(connection)
    .await
}

pub async fn update_tenant_discount_batch_scope(
    connection: &mut PgConnection,
    batch_id: Uuid,
    discount: &TenantDiscountScope,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE tenant_discounts SET tenant_id = $2, channel_id = $3, channel_key_id = $4, \
            discount_bp = $5, status = $6, updated_at = now() \
         WHERE batch_id = $1",
    )
    .bind(batch_id)
    .bind(discount.tenant_id)
    .bind(discount.channel_id)
    .bind(discount.channel_key_id)
    .bind(discount.discount_bp)
    .bind(&discount.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_tenant_discount_aliases(
    connection: &mut PgConnection,
    batch_id: Uuid,
    alias_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    if alias_ids.is_empty() {
        return Ok(());
    }
    sqlx::query("DELETE FROM tenant_discounts WHERE batch_id = $1 AND alias_id = ANY($2)")
        .bind(batch_id)
        .bind(alias_ids)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn delete_tenant_discount_batch(
    connection: &mut PgConnection,
    batch_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM tenant_discounts WHERE batch_id = $1")
        .bind(batch_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() > 0)
}
