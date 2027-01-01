use crate::modules::admin_users::validation::BUILT_IN_ADMIN_USERNAME;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct AdminUserSummary {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewAdminUser<'a> {
    pub username: &'a str,
    pub email: &'a str,
    pub display_name: &'a str,
    pub role: &'a str,
    pub password_hash: &'a str,
}

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub async fn count_admin_users(
    connection: &mut PgConnection,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM admin_users \
         WHERE username <> $1 \
           AND ($2::text IS NULL OR username ILIKE $2 OR email ILIKE $2 \
                OR display_name ILIKE $2)",
    )
    .bind(BUILT_IN_ADMIN_USERNAME)
    .bind(pattern)
    .fetch_one(connection)
    .await
}

pub async fn list_admin_users(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminUserSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_as::<_, AdminUserSummary>(
        "SELECT id, username, email, display_name, role, status, created_at, updated_at \
         FROM admin_users \
         WHERE username <> $1 \
           AND ($2::text IS NULL OR username ILIKE $2 OR email ILIKE $2 \
                OR display_name ILIKE $2) \
         ORDER BY created_at DESC, id ASC \
         LIMIT $3 OFFSET $4",
    )
    .bind(BUILT_IN_ADMIN_USERNAME)
    .bind(pattern)
    .bind(limit)
    .bind(offset)
    .fetch_all(connection)
    .await
}

pub async fn username_or_email_exists(
    connection: &mut PgConnection,
    username: &str,
    email: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM admin_users \
         WHERE username = $1 OR lower(email) = lower($2))",
    )
    .bind(username)
    .bind(email)
    .fetch_one(connection)
    .await
}

pub async fn email_exists_for_other_user(
    connection: &mut PgConnection,
    id: Uuid,
    email: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM admin_users \
         WHERE id <> $1 AND lower(email) = lower($2))",
    )
    .bind(id)
    .bind(email)
    .fetch_one(connection)
    .await
}

pub async fn insert_admin_user(
    connection: &mut PgConnection,
    user: &NewAdminUser<'_>,
) -> Result<AdminUserSummary, sqlx::Error> {
    sqlx::query_as::<_, AdminUserSummary>(
        "INSERT INTO admin_users \
         (username, email, display_name, role, status, password_hash) \
         VALUES ($1, $2, $3, $4, 'active', $5) \
         RETURNING id, username, email, display_name, role, status, created_at, updated_at",
    )
    .bind(user.username)
    .bind(user.email)
    .bind(user.display_name)
    .bind(user.role)
    .bind(user.password_hash)
    .fetch_one(connection)
    .await
}

pub async fn find_admin_user_for_update(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<AdminUserSummary>, sqlx::Error> {
    sqlx::query_as::<_, AdminUserSummary>(
        "SELECT id, username, email, display_name, role, status, created_at, updated_at \
         FROM admin_users WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(connection)
    .await
}

pub async fn update_admin_user(
    connection: &mut PgConnection,
    id: Uuid,
    display_name: Option<&str>,
    email: Option<&str>,
    role: Option<&str>,
    status: Option<&str>,
) -> Result<AdminUserSummary, sqlx::Error> {
    sqlx::query_as::<_, AdminUserSummary>(
        "UPDATE admin_users SET \
            display_name = COALESCE($2, display_name), \
            email = COALESCE($3, email), \
            role = COALESCE($4, role), \
            status = COALESCE($5, status), \
            updated_at = now() \
         WHERE id = $1 \
         RETURNING id, username, email, display_name, role, status, created_at, updated_at",
    )
    .bind(id)
    .bind(display_name)
    .bind(email)
    .bind(role)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn update_password_hash(
    connection: &mut PgConnection,
    id: Uuid,
    password_hash: &str,
    must_change: bool,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE admin_users SET password_hash = $2, password_must_change = $3, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(password_hash)
    .bind(must_change)
    .execute(&mut *connection)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn revoke_all_sessions(
    connection: &mut PgConnection,
    admin_user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let result =
        sqlx::query("UPDATE admin_sessions SET revoked_at = now() WHERE admin_user_id = $1 AND revoked_at IS NULL")
            .bind(admin_user_id)
            .execute(&mut *connection)
            .await?;
    Ok(result.rows_affected())
}

pub async fn revoke_other_sessions(
    connection: &mut PgConnection,
    admin_user_id: Uuid,
    keep_session_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE admin_sessions SET revoked_at = now() \
         WHERE admin_user_id = $1 AND id <> $2 AND revoked_at IS NULL",
    )
    .bind(admin_user_id)
    .bind(keep_session_id)
    .execute(&mut *connection)
    .await?;
    Ok(result.rows_affected())
}

pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.code())
        .is_some_and(|code| code.as_ref() == "23505")
}
