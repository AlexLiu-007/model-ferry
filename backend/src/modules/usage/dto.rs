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
    pub model: Option<String>,
    pub group_by: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct PortalUsageReportQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub model: Option<String>,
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
    pub key_deleted: bool,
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
    pub sale_discount_bp: Option<i32>,
    pub sale_discount_source: Option<String>,
    pub channel_discount_bp: Option<i32>,
}

#[derive(FromRow)]
pub struct UsageRequestDetailRow {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub key_deleted: bool,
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
    pub sale_discount_bp: Option<i32>,
    pub sale_discount_source: Option<String>,
    pub channel_discount_bp: Option<i32>,
    pub price_snapshot: serde_json::Value,
    pub raw_usage: serde_json::Value,
    pub trace_id: String,
    pub upstream_model: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub upstream_request_id: String,
    pub upstream_ttft_ms: Option<i32>,
    pub queue_ms: i32,
    pub gateway_node: String,
    pub inflight_at_start: Option<i32>,
    pub perf: serde_json::Value,
    pub config_revision: Option<i64>,
    pub pricing_currency: Option<String>,
    pub fx_market_rate: Option<f64>,
    pub fx_effective_rate: Option<f64>,
    pub fx_markup_bp: Option<i32>,
    pub fx_source: Option<String>,
    pub fx_fetched_at: Option<DateTime<Utc>>,
    pub entry_protocol: String,
    pub protocol: String,
    pub client_ip: String,
    pub user_agent: String,
    pub model_version: String,
    pub version_id: Option<Uuid>,
    pub has_time_schedule: bool,
}

fn dropped_fields_from_perf(perf: &serde_json::Value) -> Vec<String> {
    let mut fields = Vec::new();
    let Some(items) = perf
        .get("dropped_fields")
        .and_then(serde_json::Value::as_array)
    else {
        return fields;
    };
    for item in items {
        let Some(field) = item.as_str().map(str::trim) else {
            continue;
        };
        if field.is_empty() || fields.iter().any(|existing| existing == field) {
            continue;
        }
        fields.push(field.to_owned());
    }
    fields
}

