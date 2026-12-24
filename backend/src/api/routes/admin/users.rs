use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{parse_i64, AdminAuth};
use crate::modules::common::DomainError;
use crate::modules::users::dto::{CreateUserRequest, ListUsersQuery, UpdateUserRequest};
use crate::modules::users::service::UsersService;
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
        .route("/{id}", get(find).patch(update).delete(delete_user))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    query: Result<Query<ListUsersQuery>, QueryRejection>,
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
    let service = UsersService::new(&state);
    match service
        .list(page, page_size, tenant_id, query.status, query.keyword)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    payload: Result<Json<CreateUserRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsersService::new(&state);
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
    _admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(user_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsersService::new(&state);
    match service.find(user_id).await {
        Ok(found) => Json(found).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateUserRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(user_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsersService::new(&state);
    match service
        .update(
            admin.0.user.id,
            user_id,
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

async fn delete_user(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(user_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsersService::new(&state);
    match service
        .delete(admin.0.user.id, user_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
