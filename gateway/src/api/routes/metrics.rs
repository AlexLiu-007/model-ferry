//! Prometheus 指标端点：`/metrics`（text/plain; version=0.0.4）。
//! 可选 `GATEWAY_METRICS_TOKEN`：设置后要求 `Authorization: Bearer <token>` 或 `X-Metrics-Token`。

use crate::api::error::ApiError;
use crate::state::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

fn constant_time_eq(expected: &str, provided: &str) -> bool {
    let expected = expected.as_bytes();
    let provided = provided.as_bytes();
    if expected.len() != provided.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in expected.iter().zip(provided) {
        diff |= left ^ right;
    }
    diff == 0
}

fn authorized(expected: &str, headers: &HeaderMap) -> bool {
    if let Some(provided) = headers
        .get("x-metrics-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if constant_time_eq(expected, provided) {
            return true;
        }
    }
    if let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
    {
        if let Some((scheme, token)) = raw.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") && constant_time_eq(expected, token.trim()) {
                return true;
            }
        }
    }
    false
}

pub(crate) async fn metrics(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(expected) = state.config.metrics_token.as_deref() {
        if !authorized(expected, &headers) {
            return ApiError::new(
                StatusCode::UNAUTHORIZED,
                "invalid_api_key",
                "Metrics token is required.",
            )
            .into_response();
        }
    }
    let body = state.metrics.render();
    let mut response = Response::new(axum::body::Body::from(body));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_authorization_accepts_bearer_and_header_token() {
        let mut headers = HeaderMap::new();
        assert!(!authorized("secret", &headers));
        headers.insert(header::AUTHORIZATION, "Bearer secret".parse().unwrap());
        assert!(authorized("secret", &headers));
        assert!(!authorized("other", &headers));
        let mut custom = HeaderMap::new();
        custom.insert("x-metrics-token", "secret".parse().unwrap());
        assert!(authorized("secret", &custom));
    }
}
