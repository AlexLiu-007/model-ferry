use crate::modules::usage::dto::{
    OverviewTotalsRow, UsageAttemptItem, UsageDay, UsageReportRow, UsageRequestDetailRow,
    UsageRequestItem,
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
     r.key_prefix, r.key_name, r.user_id, r.model, r.channel_id, r.channel_name, r.status, \
     r.error_class, r.http_status, r.prompt_tokens, r.completion_tokens, r.cached_input_tokens, \
     r.cache_write_tokens, r.reasoning_tokens, r.total_tokens, r.cost_micro, \
     r.upstream_cost_micro, r.currency, r.estimated, r.ttft_ms, r.duration_ms, r.attempt_count, \
     r.error_message, r.created_at";

const REPORT_AGGREGATES: &str = "count(*) AS requests, \
     coalesce(sum(r.prompt_tokens), 0)::bigint AS prompt_tokens, \
     coalesce(sum(r.completion_tokens), 0)::bigint AS completion_tokens, \
     coalesce(sum(r.total_tokens), 0)::bigint AS total_tokens, \
     coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro, \
     coalesce(sum(r.upstream_cost_micro), 0)::bigint AS upstream_cost_micro";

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
                 NULL::uuid AS tenant_id, NULL::text AS tenant_name, NULL::text AS model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "",
            group_by: "r.key_id, r.key_prefix",
            order_by: "key_prefix ASC, key_id ASC NULLS LAST",
        },
        GroupBy::Tenant => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
                 r.tenant_id, t.name AS tenant_name, NULL::text AS model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "JOIN tenants t ON t.id = r.tenant_id",
            group_by: "r.tenant_id, t.name",
            order_by: "tenant_name ASC, tenant_id ASC",
        },
        GroupBy::Model => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
                 NULL::uuid AS tenant_id, NULL::text AS tenant_name, r.model, \
                 NULL::uuid AS channel_id, NULL::text AS channel_name",
            join: "",
            group_by: "r.model",
            order_by: "model ASC",
        },
        GroupBy::Channel => ReportGroupSpec {
            dimensions: "NULL::uuid AS key_id, NULL::text AS key_prefix, NULL::text AS key_name, \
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
         JOIN tenants t ON t.id = r.tenant_id {REQUEST_FILTER_SQL} \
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
        "SELECT {ITEM_COLUMNS}, r.price_snapshot, r.raw_usage FROM usage_requests r \
         JOIN tenants t ON t.id = r.tenant_id \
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

pub async fn list_attempts(
    pool: &PgPool,
    request_id: &str,
) -> Result<Vec<UsageAttemptItem>, sqlx::Error> {
    sqlx::query_as::<_, UsageAttemptItem>(
        "SELECT attempt_index, channel_id, channel_name, upstream_model, status, error_class, \
             http_status, prompt_tokens, completion_tokens, cached_input_tokens, \
             cache_write_tokens, reasoning_tokens, total_tokens, cost_micro, upstream_cost_micro, \
             ttft_ms, duration_ms, error_message, raw_usage, created_at \
         FROM usage_attempts WHERE request_id = $1 ORDER BY attempt_index ASC",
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
             coalesce(sum(r.cost_micro), 0)::bigint AS cost_micro \
         FROM usage_requests r {REQUEST_FILTER_SQL} \
         GROUP BY 1 ORDER BY 1 ASC"
    );
    bind_request_filter!(sqlx::query_as::<_, UsageDay>(&sql), filter)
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
        "SELECT {}, {REPORT_AGGREGATES} FROM usage_requests r {} {REQUEST_FILTER_SQL} \
         GROUP BY {} ORDER BY cost_micro DESC, requests DESC, {} LIMIT $9 OFFSET $10",
        spec.dimensions, spec.join, spec.group_by, spec.order_by
    );
    bind_request_filter!(sqlx::query_as::<_, UsageReportRow>(&sql), filter)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}
