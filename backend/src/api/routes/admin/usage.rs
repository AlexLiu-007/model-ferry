use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireBillingReportRead, RequireUsageRead};
use crate::api::routes::{csv_attachment_response, parse_i64};
use crate::modules::auth::permissions::Permission;
use crate::modules::common::DomainError;
use crate::modules::usage::dto::{
    AdminUsageReportQuery, AdminUsageRequestsQuery, UsageOverviewQuery, UsageRequestDetail,
    UsageRequestItem, UsageRequestListResponse,
};
use crate::modules::usage::service::UsageService;
use crate::state::AppState;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/requests", get(list_requests))
        .route("/requests/{request_id}", get(request_detail))
        .route("/models", get(models))
        .route("/overview", get(overview))
        .route("/report", get(report))
        .route("/report/export", get(report_export))
}

fn redact_request_item(item: &mut UsageRequestItem) {
    item.cost_micro = 0;
    item.upstream_cost_micro = 0;
    item.sale_discount_bp = None;
    item.sale_discount_source = None;
    item.channel_discount_bp = None;
}

fn redact_request_detail(detail: &mut UsageRequestDetail) {
    detail.cost_micro = 0;
    detail.upstream_cost_micro = 0;
    detail.sale_discount_bp = None;
    detail.sale_discount_source = None;
    detail.channel_discount_bp = None;
    detail.price_snapshot = serde_json::Value::Null;
    detail.pricing_currency = None;
    detail.fx_market_rate = None;
    detail.fx_effective_rate = None;
    detail.fx_markup_bp = None;
    detail.fx_source = None;
    detail.fx_fetched_at = None;
    detail.has_time_schedule = false;
    for item in &mut detail.items {
        item.unit_price_micro = 0;
        item.time_rule_key = None;
        item.time_multiplier_bp = 10000;
        item.group_multiplier_bp = 10000;
        item.channel_discount_bp = 10000;
        item.sale_discount_source.clear();
        item.pricing_currency.clear();
        item.amount_pricing_micro = 0;
        item.fx_rate_id = None;
        item.fx_market_rate = 0.0;
        item.fx_effective_rate = 0.0;
        item.fx_markup_bp = 0;
        item.fx_source.clear();
        item.fx_fetched_at = None;
        item.amount_market_cny_micro = 0;
        item.amount_cny_micro = 0;
        item.fx_cost_cny_micro = 0;
        item.cost_amount_pricing_micro = 0;
        item.cost_fx_rate = 0.0;
        item.cost_amount_cny_micro = 0;
        item.mapping_miss = false;
        item.snapshot = serde_json::Value::Null;
    }
    for attempt in &mut detail.attempts {
        attempt.cost_micro = 0;
        attempt.upstream_cost_micro = 0;
    }
}

fn redact_list(response: &mut UsageRequestListResponse) {
    for item in &mut response.items {
        redact_request_item(item);
    }
}

async fn list_requests(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireUsageRead(admin): RequireUsageRead,
    query: Result<Query<AdminUsageRequestsQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = UsageService::new(&state);
    match service.admin_list_requests(query, page, page_size).await {
        Ok(mut response) => {
            if !admin.can(Permission::UsageFinancial) {
                redact_list(&mut response);
            }
            axum::Json(response).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn request_detail(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireUsageRead(admin): RequireUsageRead,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let Ok(Path(gateway_request_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.admin_request_detail(&gateway_request_id).await {
        Ok(mut detail) => {
            if !admin.can(Permission::UsageFinancial) {
                redact_request_detail(&mut detail);
            }
            axum::Json(detail).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn models(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireUsageRead,
) -> Response {
    let service = UsageService::new(&state);
    match service.admin_model_options().await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn overview(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireUsageRead(admin): RequireUsageRead,
    query: Result<Query<UsageOverviewQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.admin_overview(query).await {
        Ok(mut response) => {
            if !admin.can(Permission::UsageFinancial) {
                response.cost_micro = 0;
                response.upstream_cost_micro = 0;
                response.profit_micro = 0;
                for day in &mut response.days {
                    day.cost_micro = 0;
                    day.upstream_cost_micro = 0;
                    day.profit_micro = 0;
                }
                for channel in &mut response.channels {
                    channel.cost_micro = 0;
                    channel.upstream_cost_micro = 0;
                    channel.profit_micro = 0;
                }
            }
            axum::Json(response).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn report(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireBillingReportRead,
    query: Result<Query<AdminUsageReportQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = UsageService::new(&state);
    match service.admin_report(query, page, page_size).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn report_export(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireBillingReportRead,
    query: Result<Query<AdminUsageReportQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.admin_report_export(query).await {
        Ok(csv) => csv_attachment_response(csv),
        Err(error) => error.into_response(&request_id.0),
    }
}
