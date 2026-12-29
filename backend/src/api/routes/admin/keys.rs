use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireTenantKeyManage, RequireTenantKeyRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::virtual_keys::dto::{AdminListKeysQuery, AdminUpdateKeyRequest};
use crate::modules::virtual_keys::service::VirtualKeysService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch};
use axum::Router;
use uuid::Uuid;

pub fn tenant_router() -> Router<AppState> {
    Router::new()
        .route("/{id}/keys", get(list))
        .route("/{id}/keys/{key_id}", patch(update))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantKeyRead,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<AdminListKeysQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Path(tenant_id)) = path else {
        return invalid();
    };
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = VirtualKeysService::new(&state);
    match service
        .admin_list(tenant_id, page, page_size, query.status)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantKeyManage(admin): RequireTenantKeyManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    payload: Result<Json<AdminUpdateKeyRequest>, JsonRejection>,
) -> Response {
    let Ok(Path((tenant_id, key_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .admin_update(
            &admin.0,
            tenant_id,
            key_id,
            &request.status,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(updated) => Json(updated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
