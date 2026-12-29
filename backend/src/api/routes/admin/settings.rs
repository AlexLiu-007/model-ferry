use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{AdminAuth, RequireSuperAdmin};
use crate::modules::auth::permissions::Permission;
use crate::modules::common::DomainError;
use crate::modules::settings::dto::{UpdateSettingsRequest, KEY_PLATFORM_NAME};
use crate::modules::settings::service::SettingsService;
use crate::state::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Json, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(get_settings).patch(update_settings))
}

async fn get_settings(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    admin: AdminAuth,
) -> Response {
    let service = SettingsService::new(&state);
    match service.list().await {
        Ok(mut response) => {
            if !admin.is_super_admin() && !admin.can(Permission::ConfigRead) {
                let include_fx = admin.can(Permission::FxRead);
                response.items.retain(|item| {
                    item.key == KEY_PLATFORM_NAME || (include_fx && item.key.starts_with("fx_"))
                });
            }
            Json(response).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update_settings(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireSuperAdmin(admin): RequireSuperAdmin,
    payload: Result<Json<UpdateSettingsRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = SettingsService::new(&state);
    match service
        .update(admin.0.user.id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
