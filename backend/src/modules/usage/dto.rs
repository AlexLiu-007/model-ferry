use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct AdminUsageRequestsQuery {
    pub keyword: Option<String>,
    pub tenant_id: Option<String>,
    pub model: Option<String>,
    pub status: Option<String>,
    pub key_prefix: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct PortalUsageRequestsQuery {
    pub keyword: Option<String>,
    pub model: Option<String>,
    pub status: Option<String>,
    pub key_prefix: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct UsageOverviewQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Deserialize)]
pub struct AdminUsageReportQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub tenant_id: Option<String>,
    pub group_by: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct PortalUsageReportQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub group_by: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageRequestItem {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub user_id: Option<Uuid>,
    pub model: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub status: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub currency: String,
    pub estimated: bool,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub attempt_count: i32,
    pub error_message: String,
    pub created_at: DateTime<Utc>,
}

#[derive(FromRow)]
pub struct UsageRequestDetailRow {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub user_id: Option<Uuid>,
    pub model: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub status: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub currency: String,
    pub estimated: bool,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub attempt_count: i32,
    pub error_message: String,
    pub created_at: DateTime<Utc>,
    pub price_snapshot: serde_json::Value,
    pub raw_usage: serde_json::Value,
}

impl UsageRequestDetailRow {
    pub fn into_detail(self, attempts: Vec<UsageAttemptItem>) -> UsageRequestDetail {
        UsageRequestDetail {
            request_id: self.request_id,
            tenant_id: self.tenant_id,
            tenant_name: self.tenant_name,
            key_id: self.key_id,
            key_prefix: self.key_prefix,
            key_name: self.key_name,
            user_id: self.user_id,
            model: self.model,
            channel_id: self.channel_id,
            channel_name: self.channel_name,
            status: self.status,
            error_class: self.error_class,
            http_status: self.http_status,
            prompt_tokens: self.prompt_tokens,
            completion_tokens: self.completion_tokens,
            cached_input_tokens: self.cached_input_tokens,
            cache_write_tokens: self.cache_write_tokens,
            reasoning_tokens: self.reasoning_tokens,
            total_tokens: self.total_tokens,
            cost_micro: self.cost_micro,
            upstream_cost_micro: self.upstream_cost_micro,
            currency: self.currency,
            estimated: self.estimated,
            ttft_ms: self.ttft_ms,
            duration_ms: self.duration_ms,
            attempt_count: self.attempt_count,
            error_message: self.error_message,
            created_at: self.created_at,
            price_snapshot: self.price_snapshot,
            raw_usage: self.raw_usage,
            attempts,
        }
    }
}

#[derive(Serialize)]
pub struct UsageRequestDetail {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub user_id: Option<Uuid>,
    pub model: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub status: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub currency: String,
    pub estimated: bool,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub attempt_count: i32,
    pub error_message: String,
    pub created_at: DateTime<Utc>,
    pub price_snapshot: serde_json::Value,
    pub raw_usage: serde_json::Value,
    pub attempts: Vec<UsageAttemptItem>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageAttemptItem {
    pub attempt_index: i32,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub upstream_model: String,
    pub status: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub error_message: String,
    pub raw_usage: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct UsageRequestListResponse {
    pub items: Vec<UsageRequestItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(FromRow)]
pub struct OverviewTotalsRow {
    pub requests: i64,
    pub success_count: i64,
    pub error_count: i64,
    pub canceled_count: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cache_write_tokens: i64,
    pub cached_input_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub avg_ttft_ms: i64,
    pub avg_duration_ms: i64,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageDay {
    pub date: String,
    pub requests: i64,
    pub tokens: i64,
    pub cost_micro: i64,
}

#[derive(Serialize)]
pub struct UsageOverview {
    pub requests: i64,
    pub success_count: i64,
    pub error_count: i64,
    pub canceled_count: i64,
    pub success_rate: f64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cache_write_tokens: i64,
    pub cached_input_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub profit_micro: i64,
    pub avg_ttft_ms: i64,
    pub avg_duration_ms: i64,
    pub days: Vec<UsageDay>,
}

#[derive(FromRow)]
pub struct UsageReportRow {
    pub key_id: Option<Uuid>,
    pub key_prefix: Option<String>,
    pub key_name: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub tenant_name: Option<String>,
    pub model: Option<String>,
    pub channel_id: Option<Uuid>,
    pub channel_name: Option<String>,
    pub requests: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
}

/// 报表聚合行：仅当前 `group_by` 维度字段有值，其余维度字段为 `None` 且不序列化（`skip_serializing_if`）。
#[derive(Serialize)]
pub struct UsageReportItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tenant_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tenant_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    pub requests: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub profit_micro: i64,
}

impl From<UsageReportRow> for UsageReportItem {
    fn from(row: UsageReportRow) -> Self {
        Self {
            key_id: row.key_id,
            key_prefix: row.key_prefix,
            key_name: row.key_name,
            tenant_id: row.tenant_id,
            tenant_name: row.tenant_name,
            model: row.model,
            channel_id: row.channel_id,
            channel_name: row.channel_name,
            requests: row.requests,
            prompt_tokens: row.prompt_tokens,
            completion_tokens: row.completion_tokens,
            total_tokens: row.total_tokens,
            cost_micro: row.cost_micro,
            upstream_cost_micro: row.upstream_cost_micro,
            profit_micro: crate::modules::usage::validation::profit_micro(
                row.cost_micro,
                row.upstream_cost_micro,
            ),
        }
    }
}

#[derive(Serialize)]
pub struct UsageReportResponse {
    pub items: Vec<UsageReportItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
