use crate::api::error::ApiError;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireFxManage, RequireFxRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::fx::dto::ListFxRatesQuery;
use crate::modules::fx::service::FxService;
use crate::modules::settings::dto::UpdateSettingsRequest;
use crate::modules::settings::service::SettingsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Extension, Json, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch};
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/rates", get(list_rates))
        .route("/settings", patch(update_fx_settings))
}

async fn list_rates(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireFxRead,
    query: Result<Query<ListFxRatesQuery>, QueryRejection>,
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
    let service = FxService::new(&state);
    match service.rates(page, page_size).await {
        Ok(response) => axum::Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update_fx_settings(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireFxManage(admin): RequireFxManage,
    payload: Result<Json<UpdateSettingsRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return ApiError::invalid_request().into_response(&request_id.0);
    };
    if request.values.is_empty() || request.values.keys().any(|key| !key.starts_with("fx_")) {
        return ApiError::invalid_request().into_response(&request_id.0);
    }
    let service = SettingsService::new(&state);
    match service
        .update(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
