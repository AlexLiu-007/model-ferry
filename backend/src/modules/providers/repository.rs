use crate::modules::channels::auth::{self, AuthConfig};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct ProviderSummary {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub remark: String,
    pub channel_count: i64,
    pub auth_config: AuthConfig,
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
    channel_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    auth_type: String,
    auth_header_name: Option<String>,
    auth_value_prefix: Option<String>,
    auth_query_name: Option<String>,
    extra_headers: Value,
    extra_query: Value,
}

impl ProviderRow {
    fn into_summary(self) -> ProviderSummary {
        ProviderSummary {
            id: self.id,
            code: self.code,
            name: self.name,
            status: self.status,
            remark: self.remark,
            channel_count: self.channel_count,
            auth_config: AuthConfig::from_parts(
                self.auth_type,
                self.auth_header_name,
                self.auth_value_prefix,
                self.auth_query_name,
                self.extra_headers,
                self.extra_query,
            ),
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
    pub auth: &'a AuthConfig,
}

pub struct ProviderUpdate<'a> {
    pub name: Option<&'a str>,
    pub status: Option<&'a str>,
    pub remark: Option<&'a str>,
    pub auth: Option<&'a AuthConfig>,
}

const SUMMARY_COLUMNS: &str = "p.id, p.code, p.name, p.status, p.remark, \
     (SELECT count(*) FROM channels c WHERE c.provider_id = p.id) AS channel_count, \
     p.created_at, p.updated_at, \
     p.auth_type, p.auth_header_name, p.auth_value_prefix, p.auth_query_name, \
     p.extra_headers, p.extra_query";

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
        "INSERT INTO providers \
         (code, name, status, remark, auth_type, auth_header_name, auth_value_prefix, \
          auth_query_name, extra_headers, extra_query) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         RETURNING id, code, name, status, remark, 0::bigint AS channel_count, \
                   created_at, updated_at, auth_type, auth_header_name, auth_value_prefix, \
                   auth_query_name, extra_headers, extra_query",
    )
    .bind(provider.code)
    .bind(provider.name)
    .bind(provider.status)
    .bind(provider.remark)
    .bind(&provider.auth.auth_type)
    .bind(auth::non_empty(&provider.auth.auth_header_name))
    .bind(auth::non_empty(&provider.auth.auth_value_prefix))
    .bind(auth::non_empty(&provider.auth.auth_query_name))
    .bind(Json(&provider.auth.extra_headers))
    .bind(Json(&provider.auth.extra_query))
    .fetch_one(connection)
    .await?;
    Ok(row.into_summary())
}

pub async fn update_provider(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ProviderUpdate<'_>,
) -> Result<(), sqlx::Error> {
    let empty = AuthConfig::none();
    let auth = update.auth.unwrap_or(&empty);
    sqlx::query(
        "UPDATE providers SET \
            name = COALESCE($2, name), \
            status = COALESCE($3, status), \
            remark = COALESCE($4, remark), \
            auth_type = CASE WHEN $5 THEN $6 ELSE auth_type END, \
            auth_header_name = CASE WHEN $5 THEN $7 ELSE auth_header_name END, \
            auth_value_prefix = CASE WHEN $5 THEN $8 ELSE auth_value_prefix END, \
            auth_query_name = CASE WHEN $5 THEN $9 ELSE auth_query_name END, \
            extra_headers = CASE WHEN $5 THEN $10 ELSE extra_headers END, \
            extra_query = CASE WHEN $5 THEN $11 ELSE extra_query END, \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.status)
    .bind(update.remark)
    .bind(update.auth.is_some())
    .bind(&auth.auth_type)
    .bind(auth::non_empty(&auth.auth_header_name))
    .bind(auth::non_empty(&auth.auth_value_prefix))
    .bind(auth::non_empty(&auth.auth_query_name))
    .bind(Json(&auth.extra_headers))
    .bind(Json(&auth.extra_query))
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn channel_count_for_provider(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM channels WHERE provider_id = $1")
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
