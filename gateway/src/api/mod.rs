//! HTTP API 层：错误模型、OpenAPI 文档与路由处理器。

pub mod error;
pub mod meta;
pub mod openapi;
pub mod routes;

pub use error::ApiError;
