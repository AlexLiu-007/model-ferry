pub mod admin_users;
pub mod auth;

use crate::api::error::ApiError;
use crate::api::middleware::request_id::RequestId;
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::response::Response;
use axum::Router;
use std::future::Future;
use uuid::Uuid;

pub mod tenants;
pub mod users;
pub mod wallets;

pub fn parse_i64(value: Option<&str>, default: i64) -> Option<i64> {
    match value {
        None => Some(default),
        Some(raw) => raw.parse::<i64>().ok(),
    }
}

pub use auth::AdminAuth;

pub struct RequireSuperAdmin(pub AdminAuth);

impl FromRequestParts<AppState> for RequireSuperAdmin {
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
        async move {
            let admin = AdminAuth::from_request_parts(parts, state).await?;
            if admin.is_super_admin() {
                Ok(RequireSuperAdmin(admin))
            } else {
                Err(ApiError::forbidden().into_response(&request_id))
            }
        }
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/auth", auth::router())
        .nest("/admin-users", admin_users::router())
        .nest(
            "/tenants",
            tenants::router().merge(wallets::tenant_router()),
        )
        .nest("/users", users::router())
        .nest("/wallets", wallets::router())
}
