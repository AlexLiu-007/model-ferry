use crate::modules::settings::dto::SettingRow;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub async fn list_from_pool(pool: &PgPool) -> Result<Vec<SettingRow>, sqlx::Error> {
    sqlx::query_as::<_, SettingRow>(
        "SELECT key, value, updated_by, updated_at FROM system_settings ORDER BY key ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_on(connection: &mut PgConnection) -> Result<Vec<SettingRow>, sqlx::Error> {
    sqlx::query_as::<_, SettingRow>(
        "SELECT key, value, updated_by, updated_at FROM system_settings ORDER BY key ASC",
    )
    .fetch_all(connection)
    .await
}

pub async fn upsert_on(
    connection: &mut PgConnection,
    key: &str,
    value: &Value,
    updated_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO system_settings (key, value, updated_by) VALUES ($1, $2, $3) \
         ON CONFLICT (key) DO UPDATE \
         SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()",
    )
    .bind(key)
    .bind(value)
    .bind(updated_by)
    .execute(connection)
    .await?;
    Ok(())
}

/// 读取布尔开关；行缺失或值不是 JSON bool 时返回 `None`（由调用方回退默认值）。
pub async fn fetch_bool(pool: &PgPool, key: &str) -> Result<Option<bool>, sqlx::Error> {
    let value = sqlx::query_scalar::<_, Value>("SELECT value FROM system_settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(value.and_then(|value| value.as_bool()))
}
