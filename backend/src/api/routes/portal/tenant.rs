use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::parse_i64;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::portal_auth::dto::UpdatePortalTenantProfileRequest;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::PortalAuthService;
use crate::modules::tenant_invites::dto::{CreateInviteRequest, ListInvitesQuery};
use crate::modules::tenant_invites::service::TenantInvitesService;
use crate::modules::users::dto::ListTenantMembersQuery;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/profile", put(update_profile))
        .route("/members", get(list_members))
        .route("/members/{id}", delete(remove_member))
        .route("/members/{id}/reset-password", post(reset_member_password))
        .route("/member-invites", get(list_invites).post(create_invite))
        .route("/member-invites/{id}", delete(revoke_invite))
}

async fn update_profile(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    payload: Result<Json<UpdatePortalTenantProfileRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .update_tenant_profile(&auth.0, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(updated) => Json(updated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list_members(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<ListTenantMembersQuery>, QueryRejection>,
) -> Response {
    let invalid = || PortalError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = TenantInvitesService::new(&state);
    match service
        .list_members(&auth.0, page, page_size, query.keyword)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn reset_member_password(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(member_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantInvitesService::new(&state);
    match service
        .reset_member_password(&auth.0, member_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn remove_member(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(member_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantInvitesService::new(&state);
    match service
        .remove_member(&auth.0, member_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn create_invite(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    payload: Result<Json<CreateInviteRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantInvitesService::new(&state);
    match service
        .create(&auth.0, request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list_invites(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    query: Result<Query<ListInvitesQuery>, QueryRejection>,
) -> Response {
    let invalid = || PortalError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = TenantInvitesService::new(&state);
    match service.list(&auth.0, page, page_size, query.status).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn revoke_invite(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(invite_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantInvitesService::new(&state);
    match service
        .revoke(&auth.0, invite_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
