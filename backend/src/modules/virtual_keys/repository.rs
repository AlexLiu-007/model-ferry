use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct KeySummary {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub status: String,
    pub approval_status: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_by_role: String,
    pub assigned_user_id: Option<Uuid>,
    pub assigned_user_name: Option<String>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub secret_available: bool,
}

#[derive(Clone, Debug, FromRow)]
pub struct KeyCreatedRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub created_by: Uuid,
    pub assigned_user_id: Option<Uuid>,
    pub name: String,
    pub key_prefix: String,
    pub status: String,
    pub approval_status: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow)]
pub struct KeySecretRow {
    pub created_by: Uuid,
    pub assigned_user_id: Option<Uuid>,
    pub name: String,
    pub key_prefix: String,
    pub key_ciphertext: Option<String>,
}

#[derive(Clone, Debug, FromRow)]
pub struct KeyState {
    pub id: Uuid,
    pub created_by: Uuid,
    pub created_by_role: String,
    pub assigned_user_id: Option<Uuid>,
    pub name: String,
    pub key_prefix: String,
    pub status: String,
    pub approval_status: String,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub disabled_at: Option<DateTime<Utc>>,
}

const SUMMARY_SELECT: &str = "SELECT k.id, k.name, k.key_prefix, (k.key_ciphertext IS NOT NULL AND k.key_ciphertext <> '') AS secret_available, \
            k.status, k.approval_status, \
            k.reviewed_by, k.reviewed_at, k.allowed_models, \
            k.rpm_limit, k.tpm_limit, \
            k.created_by, creator.display_name AS created_by_name, creator.role AS created_by_role, \
            k.assigned_user_id, \
            assignee.display_name AS assigned_user_name, k.last_used_at, \
            k.created_at, k.updated_at \
     FROM virtual_keys k \
     JOIN users creator ON creator.id = k.created_by \
     LEFT JOIN users assignee ON assignee.id = k.assigned_user_id";

const KEY_STATE_SELECT: &str = "SELECT k.id, k.created_by, creator.role AS created_by_role, \
            k.assigned_user_id, k.name, k.key_prefix, k.status, k.approval_status, \
            k.allowed_models, k.rpm_limit, k.tpm_limit, k.disabled_at \
     FROM virtual_keys k \
     JOIN users creator ON creator.id = k.created_by";

pub async fn lock_tenant(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM tenants WHERE id = $1 FOR UPDATE")
        .bind(tenant_id)
        .fetch_optional(connection)
        .await
}

pub async fn tenant_exists(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM tenants WHERE id = $1)")
        .bind(tenant_id)
        .fetch_one(connection)
        .await
}

pub async fn user_belongs_to_tenant(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND tenant_id = $2)")
        .bind(user_id)
        .bind(tenant_id)
        .fetch_one(connection)
        .await
}

pub async fn count_keys(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    status: Option<&str>,
    keyword_pattern: Option<&str>,
    viewer: Option<Uuid>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM virtual_keys k \
         WHERE k.tenant_id = $1 \
           AND ($2::text IS NULL OR k.status = $2) \
           AND ($3::text IS NULL OR k.name ILIKE $3 OR k.key_prefix ILIKE $3) \
           AND ($4::uuid IS NULL OR k.created_by = $4 OR k.assigned_user_id = $4)",
    )
    .bind(tenant_id)
    .bind(status)
    .bind(keyword_pattern)
    .bind(viewer)
    .fetch_one(connection)
    .await
}

pub async fn list_keys(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    status: Option<&str>,
    keyword_pattern: Option<&str>,
    viewer: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<KeySummary>, sqlx::Error> {
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE k.tenant_id = $1 \
           AND ($2::text IS NULL OR k.status = $2) \
           AND ($3::text IS NULL OR k.name ILIKE $3 OR k.key_prefix ILIKE $3) \
           AND ($4::uuid IS NULL OR k.created_by = $4 OR k.assigned_user_id = $4) \
         ORDER BY k.created_at DESC, k.id DESC LIMIT $5 OFFSET $6"
    );
    sqlx::query_as::<_, KeySummary>(&query)
        .bind(tenant_id)
        .bind(status)
        .bind(keyword_pattern)
        .bind(viewer)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_key_summary(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    key_id: Uuid,
) -> Result<Option<KeySummary>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE k.tenant_id = $1 AND k.id = $2");
    sqlx::query_as::<_, KeySummary>(&query)
        .bind(tenant_id)
        .bind(key_id)
        .fetch_optional(connection)
        .await
}

