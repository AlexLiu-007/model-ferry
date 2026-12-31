use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireRouteTargetManage, RequireRouteTargetRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::route_targets::dto::{
    BatchReplaceRouteTargetsRequest, CreateRouteTargetRequest, ListAliasRouteTargetsQuery,
    ListRouteTargetsQuery, UpdateRouteTargetRequest,
};
use crate::modules::route_targets::service::RouteTargetsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, put};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{id}/targets", get(list).post(create))
        .route("/{id}/targets/batch", put(batch_replace))
        .route(
            "/{id}/targets/{target_id}",
            patch(update).delete(delete_target),
        )
        .route("/{id}/route-targets", get(list).post(create))
        .route(
            "/{id}/route-targets/{target_id}",
            patch(update).delete(delete_target),
        )
}

pub fn global_router() -> Router<AppState> {
    Router::new().route("/", get(list_global))
}

fn parse_optional_uuid(raw: Option<&str>) -> Result<Option<Uuid>, ()> {
    match raw {
        None | Some("") => Ok(None),
        Some(value) => Uuid::parse_str(value).map(Some).map_err(|_| ()),
    }
}

async fn list_global(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireRouteTargetRead,
    query: Result<Query<ListRouteTargetsQuery>, QueryRejection>,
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
    let Ok(alias_id) = parse_optional_uuid(query.alias_id.as_deref()) else {
        return invalid();
    };
    let Ok(channel_id) = parse_optional_uuid(query.channel_id.as_deref()) else {
        return invalid();
    };
    let Ok(version_id) = parse_optional_uuid(query.version_id.as_deref()) else {
        return invalid();
    };
    let service = RouteTargetsService::new(&state);
    match service
        .list_global(query, alias_id, channel_id, version_id, page, page_size)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireRouteTargetRead,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListAliasRouteTargetsQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Path(alias_id)) = path else {
        return invalid();
    };
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Ok(version_id) = parse_optional_uuid(query.version_id.as_deref()) else {
        return invalid();
    };
    let service = RouteTargetsService::new(&state);
    match service.list(alias_id, version_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRouteTargetManage(admin): RequireRouteTargetManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<CreateRouteTargetRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(alias_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RouteTargetsService::new(&state);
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

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRouteTargetManage(admin): RequireRouteTargetManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    payload: Result<Json<UpdateRouteTargetRequest>, JsonRejection>,
) -> Response {
    let Ok(Path((alias_id, target_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RouteTargetsService::new(&state);
    match service
        .update(
            admin.0.user.id,
            alias_id,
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

async fn batch_replace(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRouteTargetManage(admin): RequireRouteTargetManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<BatchReplaceRouteTargetsRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(alias_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RouteTargetsService::new(&state);
    match service
        .batch_replace(
            admin.0.user.id,
            alias_id,
            request,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn delete_target(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireRouteTargetManage(admin): RequireRouteTargetManage,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((alias_id, target_id))) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RouteTargetsService::new(&state);
    match service
        .delete(
            admin.0.user.id,
            alias_id,
            target_id,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
