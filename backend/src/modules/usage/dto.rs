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
        ledger: Vec<UsageLedgerItem>,
        audit: Vec<UsageAuditItem>,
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
            ledger,
            audit,
        }
    }
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageLedgerItem {
    pub id: Uuid,
    pub kind: String,
    pub amount: i64,
    pub balance_after: i64,
    pub idempotency_key: String,
    pub ref_id: Option<String>,
    pub operator_type: Option<String>,
    pub operator_id: Option<String>,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct UsageAuditItem {
    pub id: Uuid,
    pub action: String,
    pub actor_type: Option<String>,
    pub actor_id: Option<Uuid>,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub detail: serde_json::Value,
    pub created_at: DateTime<Utc>,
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
    pub ledger: Vec<UsageLedgerItem>,
    pub audit: Vec<UsageAuditItem>,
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

#[derive(Clone, Debug, Serialize)]
pub struct PortalUsageRequestItem {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub key_deleted: bool,
    pub user_id: Option<Uuid>,
    pub model: String,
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
    pub currency: String,
    pub estimated: bool,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub attempt_count: i32,
    pub error_message: String,
    pub created_at: DateTime<Utc>,
}

impl From<UsageRequestItem> for PortalUsageRequestItem {
    fn from(item: UsageRequestItem) -> Self {
        Self {
            request_id: item.request_id,
            tenant_id: item.tenant_id,
            tenant_name: item.tenant_name,
            key_id: item.key_id,
            key_prefix: item.key_prefix,
            key_name: item.key_name,
            key_deleted: item.key_deleted,
            user_id: item.user_id,
            model: item.model,
            status: item.status,
            error_class: item.error_class,
            http_status: item.http_status,
            prompt_tokens: item.prompt_tokens,
            completion_tokens: item.completion_tokens,
            cached_input_tokens: item.cached_input_tokens,
            cache_write_tokens: item.cache_write_tokens,
            reasoning_tokens: item.reasoning_tokens,
            total_tokens: item.total_tokens,
            cost_micro: item.cost_micro,
            currency: item.currency,
            estimated: item.estimated,
            ttft_ms: item.ttft_ms,
            duration_ms: item.duration_ms,
            attempt_count: item.attempt_count,
            error_message: item.error_message,
            created_at: item.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct PortalUsageRequestListResponse {
    pub items: Vec<PortalUsageRequestItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

impl From<UsageRequestListResponse> for PortalUsageRequestListResponse {
    fn from(response: UsageRequestListResponse) -> Self {
        Self {
            items: response.items.into_iter().map(Into::into).collect(),
            total: response.total,
            page: response.page,
            page_size: response.page_size,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PortalUsageRequestItemDetail {
    pub item_code: String,
    pub quantity_micro: i64,
    pub unit: String,
    pub unit_price_micro: i64,
    pub per_units: i64,
    pub time_rule_key: Option<String>,
    pub time_multiplier_bp: i32,
    pub pricing_currency: String,
    pub fx_effective_rate: f64,
    pub stream: bool,
    pub output_tps: Option<f64>,
}

impl From<UsageRequestItemDetail> for PortalUsageRequestItemDetail {
    fn from(item: UsageRequestItemDetail) -> Self {
        Self {
            item_code: item.item_code,
            quantity_micro: item.quantity_micro,
            unit: item.unit,
            unit_price_micro: item.unit_price_micro,
            per_units: item.per_units,
            time_rule_key: item.time_rule_key,
            time_multiplier_bp: item.time_multiplier_bp,
            pricing_currency: item.pricing_currency,
            fx_effective_rate: item.fx_effective_rate,
            stream: item.stream,
            output_tps: item.output_tps,
        }
    }
}

#[derive(Serialize)]
pub struct PortalUsageRequestDetail {
    pub request_id: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub key_deleted: bool,
    pub user_id: Option<Uuid>,
    pub model: String,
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
    pub currency: String,
    pub estimated: bool,
    pub ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub attempt_count: i32,
    pub error_message: String,
    pub created_at: DateTime<Utc>,
    pub trace_id: String,
    pub upstream_ttft_ms: Option<i32>,
    pub queue_ms: i32,
    pub config_revision: Option<i64>,
    pub pricing_currency: Option<String>,
    pub fx_effective_rate: Option<f64>,
    pub entry_protocol: String,
    pub client_ip: String,
    pub user_agent: String,
    pub model_version: String,
    pub has_time_schedule: bool,
    pub dropped_fields: Vec<String>,
    pub items: Vec<PortalUsageRequestItemDetail>,
}

impl From<UsageRequestDetail> for PortalUsageRequestDetail {
    fn from(detail: UsageRequestDetail) -> Self {
        Self {
            request_id: detail.request_id,
            tenant_id: detail.tenant_id,
            tenant_name: detail.tenant_name,
            key_id: detail.key_id,
            key_prefix: detail.key_prefix,
            key_name: detail.key_name,
            key_deleted: detail.key_deleted,
            user_id: detail.user_id,
            model: detail.model,
            status: detail.status,
            error_class: detail.error_class,
            http_status: detail.http_status,
            prompt_tokens: detail.prompt_tokens,
            completion_tokens: detail.completion_tokens,
            cached_input_tokens: detail.cached_input_tokens,
            cache_write_tokens: detail.cache_write_tokens,
            reasoning_tokens: detail.reasoning_tokens,
            total_tokens: detail.total_tokens,
            cost_micro: detail.cost_micro,
            currency: detail.currency,
            estimated: detail.estimated,
            ttft_ms: detail.ttft_ms,
            duration_ms: detail.duration_ms,
            attempt_count: detail.attempt_count,
            error_message: detail.error_message,
            created_at: detail.created_at,
            trace_id: detail.trace_id,
            upstream_ttft_ms: detail.upstream_ttft_ms,
            queue_ms: detail.queue_ms,
            config_revision: detail.config_revision,
            pricing_currency: detail.pricing_currency,
            fx_effective_rate: detail.fx_effective_rate,
            entry_protocol: detail.entry_protocol,
            client_ip: detail.client_ip,
            user_agent: detail.user_agent,
            model_version: detail.model_version,
            has_time_schedule: detail.has_time_schedule,
            dropped_fields: detail.dropped_fields,
            items: detail.items.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct PortalUsageDay {
    pub date: String,
    pub requests: i64,
    pub tokens: i64,
    pub cost_micro: i64,
}

impl From<UsageDay> for PortalUsageDay {
    fn from(day: UsageDay) -> Self {
        Self {
            date: day.date,
            requests: day.requests,
            tokens: day.tokens,
            cost_micro: day.cost_micro,
        }
    }
}

#[derive(Serialize)]
pub struct PortalUsageOverview {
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
    pub avg_ttft_ms: i64,
    pub avg_duration_ms: i64,
    pub days: Vec<PortalUsageDay>,
    pub hours: Vec<UsageHour>,
}

impl From<UsageOverview> for PortalUsageOverview {
    fn from(overview: UsageOverview) -> Self {
        Self {
            requests: overview.requests,
            success_count: overview.success_count,
            error_count: overview.error_count,
            canceled_count: overview.canceled_count,
            success_rate: overview.success_rate,
            prompt_tokens: overview.prompt_tokens,
            completion_tokens: overview.completion_tokens,
            cache_write_tokens: overview.cache_write_tokens,
            cached_input_tokens: overview.cached_input_tokens,
            cache_hit_rate: overview.cache_hit_rate,
            total_tokens: overview.total_tokens,
            cost_micro: overview.cost_micro,
            avg_ttft_ms: overview.avg_ttft_ms,
            avg_duration_ms: overview.avg_duration_ms,
            days: overview.days.into_iter().map(Into::into).collect(),
            hours: overview.hours,
        }
    }
}

#[derive(Serialize)]
pub struct PortalUsageReportItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_name: Option<String>,
    pub key_deleted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub requests: i64,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub cost_micro: i64,
}

impl From<UsageReportItem> for PortalUsageReportItem {
    fn from(item: UsageReportItem) -> Self {
        Self {
            key_id: item.key_id,
            key_prefix: item.key_prefix,
            key_name: item.key_name,
            key_deleted: item.key_deleted,
            model: item.model,
            requests: item.requests,
            prompt_tokens: item.prompt_tokens,
            completion_tokens: item.completion_tokens,
            total_tokens: item.total_tokens,
            cost_micro: item.cost_micro,
        }
    }
}

#[derive(Serialize)]
pub struct PortalUsageReportResponse {
    pub items: Vec<PortalUsageReportItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

impl From<UsageReportResponse> for PortalUsageReportResponse {
    fn from(response: UsageReportResponse) -> Self {
        Self {
            items: response.items.into_iter().map(Into::into).collect(),
            total: response.total,
            page: response.page,
            page_size: response.page_size,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::Value;

    const FORBIDDEN: [&str; 41] = [
        "upstream_cost_micro",
        "profit_micro",
        "channel_discount_bp",
        "sale_discount_bp",
        "sale_discount_bp_min",
        "sale_discount_bp_max",
        "sale_discount_source",
        "fx_markup_bp",
        "fx_market_rate",
        "fx_source",
        "fx_fetched_at",
        "group_multiplier_bp",
        "price_snapshot",
        "attempts",
        "channel_id",
        "channel_name",
        "upstream_model",
        "provider_id",
        "provider_code",
        "upstream_request_id",
        "inflight_at_start",
        "gateway_node",
        "perf",
        "raw_usage",
        "version_id",
        "protocol",
        "alias_name",
        "provider_name",
        "channel_key_id",
        "channel_key_label",
        "level_key",
        "amount_pricing_micro",
        "fx_rate_id",
        "amount_market_cny_micro",
        "amount_cny_micro",
        "fx_cost_cny_micro",
        "cost_amount_pricing_micro",
        "cost_fx_rate",
        "cost_amount_cny_micro",
        "mapping_miss",
        "snapshot",
    ];

    fn assert_forbidden_absent(value: &Value, context: &str) {
        for key in FORBIDDEN {
            assert!(value.get(key).is_none(), "{context} leaked {key}: {value}");
        }
    }

    fn sample_usage_list_item() -> UsageRequestItem {
        UsageRequestItem {
            request_id: "r1".to_owned(),
            tenant_id: Uuid::nil(),
            tenant_name: "T".to_owned(),
            key_id: None,
            key_prefix: "sk".to_owned(),
            key_name: "K".to_owned(),
            key_deleted: false,
            user_id: None,
            model: "gpt-4o".to_owned(),
            channel_id: None,
            channel_name: "c".to_owned(),
            status: "success".to_owned(),
            error_class: None,
            http_status: Some(200),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_input_tokens: 0,
            cache_write_tokens: 0,
            reasoning_tokens: 0,
            total_tokens: 15,
            cost_micro: 123,
            upstream_cost_micro: 45,
            currency: "CNY".to_owned(),
            estimated: false,
            ttft_ms: Some(10),
            duration_ms: 20,
            attempt_count: 1,
            error_message: String::new(),
            created_at: Utc.timestamp_opt(0, 0).unwrap(),
            sale_discount_bp: Some(9_000),
            sale_discount_source: Some("tenant_discount".to_owned()),
            channel_discount_bp: Some(8_000),
        }
    }

    fn sample_item_detail() -> UsageRequestItemDetail {
        UsageRequestItemDetail {
            item_code: "text_input".to_owned(),
            alias_name: "gpt-4o".to_owned(),
            upstream_model: "up".to_owned(),
            model_version: "v1".to_owned(),
            entry_protocol: "openai_chat".to_owned(),
            protocol: "openai_chat".to_owned(),
            provider_id: None,
            provider_code: "openai".to_owned(),
            provider_name: "OpenAI".to_owned(),
            channel_id: None,
            channel_name: "c".to_owned(),
            channel_key_id: None,
            channel_key_label: "default".to_owned(),
            trace_id: "t".to_owned(),
            upstream_request_id: "u".to_owned(),
            error_class: None,
            http_status: Some(200),
            upstream_error: Value::Null,
            requested_at: None,
            completed_at: None,
            stream: false,
            attempt_count: 1,
            queue_ms: 0,
            ttft_ms: Some(100),
            upstream_ttft_ms: None,
            duration_ms: 200,
            upstream_duration_ms: 100,
            output_tps: Some(12.5),
            gateway_node: "n".to_owned(),
            inflight_at_start: None,
            perf: Value::Null,
            quantity_micro: 1_000,
            unit: "token".to_owned(),
            level_key: "default".to_owned(),
            unit_price_micro: 2_000,
            per_units: 1_000_000,
            time_rule_key: Some("peak".to_owned()),
            time_multiplier_bp: 20_000,
            group_multiplier_bp: 10_000,
            channel_discount_bp: 10_000,
            sale_discount_source: "none".to_owned(),
            pricing_currency: "USD".to_owned(),
            amount_pricing_micro: 2_000,
            fx_rate_id: None,
            fx_market_rate: 7.0,
            fx_effective_rate: 7.2,
            fx_markup_bp: 200,
            fx_source: "provider".to_owned(),
            fx_fetched_at: Some(Utc.timestamp_opt(0, 0).unwrap()),
            amount_market_cny_micro: 14_000,
            amount_cny_micro: 14_400,
            fx_cost_cny_micro: 400,
            cost_amount_pricing_micro: 1_000,
            cost_fx_rate: 7.0,
            cost_amount_cny_micro: 7_000,
            mapping_miss: false,
            snapshot: Value::Null,
            created_at: Utc.timestamp_opt(0, 0).unwrap(),
        }
    }

    #[test]
    fn usage_model_list_response_serializes_items_only() {
        let response = UsageModelListResponse {
            items: vec!["alpha-model".to_owned(), "zeta-model".to_owned()],
        };
        let value = serde_json::to_value(response).expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({"items": ["alpha-model", "zeta-model"]})
        );
        assert_eq!(value.as_object().expect("object").len(), 1);
    }

    #[test]
    fn portal_list_item_serialization_drops_internal_fields() {
        let value = serde_json::to_value(PortalUsageRequestItem::from(sample_usage_list_item()))
            .expect("serialize");
        assert_forbidden_absent(&value, "list item");
        assert!(value.get("channel_id").is_none());
        assert!(value.get("channel_name").is_none());
        for key in ["cost_micro", "request_id", "model", "total_tokens"] {
            assert!(value.get(key).is_some(), "list item missing {key}");
        }
        assert_eq!(value["cost_micro"], 123);
    }

    #[test]
    fn portal_detail_serialization_drops_attempts_price_snapshot_and_internal_fields() {
        let item = sample_usage_list_item();
        let detail = UsageRequestDetail {
            request_id: item.request_id.clone(),
            tenant_id: item.tenant_id,
            tenant_name: item.tenant_name.clone(),
            key_id: item.key_id,
            key_prefix: item.key_prefix.clone(),
            key_name: item.key_name.clone(),
            key_deleted: item.key_deleted,
            user_id: item.user_id,
            model: item.model.clone(),
            channel_id: item.channel_id,
            channel_name: item.channel_name.clone(),
            status: item.status.clone(),
            error_class: item.error_class.clone(),
            http_status: item.http_status,
            prompt_tokens: item.prompt_tokens,
            completion_tokens: item.completion_tokens,
            cached_input_tokens: item.cached_input_tokens,
            cache_write_tokens: item.cache_write_tokens,
            reasoning_tokens: item.reasoning_tokens,
            total_tokens: item.total_tokens,
            cost_micro: item.cost_micro,
            upstream_cost_micro: item.upstream_cost_micro,
            currency: item.currency.clone(),
            estimated: item.estimated,
            ttft_ms: item.ttft_ms,
            duration_ms: item.duration_ms,
            attempt_count: item.attempt_count,
            error_message: item.error_message.clone(),
            created_at: item.created_at,
            sale_discount_bp: item.sale_discount_bp,
            sale_discount_source: item.sale_discount_source.clone(),
            channel_discount_bp: item.channel_discount_bp,
            price_snapshot: serde_json::json!({"revision": 1}),
            raw_usage: Value::Null,
            trace_id: "t".to_owned(),
            upstream_model: "up".to_owned(),
            provider_id: None,
            provider_code: "openai".to_owned(),
            upstream_request_id: "u".to_owned(),
            upstream_ttft_ms: None,
            queue_ms: 0,
            gateway_node: "n".to_owned(),
            inflight_at_start: None,
            perf: Value::Null,
            config_revision: Some(1),
            pricing_currency: Some("USD".to_owned()),
            fx_market_rate: Some(7.0),
            fx_effective_rate: Some(7.2),
            fx_markup_bp: Some(200),
            fx_source: Some("provider".to_owned()),
            fx_fetched_at: Some(Utc.timestamp_opt(0, 0).unwrap()),
            entry_protocol: "openai_chat".to_owned(),
            protocol: "openai_chat".to_owned(),
            client_ip: "127.0.0.1".to_owned(),
            user_agent: "ua".to_owned(),
            model_version: "v1".to_owned(),
            version_id: None,
            has_time_schedule: true,
            dropped_fields: vec![],
            attempts: vec![],
            items: vec![sample_item_detail()],
            ledger: vec![],
            audit: vec![],
        };
        let value =
            serde_json::to_value(PortalUsageRequestDetail::from(detail)).expect("serialize");
        assert_forbidden_absent(&value, "detail");
        for key in [
            "price_snapshot",
            "attempts",
            "channel_id",
            "channel_name",
            "upstream_model",
            "provider_id",
            "provider_code",
            "upstream_request_id",
            "inflight_at_start",
            "gateway_node",
            "perf",
            "raw_usage",
            "version_id",
            "protocol",
        ] {
            assert!(value.get(key).is_none(), "detail leaked {key}: {value}");
        }
        for key in [
            "model",
            "model_version",
            "entry_protocol",
            "config_revision",
            "pricing_currency",
            "fx_effective_rate",
            "has_time_schedule",
            "dropped_fields",
            "trace_id",
            "client_ip",
            "user_agent",
            "items",
        ] {
            assert!(value.get(key).is_some(), "detail missing {key}");
        }
        assert_eq!(value["cost_micro"], 123);
        assert_eq!(value["fx_effective_rate"], 7.2);

        let item_value = &value["items"][0];
        assert_forbidden_absent(item_value, "item");
        let mut item_keys: Vec<&str> = item_value
            .as_object()
            .expect("item object")
            .keys()
            .map(String::as_str)
            .collect();
        item_keys.sort_unstable();
        assert_eq!(
            item_keys,
            vec![
                "fx_effective_rate",
                "item_code",
                "output_tps",
                "per_units",
                "pricing_currency",
                "quantity_micro",
                "stream",
                "time_multiplier_bp",
                "time_rule_key",
                "unit",
                "unit_price_micro",
            ],
            "portal item must only expose whitelisted fields: {item_value}"
        );
    }

    #[test]
    fn portal_overview_and_report_serialization_only_expose_safe_fields() {
        let overview = PortalUsageOverview {
            requests: 2,
            success_count: 2,
            error_count: 0,
            canceled_count: 0,
            success_rate: 1.0,
            prompt_tokens: 10,
            completion_tokens: 5,
            cache_write_tokens: 0,
            cached_input_tokens: 0,
            cache_hit_rate: 0.0,
            total_tokens: 15,
            cost_micro: 100,
            avg_ttft_ms: 10,
            avg_duration_ms: 20,
            days: vec![PortalUsageDay {
                date: "2026-01-01".to_owned(),
                requests: 2,
                tokens: 15,
                cost_micro: 100,
            }],
            hours: Vec::new(),
        };
        let value = serde_json::to_value(&overview).expect("serialize");
        assert_forbidden_absent(&value, "overview");
        assert!(value.get("channels").is_none());
        for key in ["channel_id", "channel_name", "upstream_model", "perf"] {
            assert!(FORBIDDEN.contains(&key));
            assert!(value.get(key).is_none(), "overview leaked {key}");
        }
        assert_forbidden_absent(&value["days"][0], "overview day");
        assert_eq!(value["days"][0]["cost_micro"], 100);

        let report_item = PortalUsageReportItem {
            key_id: None,
            key_prefix: None,
            key_name: None,
            key_deleted: false,
            model: Some("gpt-4o".to_owned()),
            requests: 2,
            prompt_tokens: 10,
            completion_tokens: 5,
            total_tokens: 15,
            cost_micro: 100,
        };
        let report_value = serde_json::to_value(&report_item).expect("serialize report");
        assert_forbidden_absent(&report_value, "report item");
        for key in [
            "channel_id",
            "channel_name",
            "upstream_model",
            "cost_amount_cny_micro",
            "cost_fx_rate",
            "snapshot",
        ] {
            assert!(FORBIDDEN.contains(&key));
            assert!(report_value.get(key).is_none(), "report leaked {key}");
        }
        for key in [
            "model",
            "requests",
            "prompt_tokens",
            "completion_tokens",
            "total_tokens",
            "cost_micro",
        ] {
            assert!(report_value.get(key).is_some(), "report missing {key}");
        }
    }
}
