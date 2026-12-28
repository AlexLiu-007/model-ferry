pub mod admin_users;
pub mod audit;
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

pub mod billing;
pub mod billing_items;
pub mod billing_schedules;
pub mod channels;
pub mod config_revisions;
pub mod fx;
pub mod groups;
pub mod holidays;
pub mod keys;
pub mod model_versions;
pub mod models;
pub mod prices;
pub mod providers;
pub mod recharge;
pub mod route_targets;
pub mod settings;
pub mod tenant_discounts;
pub mod tenants;
pub mod usage;
pub mod usage_mappings;
pub mod users;
pub mod wallets;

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
        .nest("/audit-logs", audit::router())
        .nest("/auth", auth::router())
        .nest("/admin-users", admin_users::router())
        .nest("/billing", billing::router())
        .nest("/billing-items", billing_items::router())
        .nest("/billing-schedules", billing_schedules::router())
        .nest("/channels", channels::router())
        .nest("/fx", fx::router())
        .nest("/groups", groups::router())
        .nest("/holidays", holidays::router())
        .nest(
            "/models",
            models::router()
                .merge(model_versions::router())
                .merge(route_targets::router()),
        )
        .nest("/models/prices", prices::router())
        .nest("/route-targets", route_targets::global_router())
        .nest("/prices", prices::router())
        .nest("/providers", providers::router())
        .nest("/recharge-orders", recharge::router())
        .nest(
            "/tenants",
            tenants::router()
                .merge(keys::tenant_router())
                .merge(wallets::tenant_router()),
        )
        .nest("/tenant-discounts", tenant_discounts::router())
        .nest("/config", config_revisions::router())
        .nest("/settings", settings::router())
        .nest("/usage-mappings", usage_mappings::router())
        .nest("/usage", usage::router())
        .nest("/users", users::router())
        .nest("/wallets", wallets::router())
}
