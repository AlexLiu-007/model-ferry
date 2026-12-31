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
    pub name: String,
    pub base_url: String,
    pub protocol_base_urls: Value,
    pub weight: i32,
    pub cost_discount_bp: i32,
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
    name: String,
    base_url: String,
    protocol_base_urls: Value,
    weight: i32,
    cost_discount_bp: i32,
    status: String,
    remark: String,
    key_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    auth_type: String,
    auth_header_name: Option<String>,
    auth_value_prefix: Option<String>,
    extra_headers: Value,
    service_account_email: Option<String>,
    service_account_token_uri: Option<String>,
    service_account_scope: Option<String>,
}

impl ChannelRow {
    fn into_summary(self) -> ChannelSummary {
        ChannelSummary {
            id: self.id,
            name: self.name,
            base_url: self.base_url,
            protocol_base_urls: self.protocol_base_urls,
            weight: self.weight,
            cost_discount_bp: self.cost_discount_bp,
            status: self.status,
            remark: self.remark,
            key_count: self.key_count,
            auth_config: AuthConfig::from_parts(
                self.auth_type,
                self.auth_header_name,
                self.auth_value_prefix,
                self.extra_headers,
                self.service_account_email,
                self.service_account_token_uri,
                self.service_account_scope,
            ),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

pub struct NewChannel<'a> {
    pub name: &'a str,
    pub base_url: &'a str,
    pub protocol_base_urls: &'a Value,
    pub weight: i32,
    pub cost_discount_bp: i32,
    pub status: &'a str,
    pub remark: &'a str,
    pub auth: &'a AuthConfig,
}

pub struct ChannelUpdate<'a> {
    pub name: Option<&'a str>,
    pub base_url: Option<&'a str>,
    pub protocol_base_urls: Option<&'a Value>,
    pub weight: Option<i32>,
    pub cost_discount_bp: Option<i32>,
    pub status: Option<&'a str>,
    pub remark: Option<&'a str>,
    pub auth: Option<&'a AuthConfig>,
}

const SUMMARY_COLUMNS: &str =
    "c.id, c.name, c.base_url, c.protocol_base_urls, c.weight, c.cost_discount_bp, c.status, c.remark, \
     (SELECT count(*) FROM channel_keys k WHERE k.channel_id = c.id) AS key_count, \
     c.created_at, c.updated_at, \
     c.auth_type, c.auth_header_name, c.auth_value_prefix, c.extra_headers, \
     c.service_account_email, c.service_account_token_uri, c.service_account_scope";

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub async fn count_channels(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    sqlx::query_scalar(
        "SELECT count(*) FROM channels c \
         WHERE ($1::text IS NULL OR c.name ILIKE $1 OR c.base_url ILIKE $1) \
           AND ($2::text IS NULL OR c.status = $2)",
    )
    .bind(pattern)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_channels(
    connection: &mut PgConnection,
    keyword: Option<&str>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ChannelSummary>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM channels c \
         WHERE ($1::text IS NULL OR c.name ILIKE $1 OR c.base_url ILIKE $1) \
           AND ($2::text IS NULL OR c.status = $2) \
         ORDER BY c.created_at DESC, c.id DESC \
         LIMIT $3 OFFSET $4"
    );
    let rows = sqlx::query_as::<_, ChannelRow>(&query)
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
    let query = format!("SELECT {SUMMARY_COLUMNS} FROM channels c WHERE c.id = $1");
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

/// 取渠道首个 active 且未过期的密钥密文（order by weight desc, id asc，与网关快照一致）。
pub async fn find_active_channel_key_secret(
    connection: &mut PgConnection,
    channel_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT secret_ciphertext FROM channel_keys \
         WHERE channel_id = $1 AND status = 'active' \
           AND (expires_at IS NULL OR expires_at > now()) \
         ORDER BY weight DESC, id ASC LIMIT 1",
    )
    .bind(channel_id)
    .fetch_optional(connection)
    .await
}
pub async fn insert_channel(
    connection: &mut PgConnection,
    channel: &NewChannel<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO channels \
         (name, base_url, protocol_base_urls, weight, status, remark, auth_type, auth_header_name, \
          auth_value_prefix, extra_headers, service_account_email, service_account_token_uri, \
          service_account_scope, cost_discount_bp) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) RETURNING id",
    )
    .bind(channel.name)
    .bind(channel.base_url)
    .bind(Json(channel.protocol_base_urls))
    .bind(channel.weight)
    .bind(channel.status)
    .bind(channel.remark)
    .bind(&channel.auth.auth_type)
    .bind(auth::non_empty(&channel.auth.auth_header_name))
    .bind(auth::non_empty(&channel.auth.auth_value_prefix))
    .bind(Json(&channel.auth.extra_headers))
    .bind(auth::non_empty(&channel.auth.service_account_email))
    .bind(auth::non_empty(&channel.auth.service_account_token_uri))
    .bind(auth::non_empty(&channel.auth.service_account_scope))
    .bind(channel.cost_discount_bp)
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
            name = COALESCE($2, name), \
            base_url = COALESCE($3, base_url), \
            protocol_base_urls = CASE WHEN $12 THEN $13 ELSE protocol_base_urls END, \
            weight = COALESCE($4, weight), \
            status = COALESCE($5, status), \
            remark = COALESCE($6, remark), \
            auth_type = CASE WHEN $7 THEN $8 ELSE auth_type END, \
            auth_header_name = CASE WHEN $7 THEN $9 ELSE auth_header_name END, \
            auth_value_prefix = CASE WHEN $7 THEN $10 ELSE auth_value_prefix END, \
            extra_headers = CASE WHEN $7 THEN $11 ELSE extra_headers END, \
            service_account_email = CASE WHEN $7 THEN $15 ELSE service_account_email END, \
            service_account_token_uri = CASE WHEN $7 THEN $16 ELSE service_account_token_uri END, \
            service_account_scope = CASE WHEN $7 THEN $17 ELSE service_account_scope END, \
            cost_discount_bp = COALESCE($14, cost_discount_bp), \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.base_url)
    .bind(update.weight)
    .bind(update.status)
    .bind(update.remark)
    .bind(update.auth.is_some())
    .bind(&auth.auth_type)
    .bind(auth::non_empty(&auth.auth_header_name))
    .bind(auth::non_empty(&auth.auth_value_prefix))
    .bind(Json(&auth.extra_headers))
    .bind(update.protocol_base_urls.is_some())
    .bind(update.protocol_base_urls.map(Json))
    .bind(update.cost_discount_bp)
    .bind(auth::non_empty(&auth.service_account_email))
    .bind(auth::non_empty(&auth.service_account_token_uri))
    .bind(auth::non_empty(&auth.service_account_scope))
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
