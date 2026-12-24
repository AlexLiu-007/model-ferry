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
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

const SUMMARY_SELECT: &str = "SELECT u.id, u.tenant_id, t.name AS tenant_name, u.email, \
     u.display_name, u.status, u.created_at, u.updated_at \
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

pub async fn find_tenant_name(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM tenants WHERE id = $1")
        .bind(tenant_id)
        .fetch_optional(connection)
        .await
}

pub async fn email_exists_for_other_user(
    connection: &mut PgConnection,
    id: Uuid,
    email: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE id <> $1 AND lower(email) = lower($2))",
    )
    .bind(id)
    .bind(email)
    .fetch_one(connection)
    .await
}

pub async fn insert_user(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    email: &str,
    display_name: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (lower(email)) DO NOTHING \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(email)
    .bind(display_name)
    .fetch_optional(connection)
    .await
}

pub async fn update_user(
    connection: &mut PgConnection,
    id: Uuid,
    email: Option<&str>,
    display_name: Option<&str>,
    status: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE users SET \
            email = COALESCE($2, email), \
            display_name = COALESCE($3, display_name), \
            status = COALESCE($4, status), \
            updated_at = now() \
         WHERE id = $1 \
         RETURNING id",
    )
    .bind(id)
    .bind(email)
    .bind(display_name)
    .bind(status)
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
