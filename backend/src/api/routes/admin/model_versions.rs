use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireModelManage, RequireModelVersionRead};
use crate::modules::common::DomainError;
use crate::modules::model_versions::dto::{CreateModelVersionRequest, UpdateModelVersionRequest};
use crate::modules::model_versions::service::ModelVersionsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Extension, Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{id}/versions", get(list).post(create))
        .route(
            "/{id}/versions/{version_id}",
            patch(update).delete(delete_version),
        )
        .route("/{id}/versions/{version_id}/activate", post(activate))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireModelVersionRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(alias_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelVersionsService::new(&state);
    match service.list(alias_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelManage(admin): RequireModelManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<CreateModelVersionRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(alias_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelVersionsService::new(&state);
    match service
        .create(
            admin.0.user.id,
            alias_id,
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

async fn activate(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelManage(admin): RequireModelManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((alias_id, version_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelVersionsService::new(&state);
    match service
        .activate(
            admin.0.user.id,
            alias_id,
            version_id,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(activated) => Json(activated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelManage(admin): RequireModelManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    payload: Result<Json<UpdateModelVersionRequest>, JsonRejection>,
) -> Response {
    let Ok(Path((alias_id, version_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelVersionsService::new(&state);
    match service
        .update(
            admin.0.user.id,
            alias_id,
            version_id,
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

async fn delete_version(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireModelManage(admin): RequireModelManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((alias_id, version_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelVersionsService::new(&state);
    match service
        .delete(
            admin.0.user.id,
            alias_id,
            version_id,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
