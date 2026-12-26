use crate::api::middleware::request_id::RequestId;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::models::dto::PortalModelListQuery;
use crate::modules::models::service::ModelsService;
use crate::modules::portal_auth::error::PortalError;
use crate::state::AppState;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Extension, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _auth: PortalAuth,
    query: Result<Query<PortalModelListQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = ModelsService::new(&state);
    match service.list_portal(query.provider_id).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => PortalError::from(error).into_response(&request_id.0),
    }
}
