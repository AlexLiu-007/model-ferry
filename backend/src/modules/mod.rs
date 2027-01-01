//! 业务功能模块（垂直切片），可被 `api/routes/{admin,portal,gateway}` 复用。
//!
//! 每个模块按 `modules/<feature>/{mod.rs,service.rs,repository.rs,dto.rs,error.rs}` 组织；
//! 写操作使用 `DbPools::writer()`，读操作使用 `DbPools::reader()`。

pub mod admin_users;
pub mod audit;
pub mod auth;
pub mod billing;
pub mod billing_items;
pub mod billing_schedules;
pub mod channel_expiry;
pub mod channels;
pub mod common;
pub mod config_revisions;
pub mod email_verification;
pub mod fx;
pub mod gateway;
pub mod holidays;
pub mod mail;
pub mod model_versions;
pub mod models;
pub mod notifications;
pub mod portal_auth;
pub mod portal_permissions;
pub mod prices;
pub mod protocols;
pub mod providers;
pub mod recharge;
pub mod route_targets;
pub mod settings;
pub mod tenant_discounts;
pub mod tenant_invites;
pub mod tenant_rate_limits;
pub mod tenants;
pub mod usage;
pub mod usage_mappings;
pub mod users;
pub mod virtual_keys;
pub mod wallets;
