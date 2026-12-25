use crate::api::middleware::request_id::RequestId;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::wallets::service::WalletsService;
use crate::state::AppState;
use axum::extract::{Extension, Json, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chrono::{DateTime, Utc};
use serde::Serialize;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(get_wallet))
}

#[derive(Serialize)]
struct WalletResponse {
    balance: i64,
    currency: String,
    updated_at: DateTime<Utc>,
}

async fn get_wallet(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
) -> Response {
    let service = WalletsService::new(&state);
    match service.find_by_tenant(auth.0.tenant_id).await {
        Ok(wallet) => Json(WalletResponse {
            balance: wallet.balance,
            currency: wallet.currency,
            updated_at: wallet.updated_at,
        })
        .into_response(),
        Err(error) => PortalError::from(error).into_response(&request_id.0),
    }
}
