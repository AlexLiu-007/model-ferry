//! 对话补全端点：`POST /v1/chat/completions`（OpenAI Chat 兼容入口，流式/非流式）。

use crate::api::meta::RequestMeta;
use crate::pipeline;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use std::sync::Arc;

pub(crate) async fn chat_completions(
    State(state): State<Arc<AppState>>,
    Extension(meta): Extension<RequestMeta>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    pipeline::chat_completions(state, meta, headers, body).await
}
