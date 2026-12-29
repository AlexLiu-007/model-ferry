use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireRechargeRead, RequireRechargeReview};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::recharge::dto::{
    content_disposition, AdminListOrdersQuery, ApproveOrderRequest, RejectOrderRequest,
};
use crate::modules::recharge::service::RechargeService;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/{id}", get(detail))
        .route("/{id}/approve", post(approve))
        .route("/{id}/reject", post(reject))
        .route("/{id}/attachments/{attachment_id}", get(download))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireRechargeRead,
    query: Result<Query<AdminListOrdersQuery>, QueryRejection>,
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
    let tenant_id = match query.tenant_id.as_deref() {
        None => None,
        Some("") => None,
        Some(raw) => match Uuid::parse_str(raw) {
            Ok(value) => Some(value),
            Err(_) => return invalid(),
        },
    };
    let service = RechargeService::new(&state);
    match service
        .admin_list(page, page_size, query.status, tenant_id, query.keyword)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn detail(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireRechargeRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(order_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service.admin_detail(order_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn approve(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRechargeReview(admin): RequireRechargeReview,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<ApproveOrderRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(order_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service
        .approve(&admin.0, order_id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn reject(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRechargeReview(admin): RequireRechargeReview,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<RejectOrderRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(order_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service
        .reject(&admin.0, order_id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn download(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireRechargeRead,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((order_id, attachment_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service.admin_attachment(order_id, attachment_id).await {
        Ok(download) => {
            let content_type = HeaderValue::from_str(&download.content_type)
                .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
            let disposition = HeaderValue::from_str(&content_disposition(&download.file_name))
                .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
            let mut response = Response::new(Body::from(download.content));
            response
                .headers_mut()
                .insert(header::CONTENT_TYPE, content_type);
            response
                .headers_mut()
                .insert(header::CONTENT_DISPOSITION, disposition);
            response
        }
        Err(error) => error.into_response(&request_id.0),
    }
}
