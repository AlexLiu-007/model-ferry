use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::AdminAuth;
use crate::api::routes::parse_i64;
use crate::modules::channels::dto::{
    CreateChannelKeyRequest, CreateChannelRequest, ListChannelKeysQuery, ListChannelsQuery,
    UpdateChannelKeyRequest, UpdateChannelRequest,
};
use crate::modules::channels::keys::ChannelKeysService;
use crate::modules::channels::service::ChannelsService;
use crate::modules::common::DomainError;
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
        .route("/{id}", get(find).patch(update).delete(delete_channel))
        .route("/{id}/test", post(test_channel))
        .route("/{id}/keys", get(list_keys).post(create_key))
        .route("/{id}/keys/{key_id}", patch(update_key).delete(delete_key))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    query: Result<Query<ListChannelsQuery>, QueryRejection>,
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
    let service = ChannelsService::new(&state);
    match service.list(query, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    payload: Result<Json<CreateChannelRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelsService::new(&state);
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
    let Ok(Path(channel_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelsService::new(&state);
    match service.find(channel_id).await {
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
    payload: Result<Json<UpdateChannelRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(channel_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelsService::new(&state);
    match service
        .update(
            admin.0.user.id,
            channel_id,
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

async fn delete_channel(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(channel_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelsService::new(&state);
    match service
        .delete(admin.0.user.id, channel_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn test_channel(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(channel_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelsService::new(&state);
    match service.test_channel(channel_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list_keys(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListChannelKeysQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Path(channel_id)) = path else {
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
    let service = ChannelKeysService::new(&state);
    match service.list(channel_id, query, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create_key(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<CreateChannelKeyRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(channel_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelKeysService::new(&state);
    match service
        .create(
            admin.0.user.id,
            channel_id,
            request,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update_key(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    payload: Result<Json<UpdateChannelKeyRequest>, JsonRejection>,
) -> Response {
    let Ok(Path((channel_id, key_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelKeysService::new(&state);
    match service
        .update(
            admin.0.user.id,
            channel_id,
            key_id,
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

async fn delete_key(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((channel_id, key_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ChannelKeysService::new(&state);
    match service
        .delete(
            admin.0.user.id,
            channel_id,
            key_id,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
