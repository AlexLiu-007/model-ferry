use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct TenantRateLimitItem {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub alias_id: Option<Uuid>,
    pub model_name: Option<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const ITEM_COLUMNS: &str = "r.id, r.tenant_id, t.name AS tenant_name, r.alias_id, \
     a.name AS model_name, r.rpm_limit, r.tpm_limit, r.created_at, r.updated_at";

const ITEM_JOINS: &str = "FROM tenant_rate_limits r \
     JOIN tenants t ON t.id = r.tenant_id \
     LEFT JOIN model_aliases a ON a.id = r.alias_id";

const KEYWORD_FILTER: &str = "($1::text IS NULL OR t.name ILIKE $1 OR t.slug ILIKE $1 \
     OR a.name ILIKE $1)";

pub async fn count_tenant_rate_limits(
    connection: &mut PgConnection,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!("SELECT count(*) {ITEM_JOINS} WHERE {KEYWORD_FILTER}");
    sqlx::query_scalar(&query)
        .bind(pattern)
        .fetch_one(connection)
        .await
}

pub async fn list_tenant_rate_limits(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TenantRateLimitItem>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {ITEM_COLUMNS} {ITEM_JOINS} \
         WHERE {KEYWORD_FILTER} \
         ORDER BY r.updated_at DESC, r.id DESC \
         LIMIT $2 OFFSET $3"
    );
    sqlx::query_as::<_, TenantRateLimitItem>(&query)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_tenant_rate_limit(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<TenantRateLimitItem>, sqlx::Error> {
    let query = format!("SELECT {ITEM_COLUMNS} {ITEM_JOINS} WHERE r.id = $1");
    sqlx::query_as::<_, TenantRateLimitItem>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_tenant_rate_limit(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<TenantRateLimitItem>, sqlx::Error> {
    let query = format!("SELECT {ITEM_COLUMNS} {ITEM_JOINS} WHERE r.id = $1 FOR UPDATE OF r");
    sqlx::query_as::<_, TenantRateLimitItem>(&query)
        .bind(id)
        .fetch_optional(connection)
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

pub async fn insert_tenant_rate_limit(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    alias_id: Option<Uuid>,
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO tenant_rate_limits (tenant_id, alias_id, rpm_limit, tpm_limit) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(tenant_id)
    .bind(alias_id)
    .bind(rpm_limit)
    .bind(tpm_limit)
    .fetch_one(connection)
    .await
}

pub async fn update_tenant_rate_limit(
    connection: &mut PgConnection,
    id: Uuid,
    tenant_id: Uuid,
    alias_id: Option<Uuid>,
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE tenant_rate_limits \
         SET tenant_id = $2, alias_id = $3, rpm_limit = $4, tpm_limit = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(alias_id)
    .bind(rpm_limit)
    .bind(tpm_limit)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_tenant_rate_limit(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM tenant_rate_limits WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() > 0)
}
