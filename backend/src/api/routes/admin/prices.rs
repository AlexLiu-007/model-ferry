use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireModelPriceManage, RequireModelPriceRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::prices::dto::{
    CreateModelPriceRequest, ListModelPricesQuery, UpdateModelPriceRequest,
};
use crate::modules::prices::service::PricesService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(find).patch(update).delete(delete_price))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireModelPriceRead,
    query: Result<Query<ListModelPricesQuery>, QueryRejection>,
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
    let service = PricesService::new(&state);
    match service.list(query, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelPriceManage(admin): RequireModelPriceManage,
    payload: Result<Json<CreateModelPriceRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PricesService::new(&state);
    match service
        .create(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn find(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireModelPriceRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(price_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PricesService::new(&state);
    match service.find(price_id).await {
        Ok(found) => Json(found).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelPriceManage(admin): RequireModelPriceManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateModelPriceRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(price_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PricesService::new(&state);
    match service
        .update(
            admin.0.user.id,
            price_id,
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

async fn delete_price(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelPriceManage(admin): RequireModelPriceManage,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(price_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PricesService::new(&state);
    match service
        .delete(admin.0.user.id, price_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
