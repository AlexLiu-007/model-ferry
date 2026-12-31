use crate::api::middleware::request_id::RequestId;
use crate::api::routes::portal::auth::PortalAuth;
use crate::api::routes::{csv_attachment_response, parse_i64};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::usage::dto::{
    PortalUsageReportQuery, PortalUsageRequestsQuery, UsageOverviewQuery,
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

async fn list_requests(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<PortalUsageRequestsQuery>, QueryRejection>,
) -> Response {
    let invalid = || PortalError::InvalidRequest.into_response(&request_id.0);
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
    match service
        .portal_list_requests(&auth.0, query, page, page_size)
        .await
    {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn request_detail(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let Ok(Path(gateway_request_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service
        .portal_request_detail(&auth.0, &gateway_request_id)
        .await
    {
        Ok(detail) => axum::Json(detail).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn models(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
) -> Response {
    let service = UsageService::new(&state);
    match service.portal_model_options(&auth.0).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn overview(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<UsageOverviewQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.portal_overview(&auth.0, query).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn report(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<PortalUsageReportQuery>, QueryRejection>,
) -> Response {
    let invalid = || PortalError::InvalidRequest.into_response(&request_id.0);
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
    match service.portal_report(&auth.0, query, page, page_size).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn report_export(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<PortalUsageReportQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageService::new(&state);
    match service.portal_report_export(&auth.0, query).await {
        Ok(csv) => csv_attachment_response(csv),
        Err(error) => error.into_response(&request_id.0),
    }
}
