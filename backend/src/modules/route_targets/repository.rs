use crate::modules::common::like_pattern;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct RouteTargetSummary {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub version_id: Uuid,
    pub version: String,
    pub channel_id: Uuid,
    pub channel_name: String,
    pub provider_code: String,
    pub channel_status: String,
    pub upstream_model: String,
    pub priority: i32,
    pub weight: i32,
    pub is_canary: bool,
    pub protocols: Vec<String>,
    #[sqlx(json)]
    pub normalize_targets: BTreeMap<String, String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct RouteTargetGlobalItem {
    pub id: Uuid,
    pub alias_id: Uuid,
    pub alias_name: String,
    pub version_id: Uuid,
    pub version: String,
    pub is_active_version: bool,
    pub channel_id: Uuid,
    pub channel_name: String,
    pub channel_base_url: String,
    pub upstream_model: String,
    pub protocols: Vec<String>,
    #[sqlx(json)]
    pub normalize_targets: BTreeMap<String, String>,
    pub priority: i32,
    pub weight: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewRouteTarget<'a> {
    pub alias_id: Uuid,
    pub version_id: Uuid,
    pub channel_id: Uuid,
    pub upstream_model: &'a str,
    pub priority: i32,
    pub weight: i32,
    pub is_canary: bool,
    pub protocols: &'a [String],
    pub normalize_targets: &'a BTreeMap<String, String>,
}

pub struct RouteTargetUpdate<'a> {
    pub channel_id: Option<Uuid>,
    pub upstream_model: Option<&'a str>,
    pub priority: Option<i32>,
    pub weight: Option<i32>,
    pub is_canary: Option<bool>,
    pub protocols: Option<&'a [String]>,
    pub normalize_targets: Option<&'a BTreeMap<String, String>>,
}

const SUMMARY_COLUMNS: &str = "rt.id, rt.alias_id, rt.version_id, v.version, rt.channel_id, \
     c.name AS channel_name, COALESCE(p.code, '') AS provider_code, c.status AS channel_status, \
     rt.upstream_model, rt.priority, rt.weight, rt.is_canary, rt.protocols, rt.normalize_targets, \
     rt.created_at, rt.updated_at";

const SUMMARY_JOINS: &str = "FROM route_targets rt \
     JOIN model_versions v ON v.id = rt.version_id \
     JOIN channels c ON c.id = rt.channel_id \
     JOIN model_aliases a ON a.id = rt.alias_id \
     LEFT JOIN providers p ON p.id = a.provider_id";

pub async fn alias_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM model_aliases WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn channel_exists(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channels WHERE id = $1)")
        .bind(id)
        .fetch_one(connection)
        .await
}

const GLOBAL_SELECT: &str = "SELECT rt.id, rt.alias_id, a.name AS alias_name, \
     rt.version_id, v.version, (v.status = 'active') AS is_active_version, \
     rt.channel_id, c.name AS channel_name, c.base_url AS channel_base_url, \
     rt.upstream_model, rt.protocols, rt.normalize_targets, rt.priority, rt.weight, rt.is_canary, \
     rt.created_at, rt.updated_at \
     FROM route_targets rt \
     JOIN model_aliases a ON a.id = rt.alias_id \
     JOIN model_versions v ON v.id = rt.version_id \
     JOIN channels c ON c.id = rt.channel_id";

const GLOBAL_WHERE: &str = "WHERE ($1::uuid IS NULL OR rt.alias_id = $1) \
     AND ($2::uuid IS NULL OR rt.channel_id = $2) \
     AND ($3::uuid IS NULL OR rt.version_id = $3) \
     AND ($4::text IS NULL OR a.name ILIKE $4 OR c.name ILIKE $4 OR rt.upstream_model ILIKE $4)";

pub async fn count_global_route_targets(
    connection: &mut PgConnection,
    alias_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    version_id: Option<Uuid>,
    keyword: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "SELECT count(*) FROM route_targets rt \
         JOIN model_aliases a ON a.id = rt.alias_id \
         JOIN model_versions v ON v.id = rt.version_id \
         JOIN channels c ON c.id = rt.channel_id \
         {GLOBAL_WHERE}"
    );
    sqlx::query_scalar(&query)
        .bind(alias_id)
        .bind(channel_id)
        .bind(version_id)
        .bind(pattern)
        .fetch_one(connection)
        .await
}

