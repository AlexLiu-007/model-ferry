//! ModelFerry 网关库（`mf-gateway`）：只做模块声明与对外重导出。
//!
//! 入口链：`main.rs`（日志/配置/`AppState` 初始化/启动/优雅停机）→ `app::build_app`（路由装配）
//! → `api::routes::*`（HTTP 处理器）→ `pipeline` / `observability` / `ledger` 等业务模块。

#![recursion_limit = "512"]
#![allow(clippy::result_large_err)]

pub mod api;
pub mod app;
pub mod auth;
pub mod billing;
pub mod config;
pub mod infra;
pub mod ledger;
pub mod observability;
pub mod pipeline;
pub mod routing;
pub mod snapshot;
pub mod state;
pub mod upstream;

pub use app::build_app;
