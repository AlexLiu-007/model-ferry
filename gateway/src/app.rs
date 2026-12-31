//! 对外 HTTP 入口：路由装配（`build_app`）。
//!
//! 入口链：`main.rs` 启动 → `app::build_app` 装配路由 → `api::routes::*` 处理器
//! → `pipeline`（鉴权/限流/路由/转发/结算）与 `observability` 等业务模块。

use crate::api::meta::{request_meta_middleware, trace_id_from_headers};
use crate::api::routes::{
    chat_completions, docs, gemini, health, messages, metrics, models, responses,
};
use crate::state::AppState;
use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use std::sync::Arc;

const PERMISSIONS_POLICY: &str = "camera=(), microphone=(), geolocation=()";

fn apply_security_headers(headers: &mut HeaderMap, is_api: bool) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(PERMISSIONS_POLICY),
    );
    if is_api {
        headers
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
}

async fn security_headers_middleware(request: Request, next: Next) -> Response {
    let is_api = request.uri().path().starts_with("/v1/");
    let mut response = next.run(request).await;
    apply_security_headers(response.headers_mut(), is_api);
    response
}

/// 所有响应都带 `x-trace-id`（优先回显请求头合法值，否则生成 `mf-xxxxxxx-xxxxxx`）；错误响应若缺 `x-request-id` 用 trace id 兜底。
async fn trace_id_middleware(request: Request, next: Next) -> Response {
    let trace_id = trace_id_from_headers(request.headers());
    let mut response = next.run(request).await;
    let is_error = response.status().is_client_error() || response.status().is_server_error();
    let headers = response.headers_mut();
    if !headers.contains_key("x-trace-id") {
        if let Ok(value) = HeaderValue::from_str(&trace_id) {
            headers.insert(HeaderName::from_static("x-trace-id"), value);
        }
    }
    if is_error && !headers.contains_key("x-request-id") {
        if let Ok(value) = HeaderValue::from_str(&trace_id) {
            headers.insert(HeaderName::from_static("x-request-id"), value);
        }
    }
    response
}

pub fn build_app(state: Arc<AppState>) -> Router {
    let meta_state = Arc::clone(&state);
    Router::new()
        .route("/", get(docs::redirect_root))
        .route("/docs", get(docs::docs_page))
        .route("/openapi.json", get(docs::openapi_json))
        .route("/healthz", get(health::healthz))
        .route("/livez", get(health::livez))
        .route("/readyz", get(health::readyz))
        .route("/metrics", get(metrics::metrics))
        .route("/v1/models", get(models::models))
        .route("/v1/models/{model}", get(models::model_by_id))
        .route(
            "/v1/chat/completions",
            post(chat_completions::chat_completions),
        )
        .route("/v1/responses", post(responses::responses))
        .route("/v1/messages", post(messages::messages))
        .route("/v1/messages/count_tokens", post(messages::count_tokens))
        .route("/v1beta/models", get(gemini::list_models))
        .route(
            "/v1beta/models/{model}",
            get(gemini::get_model).post(gemini::generate_content),
        )
        .layer(middleware::from_fn(trace_id_middleware))
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(middleware::from_fn_with_state(
            meta_state,
            request_meta_middleware,
        ))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_security_headers_and_api_cache_policy() {
        let mut api_headers = HeaderMap::new();
        apply_security_headers(&mut api_headers, true);
        assert_eq!(
            api_headers
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            api_headers
                .get(header::X_FRAME_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            api_headers
                .get(header::REFERRER_POLICY)
                .and_then(|value| value.to_str().ok()),
            Some("no-referrer")
        );
        assert_eq!(
            api_headers
                .get("permissions-policy")
                .and_then(|value| value.to_str().ok()),
            Some(PERMISSIONS_POLICY)
        );
        assert_eq!(
            api_headers
                .get(header::CACHE_CONTROL)
                .and_then(|value| value.to_str().ok()),
            Some("no-store")
        );

        let mut docs_headers = HeaderMap::new();
        docs_headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=60"),
        );
        apply_security_headers(&mut docs_headers, false);
        assert_eq!(
            docs_headers
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            docs_headers
                .get(header::CACHE_CONTROL)
                .and_then(|value| value.to_str().ok()),
            Some("public, max-age=60")
        );
    }

    #[tokio::test]
    async fn router_builds_with_all_compat_routes() {
        let config =
            crate::config::GatewayConfig::for_tests("redis://127.0.0.1:1/0".to_owned(), [5u8; 32]);
        let state = AppState::new(config).await.expect("state");
        let _router = build_app(state);
    }
}
