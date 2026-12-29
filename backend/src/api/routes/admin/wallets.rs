use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireWalletAdjust, RequireWalletRead};
use crate::api::routes::parse_i64;
use crate::modules::common::DomainError;
use crate::modules::recharge::dto::AdjustWalletRequest;
use crate::modules::recharge::service::RechargeService;
use crate::modules::wallets::dto::{ListLedgerQuery, ListWalletsQuery};
use crate::modules::wallets::service::WalletsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list))
}

pub fn tenant_router() -> Router<AppState> {
    Router::new()
        .route("/{id}/wallet", get(find_wallet))
        .route("/{id}/wallet/adjust", post(adjust_wallet))
        .route("/{id}/wallet/ledger", get(ledger))
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireWalletRead,
    query: Result<Query<ListWalletsQuery>, QueryRejection>,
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
    let tenant_id = match query.tenant_id.as_deref() {
        None => None,
        Some("") => None,
        Some(raw) => match Uuid::parse_str(raw) {
            Ok(value) => Some(value),
            Err(_) => return invalid(),
        },
    };
    let service = WalletsService::new(&state);
    match service
        .list(page, page_size, tenant_id, query.currency)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn find_wallet(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireWalletRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = WalletsService::new(&state);
    match service.find_by_tenant(tenant_id).await {
        Ok(wallet) => Json(wallet).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn ledger(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireWalletRead,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListLedgerQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Path(tenant_id)) = path else {
        return invalid();
    };
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = WalletsService::new(&state);
    match service.ledger(tenant_id, page, page_size).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn adjust_wallet(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireWalletAdjust(admin): RequireWalletAdjust,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<AdjustWalletRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = RechargeService::new(&state);
    match service
        .adjust(&admin.0, tenant_id, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
