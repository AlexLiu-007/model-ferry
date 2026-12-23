use crate::app::AppState;
use crate::error::error_response;
use crate::request_id::RequestId;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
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
    let check =
        tokio::time::timeout(READYZ_TIMEOUT, state.pools.health_check(READYZ_TIMEOUT)).await;
    match check {
        Ok(Ok(())) => Json(json!({ "status": "ok" })).into_response(),
        Ok(Err(err)) => {
            tracing::warn!(
                error = %mf_obs::redact_credentials(&err.to_string()),
                "readiness check failed"
            );
            not_ready(&request_id)
        }
        Err(_) => {
            tracing::warn!("readiness check timed out");
            not_ready(&request_id)
        }
    }
}

fn not_ready(request_id: &RequestId) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
        "database unavailable",
        &request_id.0,
    )
}

pub async fn not_found(Extension(request_id): Extension<RequestId>) -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "not_found",
        "resource not found",
        &request_id.0,
    )
}

pub async fn method_not_allowed(Extension(request_id): Extension<RequestId>) -> Response {
    error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "method not allowed",
        &request_id.0,
    )
}
