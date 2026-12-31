//! 用量日志 / 仪表盘 / 报表：只读垂直切片。
//!
//! 全部查询基于 `usage_requests`（一次请求一行），`usage_attempts` 仅用于请求详情下钻；
//! `UsageService` 固定使用 `DbPools::reader()`，模块内无任何 INSERT/UPDATE/DELETE。

pub mod dto;
pub mod export;
pub mod repository;
pub mod service;
pub mod validation;
