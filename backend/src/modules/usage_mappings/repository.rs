use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageMappingSummary {
    pub id: Uuid,
    pub provider_id: Option<Uuid>,
    pub provider_code: Option<String>,
    pub provider_name: Option<String>,
    pub alias_id: Option<Uuid>,
    pub alias_name: Option<String>,
    pub item_code: String,
    pub config: Value,
    pub status: String,
    pub updated_at: DateTime<Utc>,
}

const SUMMARY_SELECT: &str = "SELECT m.id, m.provider_id, p.code AS provider_code, \
     p.name AS provider_name, m.alias_id, a.name AS alias_name, m.item_code, m.config, \
     m.status, m.updated_at \
     FROM usage_mappings m \
     LEFT JOIN providers p ON p.id = m.provider_id \
     LEFT JOIN model_aliases a ON a.id = m.alias_id";

const FILTER_SQL: &str = "WHERE ($1::uuid IS NULL OR m.provider_id = $1) \
     AND ($2::uuid IS NULL OR m.alias_id = $2) \
     AND ($3::text IS NULL OR m.item_code = $3)";

pub async fn count_mappings(
    connection: &mut PgConnection,
    provider_id: Option<Uuid>,
    alias_id: Option<Uuid>,
    item_code: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT count(*) FROM usage_mappings m {FILTER_SQL}");
    sqlx::query_scalar(&sql)
        .bind(provider_id)
        .bind(alias_id)
        .bind(item_code)
        .fetch_one(connection)
        .await
}

pub async fn list_mappings(
    connection: &mut PgConnection,
    provider_id: Option<Uuid>,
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
        .bind(provider_id)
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

pub async fn provider_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM providers WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn provider_code(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT code FROM providers WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await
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
    provider_id: Option<Uuid>,
    alias_id: Option<Uuid>,
    item_code: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let row: Option<Uuid> = if let Some(provider_id) = provider_id {
        sqlx::query_scalar(
            "SELECT id FROM usage_mappings WHERE provider_id = $1 AND item_code = $2",
        )
        .bind(provider_id)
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
    provider_id: Option<Uuid>,
    alias_id: Option<Uuid>,
    item_code: &str,
    config: &Value,
    status: &str,
    updated_by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    if provider_id.is_some() {
        sqlx::query_scalar(
            "INSERT INTO usage_mappings \
             (provider_id, alias_id, item_code, config, status, updated_by, updated_at) \
             VALUES ($1, NULL, $2, $3, $4, $5, now()) \
             ON CONFLICT (provider_id, item_code) WHERE provider_id IS NOT NULL \
             DO UPDATE SET config = EXCLUDED.config, status = EXCLUDED.status, \
                 updated_by = EXCLUDED.updated_by, updated_at = now() \
             RETURNING id",
        )
        .bind(provider_id)
        .bind(item_code)
        .bind(config)
        .bind(status)
        .bind(updated_by)
        .fetch_one(connection)
        .await
    } else {
        sqlx::query_scalar(
            "INSERT INTO usage_mappings \
             (provider_id, alias_id, item_code, config, status, updated_by, updated_at) \
             VALUES (NULL, $1, $2, $3, $4, $5, now()) \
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
