//! 系统设置：白名单键值 + 管理端读写 + portal 行为开关读取。
//!
//! - `GET /api/admin/v1/settings`（任意管理员）与 `PATCH /api/admin/v1/settings`（仅 super_admin）；
//! - 设置读取固定使用 primary（读己之写），写入与 `settings.update` 审计同事务（无实际变化不写审计）；
//! - portal 注册/邀请开关通过 [`service::get_bool`] 在 primary 上按请求读取（无缓存）。

pub mod dto;
pub mod repository;
pub mod service;
