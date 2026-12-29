use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::RequireAuditRead;
use crate::api::routes::parse_i64;
use crate::modules::audit::dto::AuditListQuery;
use crate::modules::audit::service::AuditService;
use crate::modules::common::DomainError;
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
    _admin: RequireAuditRead,
    query: Result<Query<AuditListQuery>, QueryRejection>,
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
    let service = AuditService::new(&state);
    match service.list(query, page, page_size).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
