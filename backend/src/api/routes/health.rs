use crate::api::error::ApiError;
use crate::api::middleware::request_id::RequestId;
use crate::state::AppState;
use axum::extract::{Extension, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use std::time::Duration;

const READYZ_TIMEOUT: Duration = Duration::from_secs(2);

pub async fn livez() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

pub async fn readyz(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
) -> Response {
    let check = tokio::time::timeout(READYZ_TIMEOUT, state.db.health_check(READYZ_TIMEOUT)).await;
    match check {
        Ok(Ok(())) => Json(json!({ "status": "ok" })).into_response(),
        Ok(Err(err)) => {
            tracing::warn!(
                error = %mf_obs::redact_credentials(&err.to_string()),
                "readiness check failed"
            );
            ApiError::service_unavailable().into_response(&request_id.0)
        }
        Err(_) => {
            tracing::warn!("readiness check timed out");
            ApiError::service_unavailable().into_response(&request_id.0)
        }
    }
}
