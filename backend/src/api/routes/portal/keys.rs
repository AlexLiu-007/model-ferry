use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::parse_i64;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::virtual_keys::dto::{CreateKeyRequest, ListKeysQuery, UpdateKeyRequest};
use crate::modules::virtual_keys::service::VirtualKeysService;
use crate::modules::virtual_keys::{quota, validation};
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(detail).patch(update).delete(delete_key))
        .route("/{id}/secret", get(secret))
        .route("/{id}/quota", get(quota::get_quota).put(quota::set_quota))
        .route("/{id}/approve", post(approve))
        .route("/{id}/reject", post(reject))
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    payload: Result<Json<CreateKeyRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .create(&auth.0, request, &request_id.0, client_ip.0)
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
    query: Result<Query<ListKeysQuery>, QueryRejection>,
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
    let service = VirtualKeysService::new(&state);
    match service
        .list(&auth.0, page, page_size, query.status, query.keyword)
        .await
    {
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
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service.detail(&auth.0, key_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn secret(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .reveal(&auth.0, key_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => ([(CACHE_CONTROL, "no-store")], Json(response)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateKeyRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .update(&auth.0, key_id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(updated) => Json(updated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn approve(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    review_key(
        state,
        request_id,
        client_ip,
        auth,
        path,
        validation::APPROVAL_APPROVED,
    )
    .await
}

async fn reject(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    review_key(
        state,
        request_id,
        client_ip,
        auth,
        path,
        validation::APPROVAL_REJECTED,
    )
    .await
}

async fn review_key(
    state: AppState,
    request_id: RequestId,
    client_ip: ClientIp,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
    decision: &str,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .review(&auth.0, key_id, decision, &request_id.0, client_ip.0)
        .await
    {
        Ok(reviewed) => Json(reviewed).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn delete_key(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = VirtualKeysService::new(&state);
    match service
        .delete(&auth.0, key_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
