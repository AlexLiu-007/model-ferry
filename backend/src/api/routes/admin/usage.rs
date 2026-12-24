use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::AdminAuth;
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::usage::dto::{
    AdminUsageReportQuery, AdminUsageRequestsQuery, UsageOverviewQuery,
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
        .route("/overview", get(overview))
        .route("/report", get(report))
}

async fn list_requests(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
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
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn request_detail(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let Ok(Path(gateway_request_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.admin_request_detail(&gateway_request_id).await {
        Ok(detail) => axum::Json(detail).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn overview(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    query: Result<Query<UsageOverviewQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.admin_overview(query).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn report(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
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
