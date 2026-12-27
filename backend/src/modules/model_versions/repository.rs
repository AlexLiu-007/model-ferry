use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct VersionPriceSummary {
    pub has_price: bool,
    pub currency: Option<String>,
    pub item_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelVersionSummary {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub version: String,
    pub description: String,
    pub status: String,
    pub activated_at: Option<DateTime<Utc>>,
    pub route_count: i64,
    pub price_summary: VersionPriceSummary,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ModelVersionRow {
    id: Uuid,
    alias_id: Uuid,
    version: String,
    description: String,
    status: String,
    activated_at: Option<DateTime<Utc>>,
    route_count: i64,
    has_price: bool,
    price_currency: Option<String>,
    item_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl ModelVersionRow {
    fn into_summary(self) -> ModelVersionSummary {
        ModelVersionSummary {
            id: self.id,
            alias_id: self.alias_id,
            version: self.version,
            description: self.description,
            status: self.status,
            activated_at: self.activated_at,
            route_count: self.route_count,
            price_summary: VersionPriceSummary {
                has_price: self.has_price,
                currency: self.price_currency,
                item_count: self.item_count,
            },
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(FromRow)]
pub struct VersionRow {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub version: String,
    pub description: String,
    pub status: String,
    pub activated_at: Option<DateTime<Utc>>,
}

const SUMMARY_SELECT: &str =
    "SELECT v.id, v.alias_id, v.version, v.description, v.status, v.activated_at, \
     (SELECT count(*) FROM route_targets rt WHERE rt.version_id = v.id) AS route_count, \
     (p.id IS NOT NULL) AS has_price, p.currency AS price_currency, \
     (SELECT count(*) FROM model_price_items i WHERE i.price_id = p.id) AS item_count, \
     v.created_at, v.updated_at \
     FROM model_versions v LEFT JOIN model_prices p ON p.version_id = v.id";

pub async fn alias_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_aliases WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn lock_alias(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM model_aliases WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn list_versions(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<Vec<ModelVersionSummary>, sqlx::Error> {
    let query = format!(
        "{SUMMARY_SELECT} WHERE v.alias_id = $1 \
         ORDER BY v.created_at ASC, v.id ASC"
    );
    let rows = sqlx::query_as::<_, ModelVersionRow>(&query)
        .bind(alias_id)
        .fetch_all(connection)
        .await?;
    Ok(rows
        .into_iter()
        .map(ModelVersionRow::into_summary)
        .collect())
}

pub async fn find_version_summary(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<Option<ModelVersionSummary>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE v.alias_id = $1 AND v.id = $2");
    let row = sqlx::query_as::<_, ModelVersionRow>(&query)
        .bind(alias_id)
        .bind(version_id)
        .fetch_optional(connection)
        .await?;
    Ok(row.map(ModelVersionRow::into_summary))
}

pub async fn find_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT id, alias_id, version, description, status, activated_at \
         FROM model_versions WHERE alias_id = $1 AND id = $2",
    )
    .bind(alias_id)
    .bind(version_id)
    .fetch_optional(connection)
    .await
}

pub async fn lock_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT id, alias_id, version, description, status, activated_at \
         FROM model_versions WHERE alias_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(alias_id)
    .bind(version_id)
    .fetch_optional(connection)
    .await
}

pub async fn active_version_id(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM model_versions WHERE alias_id = $1 AND status = 'active'")
        .bind(alias_id)
        .fetch_optional(connection)
        .await
}

pub async fn count_versions(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM model_versions WHERE alias_id = $1")
        .bind(alias_id)
        .fetch_one(connection)
        .await
}

/// 剩余版本中 `created_at` 最新的一条（同时间按 id 降序）用于删除生效版本后的自动切换。
pub async fn latest_remaining_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT id, alias_id, version, description, status, activated_at \
         FROM model_versions WHERE alias_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(alias_id)
    .fetch_optional(connection)
    .await
}

/// 解析目标版本：显式指定时校验属于该别名；缺省取该别名的 active 版本（无 active 返回 None）。
pub async fn resolve_version_id(
    connection: &mut PgConnection,
    alias_id: Uuid,
    requested_version_id: Option<Uuid>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM model_versions \
         WHERE alias_id = $1 \
           AND ( \
               ($2::uuid IS NOT NULL AND id = $2) \
               OR ($2::uuid IS NULL AND status = 'active') \
           )",
    )
    .bind(alias_id)
    .bind(requested_version_id)
    .fetch_optional(connection)
    .await
}

pub async fn version_name_exists(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM model_versions \
         WHERE alias_id = $1 AND lower(version) = lower($2) \
           AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(alias_id)
    .bind(version)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_default_active_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    actor_id: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO model_versions \
         (alias_id, version, description, status, activated_at, created_by, updated_by) \
         VALUES ($1, 'v1', '', 'active', now(), $2, $2) RETURNING id",
    )
    .bind(alias_id)
    .bind(actor_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version: &str,
    description: &str,
    actor_id: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO model_versions \
         (alias_id, version, description, status, created_by, updated_by) \
         VALUES ($1, $2, $3, 'inactive', $4, $4) RETURNING id",
    )
    .bind(alias_id)
    .bind(version)
    .bind(description)
    .bind(actor_id)
    .fetch_one(connection)
    .await
}

pub async fn update_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
    version: Option<&str>,
    description: Option<&str>,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_versions SET \
            version = COALESCE($3, version), \
            description = COALESCE($4, description), \
            updated_by = $5, \
            updated_at = now() \
         WHERE alias_id = $1 AND id = $2",
    )
    .bind(alias_id)
    .bind(version_id)
    .bind(version)
    .bind(description)
    .bind(actor_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn deactivate_other_versions(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_versions SET status = 'inactive', updated_by = $3, updated_at = now() \
         WHERE alias_id = $1 AND status = 'active' AND id <> $2",
    )
    .bind(alias_id)
    .bind(target_id)
    .bind(actor_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn mark_active(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE model_versions SET status = 'active', activated_at = now(), \
            updated_by = $3, updated_at = now() \
         WHERE alias_id = $1 AND id = $2",
    )
    .bind(alias_id)
    .bind(target_id)
    .bind(actor_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn copy_route_targets(
    connection: &mut PgConnection,
    alias_id: Uuid,
    source_version_id: Uuid,
    target_version_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO route_targets \
         (alias_id, version_id, channel_id, upstream_model, priority, weight, protocols, \
          normalize_targets) \
         SELECT $1, $3, channel_id, upstream_model, priority, weight, protocols, \
                normalize_targets \
         FROM route_targets WHERE version_id = $2",
    )
    .bind(alias_id)
    .bind(source_version_id)
    .bind(target_version_id)
    .execute(connection)
    .await?;
    Ok(result.rows_affected())
}

/// 复制源版本价格行与其明细为独立新行；返回复制后的价格明细条数（源无价格返回 0）。
pub async fn copy_price(
    connection: &mut PgConnection,
    alias_id: Uuid,
    source_version_id: Uuid,
    target_version_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let new_price_id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO model_prices (alias_id, version_id, currency, tier_scheme, schedule_id) \
         SELECT $1, $3, currency, tier_scheme, schedule_id \
         FROM model_prices WHERE version_id = $2 RETURNING id",
    )
    .bind(alias_id)
    .bind(source_version_id)
    .bind(target_version_id)
    .fetch_optional(&mut *connection)
    .await?;
    let Some(new_price_id) = new_price_id else {
        return Ok(0);
    };
    let source_price_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM model_prices WHERE version_id = $1")
            .bind(source_version_id)
            .fetch_optional(&mut *connection)
            .await?;
    let Some(source_price_id) = source_price_id else {
        return Ok(0);
    };
    let result = sqlx::query(
        "INSERT INTO model_price_items \
         (price_id, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, channel_id, status) \
         SELECT $1, item_code, per_units, prices, cost_prices, cost_mode, cost_mapping, channel_id, status \
         FROM model_price_items WHERE price_id = $2",
    )
    .bind(new_price_id)
    .bind(source_price_id)
    .execute(connection)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete_versions_for_alias(
    connection: &mut PgConnection,
    alias_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM model_versions WHERE alias_id = $1")
        .bind(alias_id)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn delete_route_targets_for_version(
    connection: &mut PgConnection,
    version_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM route_targets WHERE version_id = $1")
        .bind(version_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected())
}

/// 先删除该版本价格下的明细行，再删除价格行（model_price_items 外键亦为 ON DELETE CASCADE）。
pub async fn delete_price_for_version(
    connection: &mut PgConnection,
    version_id: Uuid,
) -> Result<u64, sqlx::Error> {
    sqlx::query(
        "DELETE FROM model_price_items \
         WHERE price_id IN (SELECT id FROM model_prices WHERE version_id = $1)",
    )
    .bind(version_id)
    .execute(&mut *connection)
    .await?;
    let result = sqlx::query("DELETE FROM model_prices WHERE version_id = $1")
        .bind(version_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected())
}

pub async fn delete_version(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM model_versions WHERE alias_id = $1 AND id = $2")
        .bind(alias_id)
        .bind(version_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
