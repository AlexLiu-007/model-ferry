//! 管理端 Worker DLQ 查看与重放（`mf-usage:dlq` → `mf-usage:stream`）。

use crate::api::error::ApiError;
use crate::api::routes::admin::RequireSuperAdmin;
use crate::modules::common::DomainError;
use crate::state::AppState;
use crate::worker::consumer::{parse_entries_list, StreamEntry, USAGE_DLQ, USAGE_STREAM};
use crate::worker::redis_util;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use redis::aio::MultiplexedConnection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DEFAULT_LIST_LIMIT: i64 = 100;
const MAX_LIST_LIMIT: i64 = 500;
const MAX_REPLAY_BATCH: usize = 50;
const MAX_REPLAY_ATTEMPTS: u32 = 5;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayRequest {
    #[serde(default)]
    ids: Option<Vec<String>>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_dlq))
        .route("/replay", post(replay_dlq))
}

async fn connect_redis() -> Result<(redis::Client, MultiplexedConnection), String> {
    let url = std::env::var("REDIS_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "REDIS_URL is not configured".to_owned())?;
    let client = redis::Client::open(url).map_err(|error| error.to_string())?;
    let connection = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        redis_util::connect(&client),
    )
    .await
    .map_err(|_| "redis connect timed out".to_owned())?
    .map_err(|error| error.to_string())?;
    Ok((client, connection))
}

async fn list_dlq(RequireSuperAdmin(_admin): RequireSuperAdmin) -> Response {
    let limit = DEFAULT_LIST_LIMIT.min(MAX_LIST_LIMIT);
    let (_, mut conn) = match connect_redis().await {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(error = %error, "DLQ list Redis connection failed");
            return ApiError::service_unavailable().into_response("dlq");
        }
    };
    let reply: redis::Value = match redis::cmd("XRANGE")
        .arg(USAGE_DLQ)
        .arg("-")
        .arg("+")
        .arg("COUNT")
        .arg(limit)
        .query_async(&mut conn)
        .await
    {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(error = %error, "DLQ list XRANGE failed");
            return ApiError::service_unavailable().into_response("dlq");
        }
    };
    let entries = parse_entries_list(&reply);
    let items: Vec<Value> = entries.iter().map(dlq_item_json).collect();
    Json(json!({ "items": items, "total": items.len() })).into_response()
}

fn dlq_item_json(entry: &StreamEntry) -> Value {
    let field = |name: &str| entry.fields.get(name).cloned().unwrap_or_default();
    json!({
        "id": entry.id,
        "request_id": field("request_id"),
        "error": field("error"),
        "error_kind": field("error_kind"),
        "replayable": field("replayable") == "1",
        "replay_count": field("replay_count").parse::<u32>().unwrap_or(0),
        "failed_at": field("failed_at"),
        "source_id": field("source_id"),
    })
}

async fn replay_dlq(
    RequireSuperAdmin(_admin): RequireSuperAdmin,
    payload: Result<Json<ReplayRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response("dlq");
    };
    let ids = request.ids.unwrap_or_default();
    if ids.len() > MAX_REPLAY_BATCH {
        return DomainError::InvalidRequestMessage("一次最多重放 50 条 DLQ 记录")
            .into_response("dlq");
    }
    let (_, mut conn) = match connect_redis().await {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(error = %error, "DLQ replay Redis connection failed");
            return ApiError::service_unavailable().into_response("dlq");
        }
    };
    let entries = if ids.is_empty() {
        match fetch_dlq_batch(&mut conn, MAX_REPLAY_BATCH as i64).await {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(error = %error, "DLQ replay XRANGE failed");
                return ApiError::service_unavailable().into_response("dlq");
            }
        }
    } else {
        let mut selected = Vec::new();
        for id in ids {
            match fetch_dlq_entry(&mut conn, &id).await {
                Ok(Some(entry)) => selected.push(entry),
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(error = %error, id = %id, "DLQ replay fetch failed");
                }
            }
        }
        selected
    };

    let mut replayed = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for entry in entries {
        match replay_one(&mut conn, &entry).await {
            Ok(true) => replayed += 1,
            Ok(false) => skipped += 1,
            Err(error) => {
                failed += 1;
                tracing::warn!(error = %error, entry_id = %entry.id, "DLQ replay failed");
            }
        }
    }
    Json(json!({
        "replayed": replayed,
        "skipped": skipped,
        "failed": failed,
    }))
    .into_response()
}

async fn fetch_dlq_batch(
    conn: &mut MultiplexedConnection,
    limit: i64,
) -> Result<Vec<StreamEntry>, redis::RedisError> {
    let reply: redis::Value = redis::cmd("XRANGE")
        .arg(USAGE_DLQ)
        .arg("-")
        .arg("+")
        .arg("COUNT")
        .arg(limit)
        .query_async(conn)
        .await?;
    Ok(parse_entries_list(&reply))
}

async fn fetch_dlq_entry(
    conn: &mut MultiplexedConnection,
    id: &str,
) -> Result<Option<StreamEntry>, redis::RedisError> {
    let reply: redis::Value = redis::cmd("XRANGE")
        .arg(USAGE_DLQ)
        .arg(id)
        .arg(id)
        .query_async(conn)
        .await?;
    Ok(parse_entries_list(&reply).into_iter().next())
}

async fn replay_one(conn: &mut MultiplexedConnection, entry: &StreamEntry) -> Result<bool, String> {
    let payload = entry
        .fields
        .get("payload")
        .map(String::as_str)
        .unwrap_or("");
    if payload.trim().is_empty() {
        return Ok(false);
    }
    let replayable = match entry.fields.get("replayable").map(String::as_str) {
        Some("1") => true,
        Some(_) => false,
        None => entry
            .fields
            .get("error")
            .is_some_and(|error| error.contains("retry limit exceeded")),
    };
    if !replayable {
        return Ok(false);
    }
    let replay_count = entry
        .fields
        .get("replay_count")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    if replay_count >= MAX_REPLAY_ATTEMPTS {
        return Ok(false);
    }
    let next_count = replay_count + 1;
    let mut command = redis::cmd("XADD");
    command.arg(USAGE_STREAM).arg("*");
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    if let Some(schema_version) = entry.fields.get("schema_version") {
        fields.insert("schema_version".to_owned(), schema_version.clone());
    }
    if let Some(request_id) = entry.fields.get("request_id") {
        fields.insert("request_id".to_owned(), request_id.clone());
    }
    fields.insert("payload".to_owned(), payload.to_owned());
    fields.insert("replay_count".to_owned(), next_count.to_string());
    for (key, value) in &fields {
        command.arg(key).arg(value);
    }
    let new_id: String = command
        .query_async(conn)
        .await
        .map_err(|error| error.to_string())?;
    let _: i64 = redis::cmd("XDEL")
        .arg(USAGE_DLQ)
        .arg(&entry.id)
        .query_async(conn)
        .await
        .map_err(|error| error.to_string())?;
    tracing::info!(
        dlq_id = %entry.id,
        stream_id = %new_id,
        request_id = entry.fields.get("request_id").map(String::as_str).unwrap_or(""),
        replay_count = next_count,
        "DLQ entry replayed from admin API"
    );
    Ok(true)
}
