use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireFxManage, RequireFxRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::holidays::dto::{CreateHolidayRequest, ListHolidaysQuery};
use crate::modules::holidays::service::{self, HolidaysService};
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{date}", axum::routing::delete(delete_holiday))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireFxRead,
    query: Result<Query<ListHolidaysQuery>, QueryRejection>,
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
    let Some(year) = service::parse_year(query.year.as_deref()) else {
        return invalid();
    };
    let service = HolidaysService::new(&state);
    match service.list(year, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireFxManage(admin): RequireFxManage,
    payload: Result<Json<CreateHolidayRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = HolidaysService::new(&state);
    match service
        .create(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn delete_holiday(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireFxManage(admin): RequireFxManage,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let Ok(Path(date)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = HolidaysService::new(&state);
    match service
        .delete(admin.0.user.id, &date, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
