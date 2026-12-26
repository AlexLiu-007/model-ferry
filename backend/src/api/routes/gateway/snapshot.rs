use crate::api::error::ApiError;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::gateway::auth::authorize;
use crate::modules::gateway::dto::{parse_since, SnapshotQuery};
use crate::modules::gateway::service::GatewayService;
use crate::state::AppState;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

pub async fn get_snapshot(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    headers: HeaderMap,
    query: Result<Query<SnapshotQuery>, QueryRejection>,
) -> Response {
    if let Err(response) = authorize(&state, &headers, &request_id.0) {
        return response;
    }
    let Ok(Query(query)) = query else {
        return ApiError::invalid_request().into_response(&request_id.0);
    };
    let since = match parse_since(&query) {
        Ok(cursor) => cursor,
        Err(error) => return error.into_response(&request_id.0),
    };
    let service = GatewayService::new(&state);
    let (config_revision, fx_revision) = match service.revisions().await {
        Ok(revisions) => revisions,
        Err(error) => return error.into_response(&request_id.0),
    };
    if since.matches(config_revision, fx_revision) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    match service.build_snapshot(config_revision, fx_revision).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
