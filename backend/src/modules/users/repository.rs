use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UserSummary {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub registered_via: String,
    pub status: String,
    pub disabled_reason: Option<String>,
    pub registered_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow)]
pub struct TenantMemberForRemoval {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub removed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, FromRow)]
pub struct PortalUserForPasswordReset {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub removed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct TenantMemberSummary {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub disabled_reason: Option<String>,
    pub registered_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
}

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

const SUMMARY_SELECT: &str = "SELECT u.id, u.tenant_id, t.name AS tenant_name, u.email, \
     u.display_name, u.role, u.registered_via, u.status, u.disabled_reason, u.registered_at, \
     u.last_login_at, u.created_at, u.updated_at \
     FROM users u JOIN tenants t ON t.id = u.tenant_id";

pub async fn count_users(
    connection: &mut PgConnection,
    tenant_id: Option<Uuid>,
    status: Option<&str>,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM users u \
         WHERE ($1::uuid IS NULL OR u.tenant_id = $1) \
           AND ($2::text IS NULL OR u.status = $2) \
           AND ($3::text IS NULL OR u.email ILIKE $3 OR u.display_name ILIKE $3)",
    )
    .bind(tenant_id)
    .bind(status)
    .bind(pattern)
    .fetch_one(connection)
    .await
}

pub async fn list_users(
    connection: &mut PgConnection,
    tenant_id: Option<Uuid>,
    status: Option<&str>,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<UserSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE ($1::uuid IS NULL OR u.tenant_id = $1) \
           AND ($2::text IS NULL OR u.status = $2) \
           AND ($3::text IS NULL OR u.email ILIKE $3 OR u.display_name ILIKE $3) \
         ORDER BY u.created_at DESC, u.id DESC \
         LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, UserSummary>(&query)
        .bind(tenant_id)
        .bind(status)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn list_users_for_tenants(
    connection: &mut PgConnection,
    tenant_ids: &[Uuid],
) -> Result<Vec<UserSummary>, sqlx::Error> {
    if tenant_ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE u.tenant_id = ANY($1) \
         ORDER BY u.tenant_id ASC, \
                  CASE WHEN u.role = 'owner' THEN 0 ELSE 1 END ASC, \
                  u.created_at ASC, u.id ASC"
    );
    sqlx::query_as::<_, UserSummary>(&query)
        .bind(tenant_ids)
        .fetch_all(connection)
        .await
}

pub async fn count_tenant_members(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM users u \
         WHERE u.tenant_id = $1 \
           AND u.removed_at IS NULL \
           AND ($2::text IS NULL OR u.email ILIKE $2 OR u.display_name ILIKE $2)",
    )
    .bind(tenant_id)
    .bind(pattern)
    .fetch_one(connection)
    .await
}

pub async fn list_tenant_members(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<TenantMemberSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_as::<_, TenantMemberSummary>(
        "SELECT u.id, u.email, u.display_name, u.role, u.status, u.disabled_reason, \
                u.registered_at, u.last_login_at \
         FROM users u \
         WHERE u.tenant_id = $1 \
           AND u.removed_at IS NULL \
           AND ($2::text IS NULL OR u.email ILIKE $2 OR u.display_name ILIKE $2) \
         ORDER BY u.created_at ASC, u.id ASC \
         LIMIT $3 OFFSET $4",
    )
    .bind(tenant_id)
    .bind(pattern)
    .bind(limit)
    .bind(offset)
    .fetch_all(connection)
    .await
}

pub async fn find_tenant_member_for_update(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    member_id: Uuid,
) -> Result<Option<TenantMemberForRemoval>, sqlx::Error> {
    sqlx::query_as::<_, TenantMemberForRemoval>(
        "SELECT id, tenant_id, email, display_name, role, removed_at \
         FROM users \
         WHERE id = $1 AND tenant_id = $2 \
         FOR UPDATE",
    )
    .bind(member_id)
    .bind(tenant_id)
    .fetch_optional(connection)
    .await
}

pub async fn find_portal_user_for_password_reset(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<PortalUserForPasswordReset>, sqlx::Error> {
    sqlx::query_as::<_, PortalUserForPasswordReset>(
        "SELECT id, tenant_id, email, display_name, role, removed_at \
         FROM users \
         WHERE id = $1 \
         FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(connection)
    .await
}

pub async fn update_portal_user_password_hash(
    connection: &mut PgConnection,
    user_id: Uuid,
    password_hash: &str,
    must_change: bool,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE users SET password_hash = $2, password_must_change = $3, updated_at = now() \
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(password_hash)
    .bind(must_change)
    .execute(connection)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn mark_member_removed(
    connection: &mut PgConnection,
    member_id: Uuid,
    actor_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE users SET removed_at = now(), removed_by = $2, status = 'disabled', \
                disabled_reason = 'removed', updated_at = now() \
         WHERE id = $1",
    )
    .bind(member_id)
    .bind(actor_id)
    .execute(connection)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn revoke_user_portal_sessions(
    connection: &mut PgConnection,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE portal_sessions SET revoked_at = now() \
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn find_user(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<UserSummary>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE u.id = $1");
    sqlx::query_as::<_, UserSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn find_user_for_update(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<UserSummary>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE u.id = $1 FOR UPDATE OF u");
    sqlx::query_as::<_, UserSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn email_exists(connection: &mut PgConnection, email: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = lower($1))")
        .bind(email)
        .fetch_one(connection)
        .await
}

pub async fn insert_portal_user(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    email: &str,
    display_name: &str,
    password_hash: &str,
    role: &str,
    registered_via: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, password_hash, role, registered_via) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(role)
    .bind(registered_via)
    .fetch_one(connection)
    .await
}

pub async fn update_user(
    connection: &mut PgConnection,
    id: Uuid,
    status: &str,
    disabled_reason: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE users SET status = $2, disabled_reason = $3, updated_at = now() \
         WHERE id = $1 \
         RETURNING id",
    )
    .bind(id)
    .bind(status)
    .bind(disabled_reason)
    .fetch_optional(connection)
    .await
}

pub async fn user_referenced_by_ledger(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM quota_ledger WHERE user_id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn delete_user(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
