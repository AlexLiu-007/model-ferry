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

pub(crate) async fn models(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(snapshot) = state.snapshot() else {
        return ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
            .into_response();
    };
    let now = Utc::now().fixed_offset();
    match authenticate_key(&snapshot, &headers, now) {
        Ok((key, _tenant)) => {
            let trace_id = headers
                .get("x-trace-id")
                .and_then(|value| value.to_str().ok())
                .map(str::trim)
                .filter(|value| !value.is_empty() && value.len() <= 128)
                .map(str::to_owned)
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            pipeline::models_response(&snapshot, key, &trace_id)
        }
        Err(error) => {
            state
                .metrics
                .record_request("auth_error", "models", Some(&error.code));
            error.into_response()
        }
    }
}
