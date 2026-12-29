use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireScheduleManage, RequireScheduleRead};
use crate::modules::billing_schedules::dto::{
    CreateBillingScheduleRequest, UpdateBillingScheduleRequest,
};
use crate::modules::billing_schedules::error::BillingScheduleError;
use crate::modules::billing_schedules::service::BillingSchedulesService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Extension, Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list).post(create)).route(
        "/{id}",
        axum::routing::patch(update).delete(delete_schedule),
    )
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireScheduleRead,
) -> Response {
    let service = BillingSchedulesService::new(&state);
    match service.list().await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireScheduleManage(admin): RequireScheduleManage,
    payload: Result<Json<CreateBillingScheduleRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return BillingScheduleError::InvalidRequest.into_response(&request_id.0);
    };
    let service = BillingSchedulesService::new(&state);
    match service
        .create(admin.0.user.id, request, &request_id.0, client_ip.0)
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
    RequireScheduleManage(admin): RequireScheduleManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateBillingScheduleRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(schedule_id)) = path else {
        return BillingScheduleError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return BillingScheduleError::InvalidRequest.into_response(&request_id.0);
    };
    let service = BillingSchedulesService::new(&state);
    match service
        .update(
            admin.0.user.id,
            schedule_id,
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

async fn delete_schedule(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireScheduleManage(admin): RequireScheduleManage,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(schedule_id)) = path else {
        return BillingScheduleError::InvalidRequest.into_response(&request_id.0);
    };
    let service = BillingSchedulesService::new(&state);
    match service
        .delete(admin.0.user.id, schedule_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
