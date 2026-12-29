use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// 触发器会写入 `config_revisions.table_name` 的配置表白名单（与迁移 CHECK 一致）。
pub const CONFIG_TABLE_NAMES: [&str; 18] = [
    "providers",
    "channels",
    "channel_keys",
    "model_aliases",
    "model_versions",
    "route_targets",
    "model_prices",
    "billing_items",
    "usage_mappings",
    "model_price_items",
    "billing_schedules",
    "virtual_keys",
    "tenants",
    "users",
    "holiday_calendar",
    "tenant_discounts",
    "system_settings",
    "tenant_rate_limits",
];

#[derive(Debug, Deserialize)]
pub struct ConfigRevisionsQuery {
    pub table_name: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct ConfigRevisionItem {
    pub id: i64,
    pub table_name: String,
    pub op: String,
    pub row_id: Option<String>,
    pub summary: String,
    pub author_type: String,
    pub detail: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ConfigRevisionListResponse {
    pub items: Vec<ConfigRevisionItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, FromRow)]
pub struct LatestRevisionRow {
    pub id: i64,
    pub table_name: String,
    pub op: String,
    pub summary: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct LatestRevisionResponse {
    pub revision: i64,
    pub table_name: Option<String>,
    pub op: Option<String>,
    pub summary: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

impl From<Option<LatestRevisionRow>> for LatestRevisionResponse {
    fn from(row: Option<LatestRevisionRow>) -> Self {
        match row {
            Some(row) => Self {
                revision: row.id,
                table_name: Some(row.table_name),
                op: Some(row.op),
                summary: Some(row.summary),
                created_at: Some(row.created_at),
            },
            None => Self {
                revision: 0,
                table_name: None,
                op: None,
                summary: None,
                created_at: None,
            },
        }
    }
}
