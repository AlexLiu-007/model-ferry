use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

#[derive(FromRow)]
pub struct InviteLookup {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub status: String,
    pub expires_at: DateTime<Utc>,
    pub tenant_name: String,
    pub tenant_status: String,
}

#[derive(FromRow)]
pub struct InviteState {
    pub id: Uuid,
    pub email: String,
    pub status: String,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct InviteSummary {
    pub id: Uuid,
    pub email: String,
    pub status: String,
    pub expires_at: DateTime<Utc>,
    pub accepted_by: Option<Uuid>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const SUMMARY_SELECT: &str = "SELECT id, email, \
     CASE WHEN status = 'pending' AND expires_at <= now() THEN 'expired' ELSE status END AS status, \
     expires_at, accepted_by, accepted_at, created_at \
     FROM tenant_member_invites";

pub async fn find_by_token_hash(
    pool: &PgPool,
    token_hash: &[u8],
) -> Result<Option<InviteLookup>, sqlx::Error> {
    sqlx::query_as::<_, InviteLookup>(
        "SELECT i.id, i.tenant_id, i.email, i.status, i.expires_at, \
                t.name AS tenant_name, t.status AS tenant_status \
         FROM tenant_member_invites i \
         JOIN tenants t ON t.id = i.tenant_id \
         WHERE i.token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

pub async fn lock_by_token_hash(
    connection: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<InviteLookup>, sqlx::Error> {
    sqlx::query_as::<_, InviteLookup>(
        "SELECT i.id, i.tenant_id, i.email, i.status, i.expires_at, \
                t.name AS tenant_name, t.status AS tenant_status \
         FROM tenant_member_invites i \
         JOIN tenants t ON t.id = i.tenant_id \
         WHERE i.token_hash = $1 \
         FOR UPDATE OF i",
    )
    .bind(token_hash)
    .fetch_optional(&mut *connection)
    .await
}

pub async fn pending_invite_exists(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    email: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenant_member_invites \
         WHERE tenant_id = $1 AND lower(email) = lower($2) \
           AND status = 'pending' AND expires_at > now())",
    )
    .bind(tenant_id)
    .bind(email)
    .fetch_one(&mut *connection)
    .await
}

pub async fn insert_invite(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    email: &str,
    token_hash: &[u8],
    invited_by: Uuid,
    expires_at: DateTime<Utc>,
) -> Result<(Uuid, DateTime<Utc>), sqlx::Error> {
    sqlx::query_as::<_, (Uuid, DateTime<Utc>)>(
        "INSERT INTO tenant_member_invites (tenant_id, email, token_hash, invited_by, expires_at) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, expires_at",
    )
    .bind(tenant_id)
    .bind(email)
    .bind(token_hash)
    .bind(invited_by)
    .bind(expires_at)
    .fetch_one(&mut *connection)
    .await
}

pub async fn find_for_tenant_for_update(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    invite_id: Uuid,
) -> Result<Option<InviteState>, sqlx::Error> {
    sqlx::query_as::<_, InviteState>(
        "SELECT id, email, status FROM tenant_member_invites \
         WHERE id = $1 AND tenant_id = $2 \
         FOR UPDATE",
    )
    .bind(invite_id)
    .bind(tenant_id)
    .fetch_optional(&mut *connection)
    .await
}

pub async fn revoke_invite(
    connection: &mut PgConnection,
    invite_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query_scalar::<_, Uuid>(
        "UPDATE tenant_member_invites SET status = 'revoked' \
         WHERE id = $1 AND status IN ('pending', 'expired') \
         RETURNING id",
    )
    .bind(invite_id)
    .fetch_optional(&mut *connection)
    .await?;
    Ok(updated.is_some())
}

pub async fn accept_invite(
    connection: &mut PgConnection,
    invite_id: Uuid,
    accepted_by: Uuid,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query_scalar::<_, Uuid>(
        "UPDATE tenant_member_invites \
         SET status = 'accepted', accepted_by = $2, accepted_at = now() \
         WHERE id = $1 AND status = 'pending' AND expires_at > now() \
         RETURNING id",
    )
    .bind(invite_id)
    .bind(accepted_by)
    .fetch_optional(&mut *connection)
    .await?;
    Ok(updated.is_some())
}

pub async fn count_invites(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM tenant_member_invites \
         WHERE tenant_id = $1 \
           AND ($2::text IS NULL OR \
                (CASE WHEN status = 'pending' AND expires_at <= now() THEN 'expired' ELSE status END) = $2)",
    )
    .bind(tenant_id)
    .bind(status)
    .fetch_one(&mut *connection)
    .await
}

pub async fn list_invites(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<InviteSummary>, sqlx::Error> {
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE tenant_id = $1 \
           AND ($2::text IS NULL OR \
                (CASE WHEN status = 'pending' AND expires_at <= now() THEN 'expired' ELSE status END) = $2) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, InviteSummary>(&query)
        .bind(tenant_id)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(&mut *connection)
        .await
}
