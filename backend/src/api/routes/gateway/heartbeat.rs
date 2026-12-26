use crate::api::error::ApiError;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::gateway::auth::authorize;
use crate::modules::gateway::dto::{HeartbeatRequest, NodeHeartbeatRecord};
use crate::state::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use serde_json::{json, Value};

const MAX_NODE_ID_CHARS: usize = 128;

pub async fn heartbeat(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    headers: HeaderMap,
    payload: Result<Json<HeartbeatRequest>, JsonRejection>,
) -> Response {
    if let Err(response) = authorize(&state, &headers, &request_id.0) {
        return response;
    }
    let Ok(Json(request)) = payload else {
        return ApiError::invalid_request().into_response(&request_id.0);
    };
    let node_id = request.node_id.trim();
    if node_id.is_empty()
        || node_id.chars().count() > MAX_NODE_ID_CHARS
        || node_id.chars().any(char::is_control)
    {
        return ApiError::invalid_request().into_response(&request_id.0);
    }
    let config_revision = request.config_revision.unwrap_or(0);
    let fx_revision = request.fx_revision.unwrap_or(0);
    if config_revision < 0 || fx_revision < 0 {
        return ApiError::invalid_request().into_response(&request_id.0);
    }
    let record = NodeHeartbeatRecord {
        node_id: node_id.to_owned(),
        config_revision,
        fx_revision,
        started_at: request.started_at.unwrap_or(Value::Null),
        received_at: Utc::now(),
    };
    state
        .gateway_nodes
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(node_id.to_owned(), record.clone());
    Json(json!({
        "status": "ok",
        "node_id": record.node_id,
        "config_revision": record.config_revision,
        "fx_revision": record.fx_revision,
        "received_at": record.received_at,
    }))
    .into_response()
}