impl UsageRequestDetailRow {
    pub fn into_detail(
        self,
        attempts: Vec<UsageAttemptItem>,
        items: Vec<UsageRequestItemDetail>,
    ) -> UsageRequestDetail {
        let dropped_fields = dropped_fields_from_perf(&self.perf);
        UsageRequestDetail {
            dropped_fields,
            request_id: self.request_id,
            tenant_id: self.tenant_id,
            tenant_name: self.tenant_name,
            key_id: self.key_id,
            key_prefix: self.key_prefix,
            key_name: self.key_name,
            key_deleted: self.key_deleted,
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
            sale_discount_bp: self.sale_discount_bp,
            sale_discount_source: self.sale_discount_source,
            channel_discount_bp: self.channel_discount_bp,
            price_snapshot: self.price_snapshot,
            raw_usage: self.raw_usage,
            trace_id: self.trace_id,
            upstream_model: self.upstream_model,
            provider_id: self.provider_id,
            provider_code: self.provider_code,
            upstream_request_id: self.upstream_request_id,
            upstream_ttft_ms: self.upstream_ttft_ms,
            queue_ms: self.queue_ms,
            gateway_node: self.gateway_node,
            inflight_at_start: self.inflight_at_start,
            perf: self.perf,
            config_revision: self.config_revision,
            pricing_currency: self.pricing_currency,
            fx_market_rate: self.fx_market_rate,
            fx_effective_rate: self.fx_effective_rate,
            fx_markup_bp: self.fx_markup_bp,
            fx_source: self.fx_source,
            fx_fetched_at: self.fx_fetched_at,
            entry_protocol: self.entry_protocol,
            protocol: self.protocol,
            client_ip: self.client_ip,
            user_agent: self.user_agent,
            model_version: self.model_version,
            version_id: self.version_id,
            has_time_schedule: self.has_time_schedule,
            attempts,
            items,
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
    pub key_deleted: bool,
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
    pub sale_discount_bp: Option<i32>,
    pub sale_discount_source: Option<String>,
    pub channel_discount_bp: Option<i32>,
    pub price_snapshot: serde_json::Value,
    pub raw_usage: serde_json::Value,
    pub trace_id: String,
    pub upstream_model: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub upstream_request_id: String,
    pub upstream_ttft_ms: Option<i32>,
    pub queue_ms: i32,
    pub gateway_node: String,
    pub inflight_at_start: Option<i32>,
    pub perf: serde_json::Value,
    pub config_revision: Option<i64>,
    pub pricing_currency: Option<String>,
    pub fx_market_rate: Option<f64>,
    pub fx_effective_rate: Option<f64>,
    pub fx_markup_bp: Option<i32>,
    pub fx_source: Option<String>,
    pub fx_fetched_at: Option<DateTime<Utc>>,
    pub entry_protocol: String,
    pub protocol: String,
    pub client_ip: String,
    pub user_agent: String,
    pub model_version: String,
    pub version_id: Option<Uuid>,
    pub has_time_schedule: bool,
    pub dropped_fields: Vec<String>,
    pub attempts: Vec<UsageAttemptItem>,
    pub items: Vec<UsageRequestItemDetail>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageRequestItemDetail {
    pub item_code: String,
    pub alias_name: String,
    pub upstream_model: String,
    pub model_version: String,
    pub entry_protocol: String,
    pub protocol: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub provider_name: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub channel_key_id: Option<Uuid>,
    pub channel_key_label: String,
    pub trace_id: String,
    pub upstream_request_id: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub upstream_error: serde_json::Value,
    pub requested_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub stream: bool,
    pub attempt_count: i32,
    pub queue_ms: i32,
    pub ttft_ms: Option<i32>,
    pub upstream_ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub upstream_duration_ms: i32,
    pub output_tps: Option<f64>,
    pub gateway_node: String,
    pub inflight_at_start: Option<i32>,
    pub perf: serde_json::Value,
    pub quantity_micro: i64,
    pub unit: String,
    pub level_key: String,
    pub unit_price_micro: i64,
    pub per_units: i64,
    pub time_rule_key: Option<String>,
    pub time_multiplier_bp: i32,
    pub group_multiplier_bp: i32,
    pub channel_discount_bp: i32,
    pub sale_discount_source: String,
    pub pricing_currency: String,
    pub amount_pricing_micro: i64,
    pub fx_rate_id: Option<Uuid>,
    pub fx_market_rate: f64,
    pub fx_effective_rate: f64,
    pub fx_markup_bp: i32,
    pub fx_source: String,
    pub fx_fetched_at: Option<DateTime<Utc>>,
    pub amount_market_cny_micro: i64,
    pub amount_cny_micro: i64,
    pub fx_cost_cny_micro: i64,
    pub cost_amount_pricing_micro: i64,
    pub cost_fx_rate: f64,
    pub cost_amount_cny_micro: i64,
    pub mapping_miss: bool,
    pub snapshot: serde_json::Value,
    pub created_at: DateTime<Utc>,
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
    pub upstream_ttft_ms: Option<i32>,
    pub queue_ms: i32,
    pub duration_ms: i32,
    pub error_message: String,
    pub raw_usage: serde_json::Value,
    pub perf: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct UsageRequestListResponse {
    pub items: Vec<UsageRequestItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct UsageModelListResponse {
    pub items: Vec<String>,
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
    pub cache_input_tokens: i64,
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
    pub upstream_cost_micro: i64,
    pub profit_micro: i64,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageChannel {
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub requests: i64,
    pub success_count: i64,
    pub error_count: i64,
    pub avg_ttft_ms: Option<i64>,
    pub avg_duration_ms: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub profit_micro: i64,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageHour {
    pub hour: String,
    pub requests: i64,
    pub tokens: i64,
    pub avg_ttft_ms: Option<i64>,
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
    pub cache_hit_rate: f64,
    pub total_tokens: i64,
    pub cost_micro: i64,
    pub upstream_cost_micro: i64,
    pub profit_micro: i64,
    pub avg_ttft_ms: i64,
    pub avg_duration_ms: i64,
    pub days: Vec<UsageDay>,
    pub hours: Vec<UsageHour>,
    pub channels: Vec<UsageChannel>,
}

#[derive(FromRow)]
pub struct UsageReportRow {
    pub key_id: Option<Uuid>,
    pub key_prefix: Option<String>,
    pub key_name: Option<String>,
    pub key_deleted: bool,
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
    pub sale_discount_bp_min: Option<i32>,
    pub sale_discount_bp_max: Option<i32>,
    pub sale_discount_source: Option<String>,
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
    pub key_deleted: bool,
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
    pub sale_discount_bp_min: Option<i32>,
    pub sale_discount_bp_max: Option<i32>,
    pub sale_discount_source: Option<String>,
}

impl From<UsageReportRow> for UsageReportItem {
    fn from(row: UsageReportRow) -> Self {
        Self {
            key_id: row.key_id,
            key_prefix: row.key_prefix,
            key_name: row.key_name,
            key_deleted: row.key_deleted,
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
            sale_discount_bp_min: row.sale_discount_bp_min,
            sale_discount_bp_max: row.sale_discount_bp_max,
            sale_discount_source: row.sale_discount_source,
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
