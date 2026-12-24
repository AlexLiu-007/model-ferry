use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::parse_i64;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::recharge::dto::{
    content_disposition, CreateRechargeOrderRequest, PortalListOrdersQuery,
};
use crate::modules::recharge::service::RechargeService;
use crate::modules::recharge::validation::MAX_RECHARGE_BODY_BYTES;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Extension, Json, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(detail))
        .route("/{id}/attachments/{attachment_id}", get(download))
        .layer(DefaultBodyLimit::max(MAX_RECHARGE_BODY_BYTES))
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    payload: Result<Json<CreateRechargeOrderRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service
        .submit(&auth.0, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<PortalListOrdersQuery>, QueryRejection>,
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
    let service = RechargeService::new(&state);
    match service.list(&auth.0, page, page_size, query.status).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn detail(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(order_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service.detail(&auth.0, order_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn download(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((order_id, attachment_id))) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service.attachment(&auth.0, order_id, attachment_id).await {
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
