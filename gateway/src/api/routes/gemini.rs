//! Gemini 原生入口：`POST /v1beta/models/{model}:generateContent|streamGenerateContent`、
//! `GET /v1beta/models`、`GET /v1beta/models/{model}`。
//!
//! 模型名来自 URL 路径（`{model}:{action}`）；支持 `x-goog-api-key`、`?key=` 或 Bearer 鉴权。

use crate::api::error::ApiError;
use crate::api::meta::{trace_id_from_headers, RequestMeta};
use crate::auth::authenticate_key_flexible;
use crate::pipeline;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use chrono::Utc;
use mf_proto::GEMINI_GENERATE_CONTENT;
use std::collections::HashMap;
use std::sync::Arc;

fn endpoint_not_found() -> Response {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "The requested Gemini endpoint does not exist.",
    )
    .into_protocol_response(GEMINI_GENERATE_CONTENT)
}

fn snapshot_or_unavailable(
    state: &AppState,
) -> Result<Arc<crate::snapshot::CompiledSnapshot>, ApiError> {
    state.snapshot().ok_or_else(|| {
        ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
    })
}

pub(crate) async fn list_models(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let snapshot = match snapshot_or_unavailable(&state) {
        Ok(snapshot) => snapshot,
        Err(error) => return error.into_protocol_response(GEMINI_GENERATE_CONTENT),
    };
    let trace_id = trace_id_from_headers(&headers);
    match authenticate_key_flexible(
        &snapshot,
        &headers,
        query.get("key").map(String::as_str),
        Utc::now().fixed_offset(),
    ) {
        Ok((key, _tenant)) => pipeline::gemini_models_response(&snapshot, key, &trace_id),
        Err(error) => {
            state
                .metrics
                .record_request("auth_error", "models", Some(&error.code));
            error.into_protocol_response(GEMINI_GENERATE_CONTENT)
        }
    }
}

pub(crate) async fn get_model(
    State(state): State<Arc<AppState>>,
    Path(model): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let snapshot = match snapshot_or_unavailable(&state) {
        Ok(snapshot) => snapshot,
        Err(error) => return error.into_protocol_response(GEMINI_GENERATE_CONTENT),
    };
    let trace_id = trace_id_from_headers(&headers);
    match authenticate_key_flexible(
        &snapshot,
        &headers,
        query.get("key").map(String::as_str),
        Utc::now().fixed_offset(),
    ) {
        Ok((key, _tenant)) => {
            match pipeline::gemini_model_response(&snapshot, key, &model, &trace_id) {
                Ok(response) => response,
                Err(error) => error.into_protocol_response(GEMINI_GENERATE_CONTENT),
            }
        }
        Err(error) => {
            state
                .metrics
                .record_request("auth_error", "models", Some(&error.code));
            error.into_protocol_response(GEMINI_GENERATE_CONTENT)
        }
    }
}

fn validate_stream_alt(stream: bool, query: &HashMap<String, String>) -> Result<(), ApiError> {
    if !stream {
        return Ok(());
    }
    if let Some(alt) = query.get("alt").map(|alt| alt.trim()) {
        if !alt.is_empty() && alt != "sse" {
            return Err(ApiError::bad_request(format!(
                "Unsupported alt parameter `{alt}`; only `alt=sse` is supported."
            )));
        }
    }
    Ok(())
}

pub(crate) async fn generate_content(
    State(state): State<Arc<AppState>>,
    Extension(meta): Extension<RequestMeta>,
    Path(model_action): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    mut headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some((model, action)) = model_action.rsplit_once(':') else {
        return endpoint_not_found();
    };
    let model = model.trim();
    if model.is_empty() {
        return endpoint_not_found();
    }
    let stream = match action {
        "generateContent" => false,
        "streamGenerateContent" => true,
        _ => return endpoint_not_found(),
    };
    if let Err(error) = validate_stream_alt(stream, &query) {
        return error.into_protocol_response(GEMINI_GENERATE_CONTENT);
    }
    if !headers.contains_key("x-goog-api-key") {
        if let Some(key) = query
            .get("key")
            .map(|key| key.trim())
            .filter(|key| !key.is_empty())
        {
            if let Ok(value) = HeaderValue::from_str(key) {
                headers.insert("x-goog-api-key", value);
            }
        }
    }
    pipeline::gemini_generate_content(state, meta, headers, model.to_owned(), stream, body).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_alt_only_accepts_sse_or_omitted() {
        let mut query = HashMap::new();
        assert!(validate_stream_alt(true, &query).is_ok());
        query.insert("alt".to_owned(), "sse".to_owned());
        assert!(validate_stream_alt(true, &query).is_ok());
        query.insert("alt".to_owned(), "json".to_owned());
        let error = validate_stream_alt(true, &query).unwrap_err();
        assert_eq!(error.status.as_u16(), 400);
        assert!(validate_stream_alt(false, &query).is_ok());
    }
}
