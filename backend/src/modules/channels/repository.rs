use crate::modules::channels::auth::{self, AuthConfig};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct ChannelSummary {
    pub id: Uuid,
    pub provider_id: Uuid,
    pub provider_code: String,
    pub provider_name: String,
    pub name: String,
    pub base_url: String,
    pub weight: i32,
    pub status: String,
    pub remark: String,
    pub key_count: i64,
    pub auth_config: AuthConfig,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ChannelRow {
    id: Uuid,
    provider_id: Uuid,
    provider_code: String,
    provider_name: String,
    name: String,
    base_url: String,
    weight: i32,
    status: String,
    remark: String,
    key_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    auth_type: String,
    auth_header_name: Option<String>,
    auth_value_prefix: Option<String>,
    auth_query_name: Option<String>,
    extra_headers: Value,
    extra_query: Value,
}

impl ChannelRow {
    fn into_summary(self) -> ChannelSummary {
        ChannelSummary {
            id: self.id,
            provider_id: self.provider_id,
            provider_code: self.provider_code,
            provider_name: self.provider_name,
            name: self.name,
            base_url: self.base_url,
            weight: self.weight,
            status: self.status,
            remark: self.remark,
            key_count: self.key_count,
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

pub struct NewChannel<'a> {
    pub provider_id: Uuid,
    pub name: &'a str,
    pub base_url: &'a str,
    pub weight: i32,
    pub status: &'a str,
    pub remark: &'a str,
    pub auth: &'a AuthConfig,
}

pub struct ChannelUpdate<'a> {
    pub provider_id: Option<Uuid>,
    pub name: Option<&'a str>,
    pub base_url: Option<&'a str>,
    pub weight: Option<i32>,
    pub status: Option<&'a str>,
    pub remark: Option<&'a str>,
    pub auth: Option<&'a AuthConfig>,
}

const SUMMARY_COLUMNS: &str =
    "c.id, c.provider_id, p.code AS provider_code, p.name AS provider_name, \
     c.name, c.base_url, c.weight, c.status, c.remark, \
     (SELECT count(*) FROM channel_keys k WHERE k.channel_id = c.id) AS key_count, \
     c.created_at, c.updated_at, \
     c.auth_type, c.auth_header_name, c.auth_value_prefix, c.auth_query_name, \
     c.extra_headers, c.extra_query";

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub async fn count_channels(
    connection: &mut PgConnection,
    provider_id: Option<Uuid>,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM channels c JOIN providers p ON p.id = c.provider_id \
         WHERE ($1::uuid IS NULL OR c.provider_id = $1) \
           AND ($2::text IS NULL OR c.name ILIKE $2 OR c.base_url ILIKE $2 OR p.name ILIKE $2) \
           AND ($3::text IS NULL OR c.status = $3)",
    )
    .bind(provider_id)
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_channels(
    connection: &mut PgConnection,
    provider_id: Option<Uuid>,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ChannelSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM channels c JOIN providers p ON p.id = c.provider_id \
         WHERE ($1::uuid IS NULL OR c.provider_id = $1) \
           AND ($2::text IS NULL OR c.name ILIKE $2 OR c.base_url ILIKE $2 OR p.name ILIKE $2) \
           AND ($3::text IS NULL OR c.status = $3) \
         ORDER BY c.created_at DESC, c.id DESC \
         LIMIT $4 OFFSET $5"
    );
    let rows = sqlx::query_as::<_, ChannelRow>(&query)
        .bind(provider_id)
        .bind(pattern)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await?;
    Ok(rows.into_iter().map(ChannelRow::into_summary).collect())
}

pub async fn find_channel(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ChannelSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM channels c JOIN providers p ON p.id = c.provider_id \
         WHERE c.id = $1"
    );
    let row = sqlx::query_as::<_, ChannelRow>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await?;
    Ok(row.map(ChannelRow::into_summary))
}

pub async fn lock_channel(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM channels WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn channel_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channels WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn provider_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM providers WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

type ProviderAuthRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Value,
    Value,
);

pub async fn provider_auth(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<AuthConfig>, sqlx::Error> {
    let row: Option<ProviderAuthRow> = sqlx::query_as(
        "SELECT auth_type, auth_header_name, auth_value_prefix, auth_query_name, \
                extra_headers, extra_query \
         FROM providers WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(connection)
    .await?;
    Ok(row.map(
        |(auth_type, header, prefix, query, extra_headers, extra_query)| {
            AuthConfig::from_parts(auth_type, header, prefix, query, extra_headers, extra_query)
        },
    ))
}

pub async fn name_exists_for_other_channel(
    connection: &mut PgConnection,
    provider_id: Uuid,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM channels \
         WHERE provider_id = $1 AND lower(name) = lower($2) \
           AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(provider_id)
    .bind(name)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_channel(
    connection: &mut PgConnection,
    channel: &NewChannel<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO channels \
         (provider_id, name, base_url, weight, status, remark, auth_type, auth_header_name, \
          auth_value_prefix, auth_query_name, extra_headers, extra_query) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING id",
    )
    .bind(channel.provider_id)
    .bind(channel.name)
    .bind(channel.base_url)
    .bind(channel.weight)
    .bind(channel.status)
    .bind(channel.remark)
    .bind(&channel.auth.auth_type)
    .bind(auth::non_empty(&channel.auth.auth_header_name))
    .bind(auth::non_empty(&channel.auth.auth_value_prefix))
    .bind(auth::non_empty(&channel.auth.auth_query_name))
    .bind(Json(&channel.auth.extra_headers))
    .bind(Json(&channel.auth.extra_query))
    .fetch_one(connection)
    .await
}

pub async fn update_channel(
    connection: &mut PgConnection,
    id: Uuid,
    update: &ChannelUpdate<'_>,
) -> Result<(), sqlx::Error> {
    let empty = AuthConfig::none();
    let auth = update.auth.unwrap_or(&empty);
    sqlx::query(
        "UPDATE channels SET \
            provider_id = COALESCE($2, provider_id), \
            name = COALESCE($3, name), \
            base_url = COALESCE($4, base_url), \
            weight = COALESCE($5, weight), \
            status = COALESCE($6, status), \
            remark = COALESCE($7, remark), \
            auth_type = CASE WHEN $8 THEN $9 ELSE auth_type END, \
            auth_header_name = CASE WHEN $8 THEN $10 ELSE auth_header_name END, \
            auth_value_prefix = CASE WHEN $8 THEN $11 ELSE auth_value_prefix END, \
            auth_query_name = CASE WHEN $8 THEN $12 ELSE auth_query_name END, \
            extra_headers = CASE WHEN $8 THEN $13 ELSE extra_headers END, \
            extra_query = CASE WHEN $8 THEN $14 ELSE extra_query END, \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.provider_id)
    .bind(update.name)
    .bind(update.base_url)
    .bind(update.weight)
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

pub async fn key_count_for_channel(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM channel_keys WHERE channel_id = $1")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn delete_channel(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM channels WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_pattern_escapes_wildcards_and_backslashes() {
        assert_eq!(like_pattern("openai"), "%openai%");
        assert_eq!(like_pattern(r"a%b_c\d"), r"%a\%b\_c\\d%");
    }
}
