use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireUsageMappingManage, RequireUsageMappingRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::usage_mappings::dto::{
    ApplyTemplateRequest, ListUsageMappingsQuery, UpdateUsageMappingRequest,
    UpsertUsageMappingRequest,
};
use crate::modules::usage_mappings::service::UsageMappingsService;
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
        .route("/", get(list).post(upsert))
        .route("/templates", get(templates))
        .route("/apply-template", post(apply_template))
        .route("/{id}", get(find).patch(update).delete(delete_mapping))
}

fn parse_optional_uuid(raw: Option<&str>) -> Result<Option<Uuid>, ()> {
    match raw {
        None | Some("") => Ok(None),
        Some(value) => Uuid::parse_str(value).map(Some).map_err(|_| ()),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireUsageMappingRead,
    query: Result<Query<ListUsageMappingsQuery>, QueryRejection>,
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
    let service = UsageMappingsService::new(&state);
    match service.list(query, alias_id, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn find(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireUsageMappingRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(mapping_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageMappingsService::new(&state);
    match service.find(mapping_id).await {
        Ok(found) => Json(found).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn upsert(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUsageMappingManage(admin): RequireUsageMappingManage,
    payload: Result<Json<UpsertUsageMappingRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageMappingsService::new(&state);
    match service
        .upsert(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok((saved, created)) => {
            let status = if created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (status, Json(saved)).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUsageMappingManage(admin): RequireUsageMappingManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateUsageMappingRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(mapping_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageMappingsService::new(&state);
    match service
        .update(
            admin.0.user.id,
            mapping_id,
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

async fn delete_mapping(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUsageMappingManage(admin): RequireUsageMappingManage,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(mapping_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageMappingsService::new(&state);
    match service
        .delete(admin.0.user.id, mapping_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn templates(State(state): State<AppState>, _admin: RequireUsageMappingRead) -> Response {
    let service = UsageMappingsService::new(&state);
    Json(service.templates()).into_response()
}

async fn apply_template(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireUsageMappingManage(admin): RequireUsageMappingManage,
    payload: Result<Json<ApplyTemplateRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = UsageMappingsService::new(&state);
    match service
        .apply_template(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