pub async fn list_global_route_targets(
    connection: &mut PgConnection,
    alias_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    version_id: Option<Uuid>,
    keyword: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<RouteTargetGlobalItem>, sqlx::Error> {
    let pattern = keyword.map(like_pattern);
    let query = format!(
        "{GLOBAL_SELECT} {GLOBAL_WHERE} \
         ORDER BY rt.priority ASC, rt.weight DESC, rt.id ASC \
         LIMIT $5 OFFSET $6"
    );
    sqlx::query_as::<_, RouteTargetGlobalItem>(&query)
        .bind(alias_id)
        .bind(channel_id)
        .bind(version_id)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn list_route_targets(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<Vec<RouteTargetSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} {SUMMARY_JOINS} \
         WHERE rt.alias_id = $1 AND rt.version_id = $2 \
         ORDER BY rt.priority ASC, rt.created_at ASC, rt.id ASC"
    );
    sqlx::query_as::<_, RouteTargetSummary>(&query)
        .bind(alias_id)
        .bind(version_id)
        .fetch_all(connection)
        .await
}

pub async fn find_route_target(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
) -> Result<Option<RouteTargetSummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} {SUMMARY_JOINS} \
         WHERE rt.alias_id = $1 AND rt.id = $2"
    );
    sqlx::query_as::<_, RouteTargetSummary>(&query)
        .bind(alias_id)
        .bind(target_id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_route_targets(
    connection: &mut PgConnection,
    alias_id: Uuid,
    version_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM route_targets WHERE alias_id = $1 AND version_id = $2 \
         ORDER BY id ASC FOR UPDATE",
    )
    .bind(alias_id)
    .bind(version_id)
    .fetch_all(connection)
    .await?;
    Ok(())
}

pub async fn lock_route_target(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM route_targets WHERE alias_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(alias_id)
    .bind(target_id)
    .fetch_optional(connection)
    .await
    .map(|row| row.is_some())
}

pub async fn duplicate_exists(
    connection: &mut PgConnection,
    version_id: Uuid,
    channel_id: Uuid,
    upstream_model: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM route_targets \
         WHERE version_id = $1 AND channel_id = $2 AND lower(upstream_model) = lower($3) \
           AND ($4::uuid IS NULL OR id <> $4))",
    )
    .bind(version_id)
    .bind(channel_id)
    .bind(upstream_model)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_route_target(
    connection: &mut PgConnection,
    target: &NewRouteTarget<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
         "INSERT INTO route_targets \
         (alias_id, version_id, channel_id, upstream_model, priority, weight, is_canary, protocols, \
          normalize_targets) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(target.alias_id)
    .bind(target.version_id)
    .bind(target.channel_id)
    .bind(target.upstream_model)
    .bind(target.priority)
    .bind(target.weight)
    .bind(target.is_canary)
    .bind(target.protocols)
    .bind(Json(target.normalize_targets))
    .fetch_one(connection)
    .await
}

pub async fn update_route_target(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
    update: &RouteTargetUpdate<'_>,
) -> Result<(), sqlx::Error> {
    let protocols = update.protocols.map(<[String]>::to_vec);
    let normalize_targets = update.normalize_targets.cloned().map(Json);
    sqlx::query(
        "UPDATE route_targets SET \
            channel_id = COALESCE($3, channel_id), \
            upstream_model = COALESCE($4, upstream_model), \
            priority = COALESCE($5, priority), \
            weight = COALESCE($6, weight), \
            is_canary = COALESCE($7, is_canary), \
            protocols = COALESCE($8, protocols), \
            normalize_targets = COALESCE($9, normalize_targets), \
            updated_at = now() \
         WHERE alias_id = $1 AND id = $2",
    )
    .bind(alias_id)
    .bind(target_id)
    .bind(update.channel_id)
    .bind(update.upstream_model)
    .bind(update.priority)
    .bind(update.weight)
    .bind(update.is_canary)
    .bind(protocols)
    .bind(normalize_targets)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_route_target(
    connection: &mut PgConnection,
    alias_id: Uuid,
    target_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM route_targets WHERE alias_id = $1 AND id = $2")
        .bind(alias_id)
        .bind(target_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
