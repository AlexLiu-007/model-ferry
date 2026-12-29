//! 模型列表响应与 TPM 估算辅助。

use super::set_header;
use crate::snapshot::{CompiledSnapshot, VirtualKeyCfg};
use crate::upstream::{estimate_prompt_tokens, requested_max_tokens};
use axum::body::Body;
use axum::response::Response;
use serde_json::{json, Value};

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
        .map(|alias| {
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
        })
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

/// 供测试与内部使用：估算 TPM 成本。
pub fn estimate_tpm_tokens(body: &Value) -> i64 {
    estimate_prompt_tokens(body).saturating_add(requested_max_tokens(body))
}
