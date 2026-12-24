use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct GroupSummary {
    pub id: Uuid,
    pub name: String,
    pub multiplier_bp: i32,
    pub description: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewGroup<'a> {
    pub name: &'a str,
    pub multiplier_bp: i32,
    pub description: &'a str,
    pub status: &'a str,
}

pub struct GroupUpdate<'a> {
    pub name: Option<&'a str>,
    pub multiplier_bp: Option<i32>,
    pub description: Option<&'a str>,
    pub status: Option<&'a str>,
}

const SUMMARY_COLUMNS: &str =
    "g.id, g.name, g.multiplier_bp, g.description, g.status, g.created_at, g.updated_at";

pub async fn count_groups(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM groups g \
         WHERE ($1::text IS NULL OR g.name ILIKE $1 OR g.description ILIKE $1) \
           AND ($2::text IS NULL OR g.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_groups(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<GroupSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM groups g \
         WHERE ($1::text IS NULL OR g.name ILIKE $1 OR g.description ILIKE $1) \
           AND ($2::text IS NULL OR g.status = $2) \
         ORDER BY g.created_at DESC, g.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, GroupSummary>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_group(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<GroupSummary>, sqlx::Error> {
    let query = format!("SELECT {SUMMARY_COLUMNS} FROM groups g WHERE g.id = $1");
    sqlx::query_as::<_, GroupSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_group(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM groups WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn name_exists_for_other_group(
    connection: &mut PgConnection,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM groups \
         WHERE lower(name) = lower($1) AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_group(
    connection: &mut PgConnection,
    group: &NewGroup<'_>,
) -> Result<GroupSummary, sqlx::Error> {
    sqlx::query_as::<_, GroupSummary>(
        "INSERT INTO groups (name, multiplier_bp, description, status) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, name, multiplier_bp, description, status, created_at, updated_at",
    )
    .bind(group.name)
    .bind(group.multiplier_bp)
    .bind(group.description)
    .bind(group.status)
    .fetch_one(connection)
    .await
}

pub async fn update_group(
    connection: &mut PgConnection,
    id: Uuid,
    update: &GroupUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE groups SET \
            name = COALESCE($2, name), \
            multiplier_bp = COALESCE($3, multiplier_bp), \
            description = COALESCE($4, description), \
            status = COALESCE($5, status), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.multiplier_bp)
    .bind(update.description)
    .bind(update.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_group(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM groups WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
