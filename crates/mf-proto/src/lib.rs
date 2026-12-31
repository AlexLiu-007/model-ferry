//! `mf-proto`：ModelFerry 多协议翻译纯库（无 IO / 网络 / 时钟 / 随机）。
//!
//! - [`ir`]：统一内部表示（ChatRequest / ChatResponse / StreamEvent / 错误 / usage 映射）。
//! - [`capabilities`]：入口 × 上游能力矩阵与请求特性校验（不支持时返回明确的 `unsupported_capability`）。
//! - [`entry`]：入口适配器（客户端协议 → IR；IR → 响应 / SSE / 错误）：
//!   `openai_chat`、`openai_responses`、`anthropic_messages`、`gemini_generate_content`。
//! - [`upstream`]：上游适配器（IR → 上游请求；上游响应 / SSE → IR；原始 usage 捕获）：
//!   `openai_chat`、`openai_responses`、`anthropic_messages`、`gemini_generate_content`。

pub mod capabilities;
pub mod entry;
pub mod error;
pub mod ir;
pub mod upstream;

pub use error::{ProtoError, ProtocolError};
pub use ir::{
    ANTHROPIC_MESSAGES, GEMINI_GENERATE_CONTENT, IMPLEMENTED_PROTOCOLS, OPENAI_CHAT,
    OPENAI_RESPONSES,
};

/// 协议展示名（未知协议返回原值兜底）。
pub fn protocol_label(protocol: &str) -> &str {
    match protocol {
        OPENAI_CHAT => "OpenAI Chat",
        OPENAI_RESPONSES => "OpenAI Responses",
        ANTHROPIC_MESSAGES => "Anthropic Messages",
        GEMINI_GENERATE_CONTENT => "Gemini generateContent",
        other => other,
    }
}
