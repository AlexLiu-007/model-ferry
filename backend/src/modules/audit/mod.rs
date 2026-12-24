//! 审计日志查询：只读垂直切片。
//!
//! 列表固定使用 `DbPools::reader()`，支持动作、对象、操作者与时间范围筛选；
//! 查询本身不写审计（读操作不放大审计表）。

pub mod dto;
pub mod repository;
pub mod service;
