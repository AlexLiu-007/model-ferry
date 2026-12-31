//! Anthropic Messages 端点：`POST /v1/messages` 与 `POST /v1/messages/count_tokens`
//! （`x-api-key` 或 Bearer；同协议透传或跨协议翻译）。

use crate::api::error::ApiError;
use crate::api::meta::{trace_id_from_headers, RequestMeta};
use crate::auth::{authenticate_key_for_protocol, check_model_allowed};
use crate::pipeline;
use crate::state::AppState;
use crate::upstream::estimate_prompt_tokens;
use axum::body::{Body, Bytes};
use axum::extract::{Extension, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;
use chrono::Utc;
use mf_proto::ANTHROPIC_MESSAGES;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) async fn messages(
    State(state): State<Arc<AppState>>,
    Extension(meta): Extension<RequestMeta>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    pipeline::messages(state, meta, headers, body).await
}

/// Anthropic `POST /v1/messages/count_tokens`：按现有虚拟 Key 鉴权 + 模型白名单校验，
/// 用网关字符/媒体启发式估算器返回 `{input_tokens}`（近似估算，不等同官方 tokenizer）。
pub(crate) async fn count_tokens(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let trace_id = trace_id_from_headers(&headers);
    let result: Result<Response, ApiError> = async {
        let snapshot = state.snapshot().ok_or_else(|| {
            ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
        })?;
        let (key, _tenant) = authenticate_key_for_protocol(
            &snapshot,
            &headers,
            Utc::now().fixed_offset(),
            ANTHROPIC_MESSAGES,
        )?;
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| ApiError::bad_request("Request body must be valid JSON."))?;
        if !value.is_object() {
            return Err(ApiError::bad_request("Request body must be a JSON object."));
        }
        let model = value
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .ok_or_else(|| {
                ApiError::bad_request("Missing required parameter: model.").with_param("model")
            })?;
        check_model_allowed(key, model)?;
        let input_tokens = estimate_prompt_tokens(&value).max(0);
        let body = json!({"input_tokens": input_tokens}).to_string();
        let mut response = Response::new(Body::from(body));
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        if let Ok(value) = HeaderValue::from_str(&trace_id) {
            response
                .headers_mut()
                .insert(header::HeaderName::from_static("x-trace-id"), value);
        }
        Ok(response)
    }
    .await;
    match result {
        Ok(response) => response,
        Err(error) => error.into_protocol_response(ANTHROPIC_MESSAGES),
    }
}
