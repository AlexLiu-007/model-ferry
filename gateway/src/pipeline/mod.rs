//! 请求管线模块：对外入口 `chat_completions`、`responses`、`messages`、`gemini_generate_content`、`models_response`、`estimate_tpm_tokens`。
//!
//! - `chat`：四入口共用主流程（鉴权/限流/预留/路由转发（透传/翻译）/流式/结算/事件）。
//! - `telemetry`：`AttemptRecord`/`EventFields`/perf 裁剪/事实与 token 统计。
//! - `models`：`/v1/models` 响应与 TPM 估算辅助。

mod chat;
mod guards;
mod models;
mod stream;
mod telemetry;

pub use chat::{chat_completions, gemini_generate_content, messages, responses};
pub use models::{
    estimate_tpm_tokens, gemini_model_response, gemini_models_response, model_by_id_response,
    models_response,
};

use axum::http::HeaderValue;
use axum::response::Response;

/// 安全设置响应头（忽略非法头值）。
pub(crate) fn set_header(response: &mut Response, name: &'static str, value: &str) {
    if let Ok(parsed) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, parsed);
    }
}
