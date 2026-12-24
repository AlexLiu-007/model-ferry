use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::modules::admin_users::dto::ChangePasswordRequest;
use crate::modules::admin_users::error::AdminUsersError;
use crate::modules::admin_users::service::AdminUsersService;
use crate::modules::auth::credential::{ChangePasswordPayload, CredentialPurpose, PasswordPayload};
use crate::modules::auth::dto::{CredentialChallengeQuery, LoginRequest};
use crate::modules::auth::error::AuthError;
use crate::modules::auth::service::{AuthService, AuthenticatedAdmin};
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Extension, FromRequestParts, Json, Query, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use std::future::Future;
use uuid::Uuid;

pub struct AdminAuth(pub AuthenticatedAdmin);

impl AdminAuth {
    pub fn is_super_admin(&self) -> bool {
        self.0.is_super_admin()
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/change-password", post(change_password))
        .route("/credential-challenge", get(credential_challenge))
}

async fn credential_challenge(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    query: Result<Query<CredentialChallengeQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return AuthError::InvalidRequest.into_response(&request_id.0);
    };
    let Some(purpose) = CredentialPurpose::parse(&query.purpose) else {
        return AuthError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AuthService::new(&state);
    match service.credential_challenge(purpose).await {
        Ok(challenge) => Json(challenge).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn login(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    payload: Result<Json<LoginRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return AuthError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AuthService::new(&state);
    let credential: PasswordPayload = match service
        .decrypt_credential(CredentialPurpose::Login, &request.credential)
        .await
    {
        Ok(credential) => credential,
        Err(error) => return error.into_response(&request_id.0),
    };
    match service
        .login(
            request.identifier,
            credential.password,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn logout(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
) -> Response {
    let service = AuthService::new(&state);
    match service.logout(&admin.0, &request_id.0, client_ip.0).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn me(State(state): State<AppState>, admin: AdminAuth) -> Response {
    let service = AuthService::new(&state);
    Json(service.me(&admin.0)).into_response()
}

async fn change_password(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    payload: Result<Json<ChangePasswordRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = payload else {
        return AdminUsersError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AdminUsersService::new(&state);
    let credential: ChangePasswordPayload = match service
        .decrypt_credential(CredentialPurpose::ChangePassword, &request.credential)
        .await
    {
        Ok(credential) => credential,
        Err(error) => return error.into_response(&request_id.0),
    };
    match service
        .change_password(
            &admin.0,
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

impl FromRequestParts<AppState> for AdminAuth {
    type Rejection = Response;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let request_id = parts
            .extensions
            .get::<RequestId>()
            .map(|request_id| request_id.0.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let token = bearer_token(&parts.headers);
        let state = state.clone();
        async move {
            let Some(token) = token else {
                return Err(AuthError::Unauthorized.into_response(&request_id));
            };
            let service = AuthService::new(&state);
            match service.authenticate(&token).await {
                Ok(admin) => Ok(AdminAuth(admin)),
                Err(error) => Err(error.into_response(&request_id)),
            }
        }
    }
}

fn bearer_token(headers: &axum::http::HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("Bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_owned())
}
