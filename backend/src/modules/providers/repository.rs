use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct ProviderSummary {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub remark: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ProviderRow {
    id: Uuid,
    code: String,
    name: String,
    status: String,
    remark: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl ProviderRow {
    fn into_summary(self) -> ProviderSummary {
        ProviderSummary {
            id: self.id,
            code: self.code,
            name: self.name,
            status: self.status,
            remark: self.remark,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

pub struct NewProvider<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub status: &'a str,
    pub remark: &'a str,
}

pub struct ProviderUpdate<'a> {
    pub name: Option<&'a str>,
    pub status: Option<&'a str>,
    pub remark: Option<&'a str>,
}

const SUMMARY_COLUMNS: &str =
    "p.id, p.code, p.name, p.status, p.remark, p.created_at, p.updated_at";

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub async fn count_providers(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM providers p \
         WHERE ($1::text IS NULL OR p.name ILIKE $1 OR p.code ILIKE $1) \
           AND ($2::text IS NULL OR p.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_providers(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ProviderSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM providers p \
         WHERE ($1::text IS NULL OR p.name ILIKE $1 OR p.code ILIKE $1) \
           AND ($2::text IS NULL OR p.status = $2) \
         ORDER BY p.created_at DESC, p.id DESC \
         LIMIT $3 OFFSET $4"
    );
    let rows = sqlx::query_as::<_, ProviderRow>(&query)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await?;
    Ok(rows.into_iter().map(ProviderRow::into_summary).collect())
}

pub async fn find_provider(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ProviderSummary>, sqlx::Error> {
    let query = format!("SELECT {SUMMARY_COLUMNS} FROM providers p WHERE p.id = $1");
    let row = sqlx::query_as::<_, ProviderRow>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await?;
    Ok(row.map(ProviderRow::into_summary))
}

pub async fn lock_provider(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM providers WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn code_exists(connection: &mut PgConnection, code: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM providers WHERE code = $1)")
        .bind(code)
        .fetch_one(connection)
        .await
}

pub async fn insert_provider(
    connection: &mut PgConnection,
    provider: &NewProvider<'_>,
) -> Result<ProviderSummary, sqlx::Error> {
    let row = sqlx::query_as::<_, ProviderRow>(
        "INSERT INTO providers (code, name, status, remark) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, code, name, status, remark, created_at, updated_at",
    )
    .bind(provider.code)
    .bind(provider.name)
    .bind(provider.status)
    .bind(provider.remark)
    .fetch_one(connection)
    .await?;
    Ok(row.into_summary())
}

pub async fn update_provider(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ProviderUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE providers SET \
            name = COALESCE($2, name), \
            status = COALESCE($3, status), \
            remark = COALESCE($4, remark), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.status)
    .bind(update.remark)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn sync_model_alias_owned_by(
    connection: &mut PgConnection,
    id: Uuid,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_aliases SET owned_by = $2, updated_at = now() WHERE provider_id = $1",
    )
    .bind(id)
    .bind(name)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn model_alias_count_for_provider(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM model_aliases WHERE provider_id = $1")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn delete_provider(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM providers WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
