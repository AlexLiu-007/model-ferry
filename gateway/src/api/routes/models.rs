//! 模型列表端点：`GET /v1/models`、`GET /v1/models/{model}`（Bearer / x-api-key / x-goog-api-key / ?key=；
//! 仅返回/可见该 Key 可访问的 active 已上架模型）。

use crate::api::error::ApiError;
use crate::api::meta::trace_id_from_headers;
use crate::auth::authenticate_key_flexible;
use crate::pipeline;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

fn snapshot_or_unavailable(
    state: &AppState,
) -> Result<Arc<crate::snapshot::CompiledSnapshot>, ApiError> {
    state.snapshot().ok_or_else(|| {
        ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
    })
}

pub(crate) async fn models(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let snapshot = match snapshot_or_unavailable(&state) {
        Ok(snapshot) => snapshot,
        Err(error) => return error.into_response(),
    };
    let now = Utc::now().fixed_offset();
    let trace_id = trace_id_from_headers(&headers);
    match authenticate_key_flexible(
        &snapshot,
        &headers,
        query.get("key").map(String::as_str),
        now,
    ) {
        Ok((key, _tenant)) => pipeline::models_response(&snapshot, key, &trace_id),
        Err(error) => {
            state
                .metrics
                .record_request("auth_error", "models", Some(&error.code));
            error.into_response()
        }
    }
}

pub(crate) async fn model_by_id(
    State(state): State<Arc<AppState>>,
    Path(model): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let snapshot = match snapshot_or_unavailable(&state) {
        Ok(snapshot) => snapshot,
        Err(error) => return error.into_response(),
    };
    let now = Utc::now().fixed_offset();
    let trace_id = trace_id_from_headers(&headers);
    match authenticate_key_flexible(
        &snapshot,
        &headers,
        query.get("key").map(String::as_str),
        now,
    ) {
        Ok((key, _tenant)) => {
            match pipeline::model_by_id_response(&snapshot, key, &model, &trace_id) {
                Ok(response) => response,
                Err(error) => error.into_response(),
            }
        }
        Err(error) => {
            state
                .metrics
                .record_request("auth_error", "models", Some(&error.code));
            error.into_response()
        }
    }
}
