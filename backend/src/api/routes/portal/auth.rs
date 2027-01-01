use crate::api::middleware::bearer::bearer_token;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::rate_limit::{rate_limit_middleware, RateLimiter};
use crate::api::middleware::request_id::RequestId;
use crate::modules::auth::credential::{ChangePasswordPayload, CredentialPurpose};
use crate::modules::auth::dto::CredentialChallengeQuery;
use crate::modules::email_verification::dto::SendEmailCodeRequest;
use crate::modules::email_verification::service::EmailVerificationService;
use crate::modules::portal_auth::dto::{
    AuthenticatedPortalUser, PortalChangePasswordRequest, PortalLoginEmailCodeRequest,
    PortalLoginRequest, RegisterMemberRequest, RegisterTenantRequest, RegistrationInfoQuery,
};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::PortalAuthService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, FromRequestParts, Json, Path, Query, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use std::sync::Arc;
use uuid::Uuid;

pub struct PortalAuth(pub AuthenticatedPortalUser);

pub struct PortalSessionAuth(pub AuthenticatedPortalUser);

pub fn router(
    registration_limiter: Arc<RateLimiter>,
    email_code_limiter: Arc<RateLimiter>,
    login_limiter: Arc<RateLimiter>,
) -> Router<AppState> {
    let registration = Router::new()
        .route("/credential-challenge", get(credential_challenge))
        .route("/registration-info", get(registration_info))
        .route("/register/tenant", post(register_tenant))
        .route("/register/member", post(register_member))
        .route_layer(middleware::from_fn_with_state(
            registration_limiter,
            rate_limit_middleware,
        ));
    let email_verification = Router::new()
        .route("/email-verification/send", post(send_email_code))
        .route_layer(middleware::from_fn_with_state(
            email_code_limiter,
            rate_limit_middleware,
        ));
    let login = Router::new()
        .route("/login", post(login))
        .route("/login/email-code", post(login_with_email_code))
        .route_layer(middleware::from_fn_with_state(
            login_limiter,
            rate_limit_middleware,
        ));
    let session = Router::new()
        .route("/me", get(me))
        .route("/logout", post(logout))
        .route(
            "/sessions",
            get(list_sessions).delete(revoke_other_sessions),
        )
        .route("/sessions/{id}", delete(revoke_session))
        .route("/change-password", post(change_password));
    registration
        .merge(email_verification)
        .merge(login)
        .merge(session)
        .route("/public-config", get(public_config))
}

async fn public_config(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
) -> Response {
    let service = PortalAuthService::new(&state);
    match service.public_config().await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn credential_challenge(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    query: Result<Query<CredentialChallengeQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let Some(purpose) = CredentialPurpose::parse_portal(&query.purpose) else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service.credential_challenge(purpose).await {
        Ok(challenge) => Json(challenge).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn registration_info(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    query: Result<Query<RegistrationInfoQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service.registration_info(&query.token).await {
        Ok(info) => Json(info).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn send_email_code(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<SendEmailCodeRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = EmailVerificationService::new(&state);
    match service.send(request, &request_id.0, client_ip.0).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn register_tenant(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<RegisterTenantRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .register_tenant(request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn register_member(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<RegisterMemberRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .register_member(request, &request_id.0, client_ip.0)
        .await
    {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn login(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<PortalLoginRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .login(
            &request.email,
            &request.credential,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn login_with_email_code(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<PortalLoginEmailCodeRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .login_with_email_code(
            &request.email,
            &request.email_code,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn me(State(state): State<AppState>, auth: PortalAuth) -> Response {
    let service = PortalAuthService::new(&state);
    Json(service.me(&auth.0)).into_response()
}

async fn list_sessions(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
) -> Response {
    let service = PortalAuthService::new(&state);
    match service.list_sessions(&auth.0).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn revoke_session(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(session_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    match service
        .revoke_session(&auth.0, session_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn revoke_other_sessions(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
) -> Response {
    let service = PortalAuthService::new(&state);
    match service
        .revoke_other_sessions(&auth.0, &request_id.0, client_ip.0)
        .await
    {
        Ok(revoked) => Json(serde_json::json!({ "revoked": revoked })).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn change_password(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalSessionAuth,
    payload: Result<Json<PortalChangePasswordRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let service = PortalAuthService::new(&state);
    let credential: ChangePasswordPayload = match service
        .decrypt_credential(CredentialPurpose::ChangePassword, &request.credential)
        .await
    {
        Ok(credential) => credential,
        Err(error) => return error.into_response(&request_id.0),
    };
    match service
        .change_password(
            &auth.0,
            credential.current_password,
            credential.new_password,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn logout(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalSessionAuth,
) -> Response {
    let service = PortalAuthService::new(&state);
    match service.logout(&auth.0, &request_id.0, client_ip.0).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

impl FromRequestParts<AppState> for PortalAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        extract_portal_user(parts, state, false)
            .await
            .map(PortalAuth)
    }
}

impl FromRequestParts<AppState> for PortalSessionAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        extract_portal_user(parts, state, true)
            .await
            .map(PortalSessionAuth)
    }
}

async fn extract_portal_user(
    parts: &Parts,
    state: &AppState,
    session_only: bool,
) -> Result<AuthenticatedPortalUser, Response> {
    let request_id = parts
        .extensions
        .get::<RequestId>()
        .map(|request_id| request_id.0.clone())
        .unwrap_or_else(mf_obs::request_id::generate_candidate);
    let Some(token) = bearer_token(&parts.headers) else {
        return Err(PortalError::Unauthorized.into_response(&request_id));
    };
    let service = PortalAuthService::new(state);
    let result = if session_only {
        service.authenticate_session(&token).await
    } else {
        service.authenticate(&token).await
    };
    result.map_err(|error| error.into_response(&request_id))
}
