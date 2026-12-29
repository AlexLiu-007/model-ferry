use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireTenantDiscountManage, RequireTenantDiscountRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::tenant_discounts::dto::{
    CreateTenantDiscountBatchRequest, ListTenantDiscountsQuery, UpdateTenantDiscountBatchRequest,
};
use crate::modules::tenant_discounts::service::TenantDiscountsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/batch", post(create_batch))
        .route(
            "/batches/{batch_id}",
            get(find_batch).patch(update_batch).delete(remove_batch),
        )
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantDiscountRead,
    query: Result<Query<ListTenantDiscountsQuery>, QueryRejection>,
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
    let service = TenantDiscountsService::new(&state);
    match service.list(query, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create_batch(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantDiscountManage(admin): RequireTenantDiscountManage,
    payload: Result<Json<CreateTenantDiscountBatchRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantDiscountsService::new(&state);
    match service
        .create_batch(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn find_batch(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantDiscountRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(batch_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantDiscountsService::new(&state);
    match service.find_batch(batch_id).await {
        Ok(found) => Json(found).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update_batch(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantDiscountManage(admin): RequireTenantDiscountManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateTenantDiscountBatchRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(batch_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantDiscountsService::new(&state);
    match service
        .update_batch(
            admin.0.user.id,
            batch_id,
            request,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(updated) => Json(updated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn remove_batch(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantDiscountManage(admin): RequireTenantDiscountManage,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(batch_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantDiscountsService::new(&state);
    match service
        .delete_batch(admin.0.user.id, batch_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
