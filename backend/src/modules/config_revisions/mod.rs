//! 配置版本查询：只读垂直切片。
//!
//! 版本行由迁移 `0014`/`0028` 中配置表上的 AFTER 触发器自动写入（共 10 张）；列表与最新版本均走
//! `DbPools::reader()`，按 `created_at DESC, id DESC` 排序（最新版本按 `id` 最大）。

pub mod dto;
pub mod repository;
pub mod service;
