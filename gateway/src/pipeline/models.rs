//! 模型列表响应与 TPM 估算辅助。

use super::set_header;
use crate::api::error::ApiError;
use crate::snapshot::{CompiledAlias, CompiledSnapshot, VirtualKeyCfg};
use crate::upstream::{estimate_prompt_tokens, requested_max_tokens};
use axum::body::Body;
use axum::response::Response;
use serde_json::{json, Value};

fn alias_model_json(alias: &CompiledAlias) -> Value {
    json!({
        "id": alias.name,
        "object": "model",
        "created": alias.created_at.unwrap_or(0),
        "owned_by": if alias.owned_by.is_empty() { "model-ferry" } else { alias.owned_by.as_str() },
        "description": alias.description,
        "thinking_enabled": alias.thinking_enabled,
        "reasoning_effort": alias.reasoning_effort,
        "supported_entry_protocols": alias.entry_protocols,
        "limit": {
            "context": alias.max_context_tokens,
            "output": alias.max_output_tokens
        },
        "modalities": {
            "input": alias.input_modalities,
            "output": alias.output_modalities
        }
    })
}

fn visible_alias<'a>(
    snapshot: &'a CompiledSnapshot,
    key: &VirtualKeyCfg,
    model: &str,
) -> Option<&'a CompiledAlias> {
    snapshot
        .aliases
        .get(&model.trim().to_ascii_lowercase())
        .filter(|alias| alias.is_listed())
        .filter(|alias| crate::auth::key_allows_model(key, &alias.name))
}

/// `/v1/models` 可访问的 active 已上架模型列表。
pub fn models_response(
    snapshot: &CompiledSnapshot,
    key: &VirtualKeyCfg,
    trace_id: &str,
) -> Response {
    let mut data: Vec<Value> = snapshot
        .aliases
        .values()
        .filter(|alias| alias.is_listed())
        .filter(|alias| crate::auth::key_allows_model(key, &alias.name))
        .map(alias_model_json)
        .collect();
    data.sort_by(|a, b| {
        a.get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("id").and_then(Value::as_str).unwrap_or(""))
    });
    let body = json!({"object": "list", "data": data});
    let mut response = Response::new(Body::from(body.to_string()));
    set_header(&mut response, "content-type", "application/json");
    set_header(&mut response, "x-trace-id", trace_id);
    response
}

/// `GET /v1/models/{model}`：OpenAI 单模型格式；不可见/未上架返回 404。
pub fn model_by_id_response(
    snapshot: &CompiledSnapshot,
    key: &VirtualKeyCfg,
    model: &str,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let alias = visible_alias(snapshot, key, model).ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "model_not_found",
            "The model does not exist.",
        )
    })?;
    let mut response = Response::new(Body::from(alias_model_json(alias).to_string()));
    set_header(&mut response, "content-type", "application/json");
    set_header(&mut response, "x-trace-id", trace_id);
    Ok(response)
}

fn gemini_model_json(alias: &CompiledAlias) -> Value {
    let mut value = json!({
        "name": format!("models/{}", alias.name),
        "displayName": alias.name,
        "description": alias.description,
        "version": alias.active_version,
        "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]
    });
    if let Some(limit) = alias.max_context_tokens {
        value["inputTokenLimit"] = json!(limit);
    }
    if let Some(limit) = alias.max_output_tokens {
        value["outputTokenLimit"] = json!(limit);
    }
    value
}

/// `GET /v1beta/models`（Gemini 模型列表格式；同样按 active/listed/allowed_models 过滤）。
pub fn gemini_models_response(
    snapshot: &CompiledSnapshot,
    key: &VirtualKeyCfg,
    trace_id: &str,
) -> Response {
    let mut models: Vec<Value> = snapshot
        .aliases
        .values()
        .filter(|alias| alias.is_listed())
        .filter(|alias| crate::auth::key_allows_model(key, &alias.name))
        .map(gemini_model_json)
        .collect();
    models.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("name").and_then(Value::as_str).unwrap_or(""))
    });
    let body = json!({"models": models});
    let mut response = Response::new(Body::from(body.to_string()));
    set_header(&mut response, "content-type", "application/json");
    set_header(&mut response, "x-trace-id", trace_id);
    response
}

/// `GET /v1beta/models/{model}`（Gemini 单模型格式；支持 `models/<alias>` 或裸别名）。
pub fn gemini_model_response(
    snapshot: &CompiledSnapshot,
    key: &VirtualKeyCfg,
    model: &str,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let normalized = model.trim().trim_start_matches("models/");
    let alias = visible_alias(snapshot, key, normalized).ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "model_not_found",
            "The model does not exist.",
        )
    })?;
    let mut response = Response::new(Body::from(gemini_model_json(alias).to_string()));
    set_header(&mut response, "content-type", "application/json");
    set_header(&mut response, "x-trace-id", trace_id);
    Ok(response)
}

/// 供测试与内部使用：估算 TPM 成本。
pub fn estimate_tpm_tokens(body: &Value) -> i64 {
    estimate_prompt_tokens(body).saturating_add(requested_max_tokens(body))
}
