use crate::api::middleware::bearer::bearer_token;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::rate_limit::{rate_limit_middleware, RateLimiter};
use crate::api::middleware::request_id::RequestId;
use crate::modules::admin_users::dto::ChangePasswordRequest;
use crate::modules::admin_users::error::AdminUsersError;
use crate::modules::admin_users::service::AdminUsersService;
use crate::modules::auth::credential::{ChangePasswordPayload, CredentialPurpose, PasswordPayload};
use crate::modules::auth::dto::{CredentialChallengeQuery, LoginRequest};
use crate::modules::auth::error::AuthError;
use crate::modules::auth::service::{AuthService, AuthenticatedAdmin};
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, FromRequestParts, Json, Path, Query, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
const LOGIN_RATE_LIMIT: usize = 10;
const CHALLENGE_RATE_LIMIT: usize = 30;

pub struct AdminAuth(pub AuthenticatedAdmin);

impl AdminAuth {
    pub fn is_super_admin(&self) -> bool {
        self.0.is_super_admin()
    }

    pub fn can(&self, permission: crate::modules::auth::permissions::Permission) -> bool {
        crate::modules::auth::permissions::role_has_permission(&self.0.user.role, permission)
    }

    pub fn permissions(&self) -> Vec<&'static str> {
        crate::modules::auth::permissions::permission_names_for_role(&self.0.user.role)
    }
}

pub fn router() -> Router<AppState> {
    let login_limiter = Arc::new(RateLimiter::new(LOGIN_RATE_LIMIT, RATE_LIMIT_WINDOW));
    let challenge_limiter = Arc::new(RateLimiter::new(CHALLENGE_RATE_LIMIT, RATE_LIMIT_WINDOW));
    let login_router =
        Router::new()
            .route("/login", post(login))
            .route_layer(middleware::from_fn_with_state(
                login_limiter,
                rate_limit_middleware,
            ));
    let challenge_router = Router::new()
        .route("/credential-challenge", get(credential_challenge))
        .route_layer(middleware::from_fn_with_state(
            challenge_limiter,
            rate_limit_middleware,
        ));
    let session_router = Router::new()
        .route("/logout", post(logout))
        .route(
            "/sessions",
            get(list_sessions).delete(revoke_other_sessions),
        )
        .route("/sessions/{id}", delete(revoke_session))
        .route("/me", get(me))
        .route("/change-password", post(change_password));
    login_router.merge(challenge_router).merge(session_router)
}

async fn credential_challenge(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    query: Result<Query<CredentialChallengeQuery>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return AuthError::InvalidRequest.into_response(&request_id.0);
    };
    let Some(purpose) = CredentialPurpose::parse_admin(&query.purpose) else {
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

async fn list_sessions(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    admin: AdminAuth,
) -> Response {
    let service = AuthService::new(&state);
    match service.list_sessions(&admin.0).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn revoke_session(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(session_id)) = path else {
        return AuthError::InvalidRequest.into_response(&request_id.0);
    };
    let service = AuthService::new(&state);
    match service
        .revoke_session(&admin.0, session_id, &request_id.0, client_ip.0)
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
    admin: AdminAuth,
) -> Response {
    let service = AuthService::new(&state);
    match service
        .revoke_other_sessions(&admin.0, &request_id.0, client_ip.0)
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
            .unwrap_or_else(mf_obs::request_id::generate_candidate);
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
