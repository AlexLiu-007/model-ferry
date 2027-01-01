use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireTenantRead, RequireUserDelete, RequireUserManage};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::users::dto::{ListUsersQuery, UpdateUserRequest};
use crate::modules::users::service::UsersService;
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
        .route("/{id}", get(find).patch(update).delete(delete_user))
        .route("/{id}/reset-password", post(reset_password))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantRead,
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

async fn find(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantRead,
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
    RequireUserManage(admin): RequireUserManage,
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

async fn reset_password(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUserManage(admin): RequireUserManage,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(user_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsersService::new(&state);
    match service
        .reset_tenant_owner_password(admin.0.user.id, user_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn delete_user(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUserDelete(admin): RequireUserDelete,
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
