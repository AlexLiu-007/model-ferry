use crate::modules::usage::dto::{
    OverviewTotalsRow, UsageAttemptItem, UsageAuditItem, UsageChannel, UsageDay, UsageHour,
    UsageLedgerItem, UsageReportRow, UsageRequestDetailRow, UsageRequestItem,
    UsageRequestItemDetail,
};
use crate::modules::usage::validation::GroupBy;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

pub struct RequestFilter<'a> {
    pub tenant_id: Option<Uuid>,
    /// 非空时仅包含该成员可见（created_by 或 assigned_user_id 命中）的 virtual_keys 对应 key_id。
    pub viewer: Option<Uuid>,
    pub keyword_pattern: Option<&'a str>,
    pub model: Option<&'a str>,
    pub status: Option<&'a str>,
    pub key_prefix: Option<&'a str>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

const REQUEST_FILTER_SQL: &str = "WHERE ($1::uuid IS NULL OR r.tenant_id = $1) \
     AND ($2::uuid IS NULL OR r.key_id IN (SELECT k.id FROM virtual_keys k \
         WHERE k.tenant_id = $1 AND (k.created_by = $2 OR k.assigned_user_id = $2))) \
     AND ($3::text IS NULL OR r.request_id ILIKE $3 OR r.key_prefix ILIKE $3 OR r.key_name ILIKE $3) \
     AND ($4::text IS NULL OR r.model = $4) \
     AND ($5::text IS NULL OR r.status = $5) \
     AND ($6::text IS NULL OR r.key_prefix = $6) \
     AND ($7::timestamptz IS NULL OR r.created_at >= $7) \
     AND ($8::timestamptz IS NULL OR r.created_at <= $8)";

const ITEM_COLUMNS: &str = "r.request_id, r.tenant_id, t.name AS tenant_name, r.key_id, \
     r.key_prefix, r.key_name, (r.key_id IS NOT NULL AND vk.id IS NULL) AS key_deleted, \
     r.user_id, r.model, r.channel_id, r.channel_name, r.status, \
     r.error_class, r.http_status, r.prompt_tokens, r.completion_tokens, r.cached_input_tokens, \
     r.cache_write_tokens, r.reasoning_tokens, r.total_tokens, r.cost_micro, \
     r.upstream_cost_micro, r.currency, r.estimated, r.ttft_ms, r.duration_ms, r.attempt_count, \
     r.error_message, r.created_at, rd.sale_discount_bp, rd.sale_discount_source, \
     rd.channel_discount_bp";

/// 请求级生效折扣：真实扣费在 usage_request_items 行上，同一请求各行折扣一致，取首条即可。
const REQUEST_DISCOUNT_JOIN: &str = "LEFT JOIN LATERAL (SELECT \
     i.group_multiplier_bp AS sale_discount_bp, i.sale_discount_source, i.channel_discount_bp \
     FROM usage_request_items i WHERE i.request_id = r.request_id \
     ORDER BY i.item_code ASC, i.id ASC LIMIT 1) rd ON TRUE";

/// 详情扩展列：均为 `usage_requests` 实际存在的列（迁移 0029/0034/0041）；numeric 统一转 float8 以便反序列化。
const DETAIL_EXTRA_COLUMNS: &str = "r.price_snapshot, r.raw_usage, r.trace_id, r.upstream_model, \
     r.provider_id, r.provider_code, r.upstream_request_id, r.upstream_ttft_ms, r.queue_ms, \
     r.gateway_node, r.inflight_at_start, r.perf, r.config_revision, r.pricing_currency, \
     r.fx_market_rate::float8 AS fx_market_rate, r.fx_effective_rate::float8 AS fx_effective_rate, \
     r.fx_markup_bp, r.fx_source, r.fx_fetched_at, r.entry_protocol, r.protocol, \
     r.client_ip, r.user_agent, r.model_version, r.version_id, \
     EXISTS (SELECT 1 FROM model_prices mp WHERE mp.version_id = r.version_id \
         AND mp.schedule_id IS NOT NULL) AS has_time_schedule";

