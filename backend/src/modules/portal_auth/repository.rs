use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(FromRow)]
pub struct PortalLoginRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub password_hash: Option<String>,
    pub password_expires_at: Option<DateTime<Utc>>,
    pub password_must_change: bool,
    pub removed_at: Option<DateTime<Utc>>,
    pub tenant_name: String,
    pub tenant_slug: String,
    pub tenant_status: String,
}

#[derive(FromRow)]
pub struct PortalSessionRow {
    pub session_id: Uuid,
    pub token_jti: String,
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub user_status: String,
    pub password_expires_at: Option<DateTime<Utc>>,
    pub password_must_change: bool,
    pub removed_at: Option<DateTime<Utc>>,
    pub tenant_name: String,
    pub tenant_slug: String,
    pub tenant_status: String,
    pub tenant_contact_email: Option<String>,
    pub tenant_contact_phone: Option<String>,
    pub tenant_rpm_limit: Option<i64>,
    pub tenant_tpm_limit: Option<i64>,
}

#[derive(FromRow)]
pub struct PortalTenantProfileRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub status: String,
    pub contact_email: Option<String>,
    pub contact_phone: Option<String>,
}

pub struct NewPortalSession {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_jti: String,
    pub expires_at: DateTime<Utc>,
}

pub async fn find_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<PortalLoginRecord>, sqlx::Error> {
    sqlx::query_as::<_, PortalLoginRecord>(
        "SELECT u.id, u.tenant_id, u.email, u.display_name, u.role, u.status, u.password_hash, \
                u.password_expires_at, u.password_must_change, u.removed_at, \
                t.name AS tenant_name, t.slug AS tenant_slug, t.status AS tenant_status \
         FROM users u JOIN tenants t ON t.id = u.tenant_id \
         WHERE lower(u.email) = lower($1) \
         LIMIT 1",
    )
    .bind(email)
    .fetch_optional(pool)
    .await
}

pub async fn find_user_password_hash(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map(|row| row.flatten())
}

