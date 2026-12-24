use crate::api::error::ApiError;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::RequireSuperAdmin;
use crate::modules::admin_users::dto::{
    CreateAdminUserRequest, ListAdminUsersQuery, ResetPasswordRequest, UpdateAdminUserRequest,
};
use crate::modules::admin_users::error::AdminUsersError;
use crate::modules::admin_users::service::AdminUsersService;
use crate::modules::auth::credential::{CredentialPurpose, NewPasswordPayload, PasswordPayload};
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", patch(update))
        .route("/{id}/reset-password", post(reset_password))
}

fn parse_integer(value: Option<&str>, default: i64) -> Option<i64> {
    match value {
        None => Some(default),
        Some(raw) => raw.parse::<i64>().ok(),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireSuperAdmin,
    query: Result<Query<ListAdminUsersQuery>, QueryRejection>,
) -> Response {
    let invalid = || ApiError::invalid_request().into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_integer(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_integer(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = AdminUsersService::new(&state);
    match service.list(page, page_size, query.keyword).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: RequireSuperAdmin,
    payload: Result<Json<CreateAdminUserRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AdminUsersService::new(&state);
    let credential: PasswordPayload = match service
        .decrypt_credential(CredentialPurpose::AdminCreate, &request.credential)
        .await
    {
        Ok(credential) => credential,
        Err(error) => return error.into_response(&request_id.0),
    };
    match service
        .create(
            admin.0 .0.user.id,
            request,
            credential.password,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: RequireSuperAdmin,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateAdminUserRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(target_id)) = path else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AdminUsersService::new(&state);
    match service
        .update(
            admin.0 .0.user.id,
            target_id,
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
    admin: RequireSuperAdmin,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<ResetPasswordRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(target_id)) = path else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AdminUsersService::new(&state);
    let credential: NewPasswordPayload = match service
        .decrypt_credential(CredentialPurpose::AdminReset, &request.credential)
        .await
    {
        Ok(credential) => credential,
        Err(error) => return error.into_response(&request_id.0),
    };
    match service
        .reset_password(
            admin.0 .0.user.id,
            target_id,
            credential.new_password,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
