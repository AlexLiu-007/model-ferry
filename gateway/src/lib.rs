//! `mf-gateway` 库：路由、状态与请求管线（供 bin 与集成测试复用）。
#![recursion_limit = "256"]
#![allow(clippy::result_large_err)]

pub mod auth;
pub mod billing;
pub mod config;
pub mod crypto;
pub mod error;
pub mod event;
pub mod ledger;
pub mod metrics;
pub mod pipeline;
pub mod ratelimit;
pub mod redis_client;
pub mod route;
pub mod snapshot;
pub mod state;
pub mod upstream;

use crate::auth::authenticate_key;
use crate::error::ApiError;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({"status": "ok"}))
}

async fn livez() -> &'static str {
    "ok"
}

async fn readyz(State(state): State<Arc<AppState>>) -> Response {
    if state.snapshot().is_some() {
        (StatusCode::OK, "ready").into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "snapshot not loaded").into_response()
    }
}

async fn metrics_handler(State(state): State<Arc<AppState>>) -> Response {
    let body = state.metrics.render();
    let mut response = Response::new(axum::body::Body::from(body));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

async fn models_handler(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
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

async fn chat_completions_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    pipeline::chat_completions(state, headers, body).await
}

pub fn build_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/livez", get(livez))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics_handler))
        .route("/v1/models", get(models_handler))
        .route("/v1/chat/completions", post(chat_completions_handler))
        .with_state(state)
}