pub async fn find_session(
    pool: &PgPool,
    token_jti: &str,
    user_id: Uuid,
) -> Result<Option<PortalSessionRow>, sqlx::Error> {
    sqlx::query_as::<_, PortalSessionRow>(
        "SELECT s.id AS session_id, s.token_jti, u.id AS user_id, u.tenant_id, u.email, \
                u.display_name, u.role, u.status AS user_status, u.password_expires_at, \
                u.password_must_change, u.removed_at, t.name AS tenant_name, \
                t.slug AS tenant_slug, t.status AS tenant_status, \
                t.contact_email AS tenant_contact_email, \
                t.contact_phone AS tenant_contact_phone, \
                trl.rpm_limit AS tenant_rpm_limit, \
                trl.tpm_limit AS tenant_tpm_limit \
         FROM portal_sessions s \
         JOIN users u ON u.id = s.user_id \
         JOIN tenants t ON t.id = u.tenant_id \
         LEFT JOIN LATERAL ( \
             SELECT rpm_limit, tpm_limit FROM tenant_rate_limits \
             WHERE tenant_id = t.id AND alias_id IS NULL \
             LIMIT 1 \
         ) trl ON TRUE \
         WHERE s.token_jti = $1 AND s.user_id = $2 \
           AND s.revoked_at IS NULL AND s.expires_at > now() \
         LIMIT 1",
    )
    .bind(token_jti)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_tenant_profile_for_update(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
) -> Result<Option<PortalTenantProfileRow>, sqlx::Error> {
    sqlx::query_as::<_, PortalTenantProfileRow>(
        "SELECT id, name, slug, status, contact_email, contact_phone \
         FROM tenants WHERE id = $1 FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_optional(connection)
    .await
}

pub async fn update_tenant_profile(
    connection: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    name: &str,
    slug: &str,
    contact_email: Option<&str>,
    contact_phone: Option<&str>,
) -> Result<PortalTenantProfileRow, sqlx::Error> {
    sqlx::query_as::<_, PortalTenantProfileRow>(
        "UPDATE tenants SET name = $2, slug = $3, contact_email = $4, \
                contact_phone = $5, updated_at = now() \
         WHERE id = $1 \
         RETURNING id, name, slug, status, contact_email, contact_phone",
    )
    .bind(tenant_id)
    .bind(name)
    .bind(slug)
    .bind(contact_email)
    .bind(contact_phone)
    .fetch_one(connection)
    .await
}

pub async fn login_locked_until(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT locked_until FROM users \
         WHERE id = $1 AND locked_until IS NOT NULL AND locked_until > now()",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn record_login_failure(
    pool: &PgPool,
    user_id: Uuid,
    max_attempts: i32,
    lockout_seconds: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE users SET \
            failed_login_attempts = CASE \
                WHEN locked_until IS NOT NULL AND locked_until <= now() THEN 1 \
                ELSE failed_login_attempts + 1 END, \
            locked_until = CASE \
                WHEN (CASE WHEN locked_until IS NOT NULL AND locked_until <= now() THEN 1 ELSE failed_login_attempts + 1 END) >= $2 \
                THEN now() + make_interval(secs => $3) \
                ELSE NULL END \
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(max_attempts)
    .bind(lockout_seconds)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn clear_login_failures(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET failed_login_attempts = 0, locked_until = NULL WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn create_session_with_audit(
    pool: &PgPool,
    session: &NewPortalSession,
    audit: &AuditEntry<'_>,
) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query(
        "INSERT INTO portal_sessions (id, user_id, token_jti, expires_at, revoked_at) \
         VALUES ($1, $2, $3, $4, NULL)",
    )
    .bind(session.id)
    .bind(session.user_id)
    .bind(&session.token_jti)
    .bind(session.expires_at)
    .execute(&mut *transaction)
    .await?;
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(session.user_id)
        .execute(&mut *transaction)
        .await?;
    insert_audit_on(&mut transaction, audit).await?;
    transaction.commit().await
}

pub async fn update_password_with_audit(
    pool: &PgPool,
    user_id: Uuid,
    password_hash: &str,
    audit: &AuditEntry<'_>,
) -> Result<bool, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE users SET password_hash = $2, password_must_change = false, updated_at = now() \
             WHERE id = $1",
    )
    .bind(user_id)
    .bind(password_hash)
    .execute(&mut *transaction)
    .await?;
    if updated.rows_affected() != 1 {
        transaction.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "UPDATE portal_sessions SET revoked_at = now() \
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *transaction)
    .await?;
    insert_audit_on(&mut transaction, audit).await?;
    transaction.commit().await?;
    Ok(true)
}

pub type PortalSessionListRow = (
    Uuid,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<String>,
);

pub async fn list_active_sessions(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<PortalSessionListRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, created_at, expires_at, token_jti FROM portal_sessions \
         WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > now() \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn revoke_session_by_id(
    pool: &PgPool,
    user_id: Uuid,
    session_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE portal_sessions SET revoked_at = now() \
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > now()",
    )
    .bind(session_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn revoke_other_sessions(
    pool: &PgPool,
    user_id: Uuid,
    keep_token_jti: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE portal_sessions SET revoked_at = now() \
         WHERE user_id = $1 AND token_jti IS DISTINCT FROM $2 \
           AND revoked_at IS NULL AND expires_at > now()",
    )
    .bind(user_id)
    .bind(keep_token_jti)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

pub async fn revoke_session_with_audit(
    pool: &PgPool,
    token_jti: &str,
    audit: &AuditEntry<'_>,
) -> Result<bool, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let revoked = sqlx::query_scalar::<_, Uuid>(
        "UPDATE portal_sessions SET revoked_at = now() \
         WHERE token_jti = $1 AND revoked_at IS NULL AND expires_at > now() \
         RETURNING user_id",
    )
    .bind(token_jti)
    .fetch_optional(&mut *transaction)
    .await?;
    if revoked.is_none() {
        transaction.rollback().await?;
        return Ok(false);
    }
    insert_audit_on(&mut transaction, audit).await?;
    transaction.commit().await?;
    Ok(true)
}
