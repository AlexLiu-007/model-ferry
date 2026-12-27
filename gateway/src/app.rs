//! 对外 HTTP 入口：路由装配（`build_app`）。
//!
//! 入口链：`main.rs` 启动 → `app::build_app` 装配路由 → `api::routes::*` 处理器
//! → `pipeline`（鉴权/限流/路由/转发/结算）与 `observability` 等业务模块。

use crate::api::routes::{chat_completions, docs, health, messages, metrics, models, responses};
use crate::state::AppState;
use axum::routing::{get, post};
use axum::Router;
use std::sync::Arc;

pub fn build_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(docs::redirect_root))
        .route("/docs", get(docs::docs_page))
        .route("/openapi.json", get(docs::openapi_json))
        .route("/healthz", get(health::healthz))
        .route("/livez", get(health::livez))
        .route("/readyz", get(health::readyz))
        .route("/metrics", get(metrics::metrics))
        .route("/v1/models", get(models::models))
        .route(
            "/v1/chat/completions",
            post(chat_completions::chat_completions),
        )
        .route("/v1/responses", post(responses::responses))
        .route("/v1/messages", post(messages::messages))
        .with_state(state)
}
