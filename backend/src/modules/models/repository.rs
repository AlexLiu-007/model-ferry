use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct ModelAliasSummary {
    pub id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub description: String,
    pub status: String,
    pub target_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct PortalModelSummary {
    pub id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub description: String,
}

pub struct NewModelAlias<'a> {
    pub name: &'a str,
    pub owned_by: &'a str,
    pub description: &'a str,
    pub status: &'a str,
}

pub struct ModelAliasUpdate<'a> {
    pub name: Option<&'a str>,
    pub owned_by: Option<&'a str>,
    pub description: Option<&'a str>,
    pub status: Option<&'a str>,
}

const SUMMARY_COLUMNS: &str = "a.id, a.name, a.owned_by, a.description, a.status, \
     (SELECT count(*) FROM route_targets t WHERE t.alias_id = a.id) AS target_count, \
     a.created_at, a.updated_at";

pub async fn count_model_aliases(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM model_aliases a \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR a.owned_by ILIKE $1) \
           AND ($2::text IS NULL OR a.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_model_aliases(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ModelAliasSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM model_aliases a \
         WHERE ($1::text IS NULL OR a.name ILIKE $1 OR a.owned_by ILIKE $1) \
           AND ($2::text IS NULL OR a.status = $2) \
         ORDER BY a.created_at DESC, a.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, ModelAliasSummary>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn list_active_portal_models(
    connection: &mut PgConnection,
) -> Result<Vec<PortalModelSummary>, sqlx::Error> {
    sqlx::query_as::<_, PortalModelSummary>(
        "SELECT a.id, a.name, a.owned_by, a.description \
         FROM model_aliases a \
         WHERE a.status = 'active' \
         ORDER BY a.name ASC, a.id ASC",
    )
    .fetch_all(connection)
    .await
}

pub async fn find_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ModelAliasSummary>, sqlx::Error> {
    let query = format!("SELECT {SUMMARY_COLUMNS} FROM model_aliases a WHERE a.id = $1");
    sqlx::query_as::<_, ModelAliasSummary>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM model_aliases WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn name_exists_for_other_alias(
    connection: &mut PgConnection,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM model_aliases \
         WHERE lower(name) = lower($1) AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_model_alias(
    connection: &mut PgConnection,
    alias: &NewModelAlias<'_>,
) -> Result<ModelAliasSummary, sqlx::Error> {
    sqlx::query_as::<_, ModelAliasSummary>(
        "INSERT INTO model_aliases (name, owned_by, description, status) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, name, owned_by, description, status, 0::bigint AS target_count, \
                   created_at, updated_at",
    )
    .bind(alias.name)
    .bind(alias.owned_by)
    .bind(alias.description)
    .bind(alias.status)
    .fetch_one(connection)
    .await
}

pub async fn update_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ModelAliasUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_aliases SET \
            name = COALESCE($2, name), \
            owned_by = COALESCE($3, owned_by), \
            description = COALESCE($4, description), \
            status = COALESCE($5, status), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.owned_by)
    .bind(update.description)
    .bind(update.status)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn reference_counts(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT (SELECT count(*) FROM route_targets WHERE alias_id = $1), \
                (SELECT count(*) FROM model_prices WHERE alias_id = $1)",
    )
    .bind(id)
    .fetch_one(connection)
    .await
}

pub async fn delete_model_alias(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM model_aliases WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