const REPORT_AGGREGATES: &str = "count(*) AS requests, \
     coalesce(sum(r.prompt_tokens), 0)::bigint AS prompt_tokens, \
     coalesce(sum(r.completion_tokens), 0)::bigint AS completion_tokens, \
     coalesce(sum(r.total_tokens), 0)::bigint AS total_tokens, \
     coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro, \
     coalesce(sum(r.upstream_cost_micro), 0)::bigint AS upstream_cost_micro, \
     min(rd.sale_discount_bp) AS sale_discount_bp_min, \
     max(rd.sale_discount_bp) AS sale_discount_bp_max, \
     CASE \
         WHEN count(rd.sale_discount_source) = 0 THEN NULL \
         WHEN bool_and(rd.sale_discount_source = 'tenant_discount') THEN 'tenant_discount' \
         WHEN bool_and(rd.sale_discount_source = 'tenant_group') THEN 'tenant_group' \
         WHEN bool_and(rd.sale_discount_source = 'model_discount') THEN 'model_discount' \
         WHEN bool_and(rd.sale_discount_source = 'none') THEN 'none' \
         ELSE 'mixed' \
     END AS sale_discount_source";

struct ReportGroupSpec {
    dimensions: &'static str,
    join: &'static str,
    group_by: &'static str,
    order_by: &'static str,
}

fn report_group_spec(group_by: GroupBy) -> ReportGroupSpec {
    match group_by {
        GroupBy::Key => ReportGroupSpec {
            dimensions: "r.key_id, r.key_prefix, max(r.key_name) AS key_name, \
                 bool_or(r.key_id IS NOT NULL AND vk.id IS NULL) AS key_deleted, \
                 NULL::uuid AS tenant_id, NULL::text AS tenant_name, NULL::text AS model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "",
            group_by: "r.key_id, r.key_prefix",
            order_by: "key_prefix ASC, key_id ASC NULLS LAST",
        },
        GroupBy::Tenant => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
                 false AS key_deleted, \
                 r.tenant_id, t.name AS tenant_name, NULL::text AS model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "JOIN tenants t ON t.id = r.tenant_id",
            group_by: "r.tenant_id, t.name",
            order_by: "tenant_name ASC, tenant_id ASC",
        },
        GroupBy::Model => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
                 false AS key_deleted, \
                 NULL::uuid AS tenant_id, NULL::text AS tenant_name, r.model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "",
            group_by: "r.model",
            order_by: "model ASC",
        },
        GroupBy::Channel => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
                 false AS key_deleted, \
                 NULL::uuid AS tenant_id, NULL::text AS tenant_name, NULL::text AS model, \
                 r.channel_id, r.channel_name",
            join: "",
            group_by: "r.channel_id, r.channel_name",
            order_by: "channel_name ASC, channel_id ASC NULLS LAST",
        },
    }
}

macro_rules! bind_request_filter {
    ($query:expr, $filter:expr) => {
        $query
            .bind($filter.tenant_id)
            .bind($filter.viewer)
            .bind($filter.keyword_pattern)
            .bind($filter.model)
            .bind($filter.status)
            .bind($filter.key_prefix)
            .bind($filter.from)
            .bind($filter.to)
    };
}

/// 按列表可见性过滤范围返回去重且非空的历史 model，按名称升序全量返回（不分页/不截断）。
pub async fn distinct_models(
    pool: &PgPool,
    tenant_id: Option<Uuid>,
    viewer: Option<Uuid>,
) -> Result<Vec<String>, sqlx::Error> {
    let filter = RequestFilter {
        tenant_id,
        viewer,
        keyword_pattern: None,
        model: None,
        status: None,
        key_prefix: None,
        from: None,
        to: None,
    };
    let sql = format!(
        "SELECT DISTINCT r.model FROM usage_requests r {REQUEST_FILTER_SQL} \
         AND r.model <> '' ORDER BY r.model ASC"
    );
    bind_request_filter!(sqlx::query_scalar::<_, String>(&sql), &filter)
        .fetch_all(pool)
        .await
}

