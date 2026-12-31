//! 对外 HTTP 路由处理器（薄封装，业务逻辑在 `pipeline` / `observability` 等模块）。

pub mod chat_completions;
pub mod docs;
pub mod gemini;
pub mod health;
pub mod messages;
pub mod metrics;
pub mod models;
pub mod responses;
