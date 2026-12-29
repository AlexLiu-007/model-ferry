use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::RequireModelPriceManage;
use crate::modules::billing::dto::BillingPreviewRequest;
use crate::modules::billing::error::BillingPreviewError;
use crate::modules::billing::service::BillingService;
use crate::state::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Json, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new().route("/preview", post(preview))
}

async fn preview(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireModelPriceManage,
    payload: Result<Json<BillingPreviewRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return BillingPreviewError::InvalidRequest.into_response(&request_id.0);
    };
    match BillingService::new(&state).preview(request).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