pub async fn count_requests(pool: &PgPool, filter: &RequestFilter<'_>) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT count(*) FROM usage_requests r {REQUEST_FILTER_SQL}");
    bind_request_filter!(sqlx::query_scalar::<_, i64>(&sql), filter)
        .fetch_one(pool)
        .await
}

pub async fn list_requests(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<UsageRequestItem>, sqlx::Error> {
    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM usage_requests r \
         JOIN tenants t ON t.id = r.tenant_id \
         LEFT JOIN virtual_keys vk ON vk.id = r.key_id \
         {REQUEST_DISCOUNT_JOIN} {REQUEST_FILTER_SQL} \
         ORDER BY r.created_at DESC, r.request_id DESC LIMIT $9 OFFSET $10"
    );
    bind_request_filter!(sqlx::query_as::<_, UsageRequestItem>(&sql), filter)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

pub async fn find_request(
    pool: &PgPool,
    request_id: &str,
    tenant_id: Option<Uuid>,
    viewer: Option<Uuid>,
) -> Result<Option<UsageRequestDetailRow>, sqlx::Error> {
    let sql = format!(
        "SELECT {ITEM_COLUMNS}, {DETAIL_EXTRA_COLUMNS} FROM usage_requests r \
         JOIN tenants t ON t.id = r.tenant_id \
         LEFT JOIN virtual_keys vk ON vk.id = r.key_id \
         {REQUEST_DISCOUNT_JOIN} \
         WHERE r.request_id = $1 \
           AND ($2::uuid IS NULL OR r.tenant_id = $2) \
           AND ($3::uuid IS NULL OR r.key_id IN (SELECT k.id FROM virtual_keys k \
               WHERE k.tenant_id = $2 AND (k.created_by = $3 OR k.assigned_user_id = $3)))"
    );
    sqlx::query_as::<_, UsageRequestDetailRow>(&sql)
        .bind(request_id)
        .bind(tenant_id)
        .bind(viewer)
        .fetch_optional(pool)
        .await
}

pub async fn list_request_ledger(
    pool: &PgPool,
    request_id: &str,
) -> Result<Vec<UsageLedgerItem>, sqlx::Error> {
    sqlx::query_as::<_, UsageLedgerItem>(
        "SELECT id, kind, amount, balance_after, idempotency_key, ref_id, operator_type, \
                operator_id, note, created_at \
         FROM quota_ledger \
         WHERE idempotency_key LIKE 'usage:' || $1 || ':%' OR ref_id = $1 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}

pub async fn list_request_audit(
    pool: &PgPool,
    request_id: &str,
) -> Result<Vec<UsageAuditItem>, sqlx::Error> {
    sqlx::query_as::<_, UsageAuditItem>(
        "SELECT id, action, actor_type, actor_id, target_type, target_id, detail, created_at \
         FROM audit_logs WHERE request_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}

pub async fn list_attempts(
    pool: &PgPool,
    request_id: &str,
) -> Result<Vec<UsageAttemptItem>, sqlx::Error> {
    sqlx::query_as::<_, UsageAttemptItem>(
        "SELECT attempt_index, channel_id, channel_name, upstream_model, status, error_class, \
             http_status, prompt_tokens, completion_tokens, cached_input_tokens, \
             cache_write_tokens, reasoning_tokens, total_tokens, cost_micro, upstream_cost_micro, \
             ttft_ms, upstream_ttft_ms, queue_ms, duration_ms, error_message, raw_usage, perf, \
             created_at \
         FROM usage_attempts WHERE request_id = $1 ORDER BY attempt_index ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}

pub async fn list_request_items(
    pool: &PgPool,
    request_id: &str,
) -> Result<Vec<UsageRequestItemDetail>, sqlx::Error> {
    sqlx::query_as::<_, UsageRequestItemDetail>(
        "SELECT item_code, alias_name, upstream_model, model_version, entry_protocol, protocol, \
             provider_id, provider_code, provider_name, channel_id, channel_name, \
             channel_key_id, channel_key_label, trace_id, \
             upstream_request_id, error_class, http_status, upstream_error, requested_at, \
             completed_at, stream, attempt_count, queue_ms, ttft_ms, upstream_ttft_ms, \
             duration_ms, upstream_duration_ms, output_tps::float8 AS output_tps, gateway_node, \
             inflight_at_start, perf, quantity_micro, unit, level_key, unit_price_micro, \
             per_units, time_rule_key, time_multiplier_bp, group_multiplier_bp, \
             channel_discount_bp, sale_discount_source, pricing_currency, \
             amount_pricing_micro, fx_rate_id, fx_market_rate::float8 AS fx_market_rate, \
             fx_effective_rate::float8 AS fx_effective_rate, fx_markup_bp, fx_source, \
             fx_fetched_at, amount_market_cny_micro, amount_cny_micro, fx_cost_cny_micro, \
             cost_amount_pricing_micro, cost_fx_rate::float8 AS cost_fx_rate, \
             cost_amount_cny_micro, mapping_miss, snapshot, created_at \
         FROM usage_request_items WHERE request_id = $1 ORDER BY item_code ASC, id ASC",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}

pub async fn overview_totals(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
) -> Result<OverviewTotalsRow, sqlx::Error> {
    let sql = format!(
        "SELECT count(*) AS requests, \
             count(*) FILTER (WHERE r.status = 'success') AS success_count, \
             count(*) FILTER (WHERE r.status = 'error') AS error_count, \
             count(*) FILTER (WHERE r.status = 'canceled') AS canceled_count, \
             coalesce(sum(r.prompt_tokens), 0)::bigint AS prompt_tokens, \
             coalesce(sum(r.completion_tokens), 0)::bigint AS completion_tokens, \
             coalesce(sum(r.cache_write_tokens), 0)::bigint AS cache_write_tokens, \
             coalesce(sum(r.cached_input_tokens), 0)::bigint AS cached_input_tokens, \
             coalesce(sum(CASE \
                 WHEN r.protocol IN ('anthropic_messages', 'moonshot_messages', 'minimax_messages') \
                     OR (r.protocol = '' AND (r.raw_usage ? 'cache_read_input_tokens' \
                         OR r.raw_usage ? 'cache_creation_input_tokens')) \
                 THEN r.prompt_tokens + r.cached_input_tokens \
                 ELSE greatest(r.prompt_tokens - r.cache_write_tokens, r.cached_input_tokens) \
             END), 0)::bigint AS cache_input_tokens, \
             coalesce(sum(r.total_tokens), 0)::bigint AS total_tokens, \
             coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro, \
             coalesce(sum(r.upstream_cost_micro), 0)::bigint AS upstream_cost_micro, \
             coalesce(round(avg(r.ttft_ms) FILTER \
                 (WHERE r.status = 'success' AND r.ttft_ms IS NOT NULL)), 0)::bigint AS avg_ttft_ms, \
             coalesce(round(avg(r.duration_ms)), 0)::bigint AS avg_duration_ms \
         FROM usage_requests r {REQUEST_FILTER_SQL}"
    );
    bind_request_filter!(sqlx::query_as::<_, OverviewTotalsRow>(&sql), filter)
        .fetch_one(pool)
        .await
}

pub async fn overview_days(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
) -> Result<Vec<UsageDay>, sqlx::Error> {
    let sql = format!(
        "SELECT to_char(date_trunc('day', r.created_at AT TIME ZONE 'UTC'), 'YYYY-MM-DD') AS date, \
             count(*) AS requests, \
             coalesce(sum(r.total_tokens), 0)::bigint AS tokens, \
             coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro, \
             coalesce(sum(r.upstream_cost_micro), 0)::bigint AS upstream_cost_micro, \
             (coalesce(sum(r.cost_micro), 0) - coalesce(sum(r.upstream_cost_micro), 0))::bigint AS profit_micro \
         FROM usage_requests r {REQUEST_FILTER_SQL} \
         GROUP BY 1 ORDER BY 1 ASC"
    );
    bind_request_filter!(sqlx::query_as::<_, UsageDay>(&sql), filter)
        .fetch_all(pool)
        .await
}

pub async fn overview_channels(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
) -> Result<Vec<UsageChannel>, sqlx::Error> {
    let sql = format!(
        "SELECT r.channel_id, \
             coalesce(nullif(max(r.channel_name), ''), nullif(max(c.name), ''), '未知渠道') AS channel_name, \
             count(*) AS requests, \
             count(*) FILTER (WHERE r.status = 'success') AS success_count, \
             count(*) FILTER (WHERE r.status = 'error') AS error_count, \
             round(avg(r.ttft_ms) FILTER (WHERE r.status = 'success' AND r.ttft_ms IS NOT NULL))::bigint AS avg_ttft_ms, \
             coalesce(round(avg(r.duration_ms)), 0)::bigint AS avg_duration_ms, \
             coalesce(sum(r.total_tokens), 0)::bigint AS total_tokens, \
             coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro, \
             coalesce(sum(r.upstream_cost_micro), 0)::bigint AS upstream_cost_micro, \
             (coalesce(sum(r.cost_micro), 0) - coalesce(sum(r.upstream_cost_micro), 0))::bigint AS profit_micro \
         FROM usage_requests r \
         LEFT JOIN channels c ON c.id = r.channel_id \
         {REQUEST_FILTER_SQL} AND r.channel_id IS NOT NULL \
         GROUP BY r.channel_id \
         ORDER BY requests DESC, channel_name ASC LIMIT 20"
    );
    bind_request_filter!(sqlx::query_as::<_, UsageChannel>(&sql), filter)
        .fetch_all(pool)
        .await
}

pub async fn overview_hours(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
) -> Result<Vec<UsageHour>, sqlx::Error> {
    let sql = format!(
        "SELECT to_char(date_trunc('hour', r.created_at AT TIME ZONE 'Asia/Shanghai'), 'YYYY-MM-DD\"T\"HH24:00:00+08:00') AS hour, \
             count(*) AS requests, \
             coalesce(sum(r.total_tokens), 0)::bigint AS tokens, \
             round(avg(r.ttft_ms) FILTER (WHERE r.status = 'success' AND r.ttft_ms IS NOT NULL))::bigint AS avg_ttft_ms \
         FROM usage_requests r {REQUEST_FILTER_SQL} \
         GROUP BY 1 ORDER BY 1 ASC"
    );
    bind_request_filter!(sqlx::query_as::<_, UsageHour>(&sql), filter)
        .fetch_all(pool)
        .await
}

pub async fn count_report(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
    group_by: GroupBy,
) -> Result<i64, sqlx::Error> {
    let spec = report_group_spec(group_by);
    let sql = format!(
        "SELECT count(*) FROM (SELECT 1 FROM usage_requests r {} {REQUEST_FILTER_SQL} \
         GROUP BY {}) AS grouped",
        spec.join, spec.group_by
    );
    bind_request_filter!(sqlx::query_scalar::<_, i64>(&sql), filter)
        .fetch_one(pool)
        .await
}

pub async fn report_rows(
    pool: &PgPool,
    filter: &RequestFilter<'_>,
    group_by: GroupBy,
    limit: i64,
    offset: i64,
) -> Result<Vec<UsageReportRow>, sqlx::Error> {
    let spec = report_group_spec(group_by);
    let sql = format!(
        "SELECT {}, {REPORT_AGGREGATES} FROM usage_requests r {} \
         LEFT JOIN virtual_keys vk ON vk.id = r.key_id \
         {REQUEST_DISCOUNT_JOIN} {REQUEST_FILTER_SQL} \
         GROUP BY {} ORDER BY cost_micro DESC, requests DESC, {} LIMIT $9 OFFSET $10",
        spec.dimensions, spec.join, spec.group_by, spec.order_by
    );
    bind_request_filter!(sqlx::query_as::<_, UsageReportRow>(&sql), filter)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}
