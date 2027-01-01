use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

const SEED_LOCK_KEY: i64 = 0x4D46_4155_5448_0001;

#[derive(Clone, FromRow)]
pub struct AdminUser {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub password_hash: String,
    pub password_expires_at: Option<DateTime<Utc>>,
    pub password_must_change: bool,
}

#[derive(FromRow)]
pub struct ActiveSession {
    pub session_id: Uuid,
    pub session_admin_user_id: Uuid,
    pub token_jti: String,
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub password_hash: String,
    pub password_expires_at: Option<DateTime<Utc>>,
    pub password_must_change: bool,
}

impl ActiveSession {
    pub fn into_user(self) -> AdminUser {
        AdminUser {
            id: self.id,
            username: self.username,
            email: self.email,
            display_name: self.display_name,
            role: self.role,
            status: self.status,
            created_at: self.created_at,
            updated_at: self.updated_at,
            password_hash: self.password_hash,
            password_expires_at: self.password_expires_at,
            password_must_change: self.password_must_change,
        }
    }
}

pub struct NewSession {
    pub id: Uuid,
    pub admin_user_id: Uuid,
    pub token_jti: String,
    pub expires_at: DateTime<Utc>,
}

pub struct AuditEntry<'a> {
    pub actor_type: &'a str,
    pub actor_id: Option<Uuid>,
    pub action: &'a str,
    pub target_type: &'a str,
    pub target_id: Option<String>,
    pub detail: Value,
    pub request_id: Option<&'a str>,
    pub ip_address: Option<IpAddr>,
}

pub async fn find_user_by_identifier(
    pool: &PgPool,
    identifier: &str,
) -> Result<Option<AdminUser>, sqlx::Error> {
    sqlx::query_as::<_, AdminUser>(
        "SELECT id, username, email, display_name, role, status, created_at, updated_at, password_hash, \
                password_expires_at, password_must_change \
         FROM admin_users \
         WHERE username = $1 OR lower(email) = lower($1) \
         ORDER BY CASE WHEN username = $1 THEN 0 ELSE 1 END, created_at ASC \
         LIMIT 1",
    )
    .bind(identifier)
    .fetch_optional(pool)
    .await
}

pub async fn find_active_session(
    pool: &PgPool,
    token_jti: &str,
) -> Result<Option<ActiveSession>, sqlx::Error> {
    sqlx::query_as::<_, ActiveSession>(
        "SELECT s.id AS session_id, s.admin_user_id AS session_admin_user_id, s.token_jti, \
                u.id, u.username, u.email, u.display_name, u.role, u.status, u.created_at, u.updated_at, \
                u.password_hash, u.password_expires_at, u.password_must_change \
         FROM admin_sessions s \
         JOIN admin_users u ON u.id = s.admin_user_id \
         WHERE s.token_jti = $1 AND s.revoked_at IS NULL AND s.expires_at > now() \
           AND u.status = 'active' \
         LIMIT 1",
    )
    .bind(token_jti)
    .fetch_optional(pool)
    .await
}

pub async fn insert_audit(pool: &PgPool, entry: &AuditEntry<'_>) -> Result<(), sqlx::Error> {
    let mut connection = pool.acquire().await?;
    insert_audit_on(&mut connection, entry).await
}

pub(crate) async fn insert_audit_on(
    connection: &mut PgConnection,
    entry: &AuditEntry<'_>,
) -> Result<(), sqlx::Error> {
    let detail = entry.detail.to_string();
    let ip_address = entry.ip_address.map(|ip| ip.to_string());
    sqlx::query(
        "INSERT INTO audit_logs \
         (actor_type, actor_id, action, target_type, target_id, detail, request_id, ip_address) \
         VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7, CAST($8::text AS inet))",
    )
    .bind(entry.actor_type)
    .bind(entry.actor_id)
    .bind(entry.action)
    .bind(entry.target_type)
    .bind(entry.target_id.as_deref())
    .bind(detail)
    .bind(entry.request_id)
    .bind(ip_address)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn insert_credential_challenge(
    pool: &PgPool,
    challenge_hash: &[u8],
    purpose: &str,
    key_id: &str,
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM credential_challenges WHERE expires_at < now() - interval '5 minutes'",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO credential_challenges (challenge_hash, purpose, key_id, expires_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(challenge_hash)
    .bind(purpose)
    .bind(key_id)
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn consume_credential_challenge(
    pool: &PgPool,
    challenge_hash: &[u8],
    purpose: &str,
    key_id: &str,
) -> Result<bool, sqlx::Error> {
    let consumed = sqlx::query_scalar::<_, Vec<u8>>(
        "UPDATE credential_challenges SET used_at = now() \
         WHERE challenge_hash = $1 AND purpose = $2 AND key_id = $3 \
           AND used_at IS NULL AND expires_at > now() \
         RETURNING challenge_hash",
    )
    .bind(challenge_hash)
    .bind(purpose)
    .bind(key_id)
    .fetch_optional(pool)
    .await?;
    Ok(consumed.is_some())
}

pub async fn create_session_with_audit(
    pool: &PgPool,
    session: &NewSession,
    audit: &AuditEntry<'_>,
) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query(
        "INSERT INTO admin_sessions (id, admin_user_id, token_jti, expires_at, revoked_at) \
         VALUES ($1, $2, $3, $4, NULL)",
    )
    .bind(session.id)
    .bind(session.admin_user_id)
    .bind(&session.token_jti)
    .bind(session.expires_at)
    .execute(&mut *transaction)
    .await?;
    insert_audit_on(&mut transaction, audit).await?;
    transaction.commit().await
}

pub async fn revoke_session_with_audit(
    pool: &PgPool,
    token_jti: &str,
    audit: &AuditEntry<'_>,
) -> Result<bool, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let revoked = sqlx::query_scalar::<_, Uuid>(
        "UPDATE admin_sessions SET revoked_at = now() \
         WHERE token_jti = $1 AND revoked_at IS NULL AND expires_at > now() \
         RETURNING admin_user_id",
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

pub async fn admin_users_exist(pool: &PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM admin_users)")
        .fetch_one(pool)
        .await
}

pub async fn initialize_super_admin_if_empty(
    pool: &PgPool,
    username: &str,
    email: &str,
    display_name: &str,
    role: &str,
    password_hash: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEED_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM admin_users)")
        .fetch_one(&mut *transaction)
        .await?;
    if exists {
        transaction.rollback().await?;
        return Ok(None);
    }
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users \
         (username, password_hash, display_name, role, status, email) \
         VALUES ($1, $2, $3, $4, 'active', $5) \
         RETURNING id",
    )
    .bind(username)
    .bind(password_hash)
    .bind(display_name)
    .bind(role)
    .bind(email)
    .fetch_one(&mut *transaction)
    .await?;
    let detail = serde_json::json!({
        "source": "auto_init",
        "username": username,
        "email": email,
    });
    let audit = AuditEntry {
        actor_type: "system",
        actor_id: None,
        action: "admin_seeded",
        target_type: "admin_user",
        target_id: Some(user_id.to_string()),
        detail,
        request_id: None,
        ip_address: None,
    };
    insert_audit_on(&mut transaction, &audit).await?;
    transaction.commit().await?;
    Ok(Some(user_id))
}