pub async fn find_key_for_update(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    key_id: Uuid,
) -> Result<Option<KeyState>, sqlx::Error> {
    let query = format!(
        "{KEY_STATE_SELECT} \
         WHERE k.id = $1 AND k.tenant_id = $2 FOR UPDATE OF k"
    );
    sqlx::query_as::<_, KeyState>(&query)
        .bind(key_id)
        .bind(tenant_id)
        .fetch_optional(connection)
        .await
}

pub async fn find_key_secret(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    key_id: Uuid,
) -> Result<Option<KeySecretRow>, sqlx::Error> {
    sqlx::query_as::<_, KeySecretRow>(
        "SELECT created_by, assigned_user_id, name, key_prefix, key_ciphertext \
         FROM virtual_keys WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(key_id)
    .fetch_optional(connection)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_key(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    created_by: Uuid,
    assigned_user_id: Option<Uuid>,
    name: &str,
    key_hash: &[u8],
    key_prefix: &str,
    key_ciphertext: Option<&str>,
    allowed_models: &[String],
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
    approval_status: &str,
) -> Result<KeyCreatedRow, sqlx::Error> {
    sqlx::query_as::<_, KeyCreatedRow>(
        "INSERT INTO virtual_keys \
         (tenant_id, created_by, assigned_user_id, name, key_hash, key_prefix, key_ciphertext, status, approval_status, allowed_models, rpm_limit, tpm_limit) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8, $9, $10, $11) \
         RETURNING id, tenant_id, created_by, assigned_user_id, name, key_prefix, status, approval_status, reviewed_by, reviewed_at, allowed_models, rpm_limit, tpm_limit, created_at",
    )
    .bind(tenant_id)
    .bind(created_by)
    .bind(assigned_user_id)
    .bind(name)
    .bind(key_hash)
    .bind(key_prefix)
    .bind(key_ciphertext)
    .bind(approval_status)
    .bind(allowed_models)
    .bind(rpm_limit)
    .bind(tpm_limit)
    .fetch_one(connection)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_key(
    connection: &mut PgConnection,
    key_id: Uuid,
    name: &str,
    status: &str,
    assigned_user_id: Option<Uuid>,
    disabled_at: Option<DateTime<Utc>>,
    allowed_models: &[String],
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE virtual_keys \
         SET name = $2, status = $3, assigned_user_id = $4, disabled_at = $5, \
             allowed_models = $6, rpm_limit = $7, tpm_limit = $8, updated_at = now() \
         WHERE id = $1",
    )
    .bind(key_id)
    .bind(name)
    .bind(status)
    .bind(assigned_user_id)
    .bind(disabled_at)
    .bind(allowed_models)
    .bind(rpm_limit)
    .bind(tpm_limit)
    .execute(connection)
    .await
    .map(|_| ())
}

pub async fn set_approval(
    connection: &mut PgConnection,
    key_id: Uuid,
    approval_status: &str,
    reviewer_id: Uuid,
    reviewed_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE virtual_keys \
         SET approval_status = $2, reviewed_by = $3, reviewed_at = $4, updated_at = now() \
         WHERE id = $1",
    )
    .bind(key_id)
    .bind(approval_status)
    .bind(reviewer_id)
    .bind(reviewed_at)
    .execute(connection)
    .await
    .map(|_| ())
}

pub async fn active_model_names(
    connection: &mut PgConnection,
    lower_names: &[String],
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT name FROM model_aliases \
         WHERE status = 'active' AND lower(name) = ANY($1)",
    )
    .bind(lower_names)
    .fetch_all(connection)
    .await
}

pub async fn delete_key(connection: &mut PgConnection, key_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM virtual_keys WHERE id = $1")
        .bind(key_id)
        .execute(connection)
        .await
        .map(|_| ())
}
