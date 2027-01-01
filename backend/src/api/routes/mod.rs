pub mod admin;
pub mod fallback;
pub mod gateway;
pub mod health;
pub mod metrics;
pub mod portal;

use crate::api::middleware::client_ip::client_ip_middleware;
use crate::api::middleware::request_id::request_id_middleware;
use crate::api::middleware::security_headers::security_headers_middleware;
use crate::state::AppState;
use axum::middleware;
use axum::routing::get;
use axum::Router;

pub const ADMIN_API_PREFIX: &str = "/api/admin/v1";

pub fn parse_i64(value: Option<&str>, default: i64) -> Option<i64> {
    match value {
        None => Some(default),
        Some(raw) => raw.parse::<i64>().ok(),
    }
}

pub fn csv_attachment_response(body: String) -> axum::response::Response {
    use axum::http::{header, HeaderValue};
    let mut response = axum::response::Response::new(axum::body::Body::from(body));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"usage-report.csv\""),
    );
    response
}
pub const PORTAL_API_PREFIX: &str = "/api/portal/v1";
pub const GATEWAY_API_PREFIX: &str = "/internal/gateway/v1";

pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/livez", get(health::livez))
        .route("/readyz", get(health::readyz))
        .route("/metrics", get(metrics::metrics))
        .nest(ADMIN_API_PREFIX, admin::router())
        .nest(PORTAL_API_PREFIX, portal::router())
        .nest(GATEWAY_API_PREFIX, gateway::router())
        .fallback(fallback::not_found)
        .method_not_allowed_fallback(fallback::method_not_allowed)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            request_id_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            client_ip_middleware,
        ))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}
