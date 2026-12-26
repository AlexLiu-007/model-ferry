use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageMappingSummary {
    pub id: Uuid,
    pub protocol_code: Option<String>,
    pub alias_id: Option<Uuid>,
    pub alias_name: Option<String>,
    pub item_code: String,
    pub config: Value,
    pub status: String,
    pub updated_at: DateTime<Utc>,
}

const SUMMARY_SELECT: &str = "SELECT m.id, m.protocol_code, m.alias_id, a.name AS alias_name, \
     m.item_code, m.config, m.status, m.updated_at \
     FROM usage_mappings m \
     LEFT JOIN model_aliases a ON a.id = m.alias_id";

const FILTER_SQL: &str = "WHERE ($1::text IS NULL OR m.protocol_code = $1) \
     AND ($2::uuid IS NULL OR m.alias_id = $2) \
     AND ($3::text IS NULL OR m.item_code = $3)";

pub async fn count_mappings(
    connection: &mut PgConnection,
    protocol_code: Option<&str>,
    alias_id: Option<Uuid>,
    item_code: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT count(*) FROM usage_mappings m {FILTER_SQL}");
    sqlx::query_scalar(&sql)
        .bind(protocol_code)
        .bind(alias_id)
        .bind(item_code)
        .fetch_one(connection)
        .await
}

pub async fn list_mappings(
    connection: &mut PgConnection,
    protocol_code: Option<&str>,
    alias_id: Option<Uuid>,
    item_code: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<UsageMappingSummary>, sqlx::Error> {
    let sql = format!(
        "{SUMMARY_SELECT} {FILTER_SQL} \
         ORDER BY m.updated_at DESC, m.id DESC LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, UsageMappingSummary>(&sql)
        .bind(protocol_code)
        .bind(alias_id)
        .bind(item_code)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_mapping(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<UsageMappingSummary>, sqlx::Error> {
    let sql = format!("{SUMMARY_SELECT} WHERE m.id = $1");
    sqlx::query_as::<_, UsageMappingSummary>(&sql)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_mapping(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM usage_mappings WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn alias_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_aliases WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn item_exists(connection: &mut PgConnection, code: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_items WHERE code = $1)")
        .bind(code)
        .fetch_one(connection)
        .await
}

pub async fn find_existing_scope_id(
    connection: &mut PgConnection,
    protocol_code: Option<&str>,
    alias_id: Option<Uuid>,
    item_code: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let row: Option<Uuid> = if let Some(protocol_code) = protocol_code {
        sqlx::query_scalar(
            "SELECT id FROM usage_mappings WHERE protocol_code = $1 AND item_code = $2",
        )
        .bind(protocol_code)
        .bind(item_code)
        .fetch_optional(connection)
        .await?
    } else {
        sqlx::query_scalar("SELECT id FROM usage_mappings WHERE alias_id = $1 AND item_code = $2")
            .bind(alias_id)
            .bind(item_code)
            .fetch_optional(connection)
            .await?
    };
    Ok(row)
}

pub async fn upsert_mapping(
    connection: &mut PgConnection,
    protocol_code: Option<&str>,
    alias_id: Option<Uuid>,
    item_code: &str,
    config: &Value,
    status: &str,
    updated_by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    if let Some(protocol_code) = protocol_code {
        sqlx::query_scalar(
            "INSERT INTO usage_mappings \
             (protocol_code, item_code, config, status, updated_by, updated_at) \
             VALUES ($1, $2, $3, $4, $5, now()) \
             ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL \
             DO UPDATE SET config = EXCLUDED.config, status = EXCLUDED.status, \
                 updated_by = EXCLUDED.updated_by, updated_at = now() \
             RETURNING id",
        )
        .bind(protocol_code)
        .bind(item_code)
        .bind(config)
        .bind(status)
        .bind(updated_by)
        .fetch_one(connection)
        .await
    } else {
        sqlx::query_scalar(
            "INSERT INTO usage_mappings \
             (alias_id, item_code, config, status, updated_by, updated_at) \
             VALUES ($1, $2, $3, $4, $5, now()) \
             ON CONFLICT (alias_id, item_code) WHERE alias_id IS NOT NULL \
             DO UPDATE SET config = EXCLUDED.config, status = EXCLUDED.status, \
                 updated_by = EXCLUDED.updated_by, updated_at = now() \
             RETURNING id",
        )
        .bind(alias_id)
        .bind(item_code)
        .bind(config)
        .bind(status)
        .bind(updated_by)
        .fetch_one(connection)
        .await
    }
}

pub async fn update_mapping(
    connection: &mut PgConnection,
    id: Uuid,
    config: Option<&Value>,
    status: Option<&str>,
    updated_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE usage_mappings SET \
            config = COALESCE($2, config), \
            status = COALESCE($3, status), \
            updated_by = $4, \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(config)
    .bind(status)
    .bind(updated_by)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_mapping(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM usage_mappings WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
