use crate::api::error::ApiError;
use crate::state::AppState;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;

pub const GATEWAY_TOKEN_HEADER: &str = "x-gateway-token";

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// 校验 `X-Gateway-Token` 与 env `GATEWAY_INTERNAL_TOKEN`：
/// - 未配置 token → 503（不暴露配置细节，避免端点被误用）；
/// - 缺少头 → 401；值不匹配/非 ASCII → 403。
pub fn authorize(state: &AppState, headers: &HeaderMap, request_id: &str) -> Result<(), Response> {
    let Some(expected) = state.gateway_internal_token.as_deref() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "gateway_internal_unavailable",
            "gateway internal endpoint unavailable",
        )
        .into_response(request_id));
    };
    let Some(raw) = headers.get(GATEWAY_TOKEN_HEADER) else {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "gateway token required",
        )
        .into_response(request_id));
    };
    let Ok(provided) = raw.to_str() else {
        return Err(ApiError::forbidden().into_response(request_id));
    };
    if constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
        Ok(())
    } else {
        Err(ApiError::forbidden().into_response(request_id))
    }
}
