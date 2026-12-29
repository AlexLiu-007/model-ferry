use crate::modules::tenants::dto::DisabledUserItem;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct TenantSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub status: String,
    pub contact_email: Option<String>,
    pub contact_phone: Option<String>,
    pub owner_email: Option<String>,
    pub owner_display_name: Option<String>,
    pub remark: String,
    pub balance: i64,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewTenant<'a> {
    pub name: &'a str,
    pub slug: &'a str,
    pub contact_email: Option<&'a str>,
    pub contact_phone: Option<&'a str>,
    pub remark: &'a str,
}

const SUMMARY_COLUMNS: &str = "t.id, t.name, t.slug, t.status, t.contact_email, t.contact_phone, \
     owner.email AS owner_email, owner.display_name AS owner_display_name, \
     t.remark, COALESCE(w.balance, 0) AS balance, t.rpm_limit, t.tpm_limit, \
     t.created_at, t.updated_at";

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

const KEYWORD_FILTER: &str = "($1::text IS NULL OR t.name ILIKE $1 OR t.slug ILIKE $1 \
     OR EXISTS (SELECT 1 FROM users su WHERE su.tenant_id = t.id \
       AND (su.email ILIKE $1 OR su.display_name ILIKE $1)))";

pub async fn count_tenants(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT count(*) FROM tenants t \
         WHERE {KEYWORD_FILTER} AND ($2::text IS NULL OR t.status = $2)"
    );
    sqlx::query_scalar(&query)
        .bind(pattern)
        .bind(status)
        .fetch_one(connection)
        .await
}

pub async fn list_tenants(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TenantSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM tenants t \
         LEFT JOIN wallets w ON w.tenant_id = t.id \
         LEFT JOIN users owner ON owner.tenant_id = t.id AND owner.role = 'owner' \
         WHERE {KEYWORD_FILTER} AND ($2::text IS NULL OR t.status = $2) \
         ORDER BY t.created_at DESC, t.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, TenantSummary>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_tenant(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<TenantSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM tenants t \
         LEFT JOIN wallets w ON w.tenant_id = t.id \
         LEFT JOIN users owner ON owner.tenant_id = t.id AND owner.role = 'owner' \
         WHERE t.id = $1"
    );
    sqlx::query_as::<_, TenantSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn find_tenant_for_update(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<TenantSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM tenants t \
         LEFT JOIN wallets w ON w.tenant_id = t.id \
         LEFT JOIN users owner ON owner.tenant_id = t.id AND owner.role = 'owner' \
         WHERE t.id = $1 FOR UPDATE OF t"
    );
    sqlx::query_as::<_, TenantSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn slug_exists_for_other_tenant(
    connection: &mut PgConnection,
    id: Option<Uuid>,
    slug: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenants WHERE slug = $1 AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(slug)
    .bind(id)
    .fetch_one(connection)
    .await
}

pub async fn insert_tenant(
    connection: &mut PgConnection,
    tenant: &NewTenant<'_>,
) -> Result<TenantSummary, sqlx::Error> {
    sqlx::query_as::<_, TenantSummary>(
        "INSERT INTO tenants (name, slug, contact_email, contact_phone, remark) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, name, slug, status, contact_email, contact_phone, \
                   NULL::text AS owner_email, NULL::text AS owner_display_name, remark, \
                   0::bigint AS balance, NULL::bigint AS rpm_limit, NULL::bigint AS tpm_limit, \
                   created_at, updated_at",
    )
    .bind(tenant.name)
    .bind(tenant.slug)
    .bind(tenant.contact_email)
    .bind(tenant.contact_phone)
    .bind(tenant.remark)
    .fetch_one(connection)
    .await
}

pub async fn insert_wallet(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO wallets (tenant_id, balance, frozen, credit_limit, version, currency) \
         VALUES ($1, 0, 0, 0, 0, 'CNY') RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(connection)
    .await
}

pub struct TenantUpdate<'a> {
    pub name: Option<&'a str>,
    pub slug: Option<&'a str>,
    pub contact_email: Option<&'a str>,
    pub contact_phone: Option<&'a str>,
    pub remark: Option<&'a str>,
    pub status: Option<&'a str>,
    pub rpm_limit: Option<Option<i64>>,
    pub tpm_limit: Option<Option<i64>>,
}

pub async fn update_tenant(
    connection: &mut PgConnection,
    id: Uuid,
    update: &TenantUpdate<'_>,
) -> Result<TenantSummary, sqlx::Error> {
    sqlx::query_as::<_, TenantSummary>(
        "UPDATE tenants SET \
            name = COALESCE($2, name), \
            slug = COALESCE($3, slug), \
            contact_email = COALESCE($4, contact_email), \
            contact_phone = COALESCE($5, contact_phone), \
            remark = COALESCE($6, remark), \
            status = COALESCE($7, status), \
            rpm_limit = CASE WHEN $8::boolean THEN $9::bigint ELSE rpm_limit END, \
            tpm_limit = CASE WHEN $10::boolean THEN $11::bigint ELSE tpm_limit END, \
            updated_at = now() \
         WHERE id = $1 \
         RETURNING id, name, slug, status, contact_email, contact_phone, \
                   NULL::text AS owner_email, NULL::text AS owner_display_name, remark, \
                   0::bigint AS balance, rpm_limit, tpm_limit, created_at, updated_at",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.slug)
    .bind(update.contact_email)
    .bind(update.contact_phone)
    .bind(update.remark)
    .bind(update.status)
    .bind(update.rpm_limit.is_some())
    .bind(update.rpm_limit.flatten())
    .bind(update.tpm_limit.is_some())
    .bind(update.tpm_limit.flatten())
    .fetch_one(connection)
    .await
}

pub async fn tenant_has_dependencies(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE tenant_id = $1) \
             OR EXISTS (SELECT 1 FROM quota_ledger WHERE tenant_id = $1) \
             OR EXISTS (SELECT 1 FROM wallets WHERE tenant_id = $1 AND (balance <> 0 OR frozen <> 0))",
    )
    .bind(id)
    .fetch_one(connection)
    .await
}

pub async fn delete_wallet(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM wallets WHERE tenant_id = $1")
        .bind(tenant_id)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn delete_tenant(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn disable_active_users(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE users SET status = 'disabled', disabled_reason = 'tenant_disabled', updated_at = now() \
         WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(tenant_id)
    .execute(connection)
    .await?;
    Ok(result.rows_affected())
}

pub async fn count_tenant_users_by_ids(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    user_ids: &[Uuid],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM users WHERE tenant_id = $1 AND id = ANY($2)")
        .bind(tenant_id)
        .bind(user_ids)
        .fetch_one(connection)
        .await
}

pub async fn restore_disabled_users(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    user_ids: &[Uuid],
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE users SET status = 'active', disabled_reason = NULL, updated_at = now() \
         WHERE tenant_id = $1 AND id = ANY($2) AND status = 'disabled'",
    )
    .bind(tenant_id)
    .bind(user_ids)
    .execute(connection)
    .await?;
    Ok(result.rows_affected())
}

pub async fn list_disabled_users(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<DisabledUserItem>, sqlx::Error> {
    sqlx::query_as::<_, DisabledUserItem>(
        "SELECT id, email, display_name, role, status, disabled_reason, updated_at \
         FROM users \
         WHERE tenant_id = $1 AND status = 'disabled' \
         ORDER BY CASE WHEN disabled_reason = 'tenant_disabled' THEN 0 ELSE 1 END, email, id",
    )
    .bind(tenant_id)
    .fetch_all(connection)
    .await
}
