//! OpenAI Responses 端点：`POST /v1/responses`（流式/非流式；同协议透传或跨协议翻译）。

use crate::api::meta::RequestMeta;
use crate::pipeline;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use std::sync::Arc;

pub(crate) async fn responses(
    State(state): State<Arc<AppState>>,
    Extension(meta): Extension<RequestMeta>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    pipeline::responses(state, meta, headers, body).await
}
