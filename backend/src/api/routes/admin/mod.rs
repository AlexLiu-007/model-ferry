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

pub mod billing;
pub mod billing_items;
pub mod billing_schedules;
pub mod channels;
pub mod config_revisions;
pub mod dlq;
pub mod fx;
pub mod holidays;
pub mod keys;
pub mod model_versions;
pub mod models;
pub mod prices;
pub mod providers;
pub mod recharge;
pub mod route_targets;
pub mod settings;
pub mod system;
pub mod tenant_discounts;
pub mod tenant_rate_limits;
pub mod tenants;
pub mod usage;
pub mod usage_mappings;
pub mod users;
pub mod wallets;

pub use auth::AdminAuth;

macro_rules! permission_guard {
    ($name:ident => $permission:ident) => {
        pub struct $name(pub AdminAuth);

        impl FromRequestParts<AppState> for $name {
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
                async move {
                    let admin = AdminAuth::from_request_parts(parts, state).await?;
                    if admin.can(crate::modules::auth::permissions::Permission::$permission) {
                        Ok($name(admin))
                    } else {
                        Err(ApiError::forbidden().into_response(&request_id))
                    }
                }
            }
        }
    };
}

permission_guard!(RequireAdminUserManage => AdminUserManage);
permission_guard!(RequireSettingsManage => SettingsManage);
permission_guard!(RequireFxRead => FxRead);
permission_guard!(RequireFxManage => FxManage);
permission_guard!(RequireScheduleRead => ScheduleRead);
permission_guard!(RequireScheduleManage => ScheduleManage);
permission_guard!(RequireTenantRead => TenantRead);
permission_guard!(RequireTenantManage => TenantManage);
permission_guard!(RequireTenantDelete => TenantDelete);
permission_guard!(RequireTenantKeyRead => TenantKeyRead);
permission_guard!(RequireTenantKeyManage => TenantKeyManage);
permission_guard!(RequireUserManage => UserManage);
permission_guard!(RequireUserDelete => UserDelete);
permission_guard!(RequireWalletRead => WalletRead);
permission_guard!(RequireWalletAdjust => WalletAdjust);
permission_guard!(RequireRechargeRead => RechargeRead);
permission_guard!(RequireRechargeReview => RechargeReview);
permission_guard!(RequireBillingReportRead => BillingReportRead);
permission_guard!(RequireChannelRead => ChannelRead);
permission_guard!(RequireChannelManage => ChannelManage);
permission_guard!(RequireChannelCostManage => ChannelCostManage);
permission_guard!(RequireProviderRead => ProviderRead);
permission_guard!(RequireProviderManage => ProviderManage);
permission_guard!(RequireModelRead => ModelRead);
permission_guard!(RequireModelManage => ModelManage);
permission_guard!(RequireModelVersionRead => ModelVersionRead);
permission_guard!(RequireModelDiscountManage => ModelDiscountManage);
permission_guard!(RequireModelPriceRead => ModelPriceRead);
permission_guard!(RequireModelPriceManage => ModelPriceManage);
permission_guard!(RequireRouteTargetRead => RouteTargetRead);
permission_guard!(RequireRouteTargetManage => RouteTargetManage);
permission_guard!(RequireTenantDiscountRead => TenantDiscountRead);
permission_guard!(RequireTenantDiscountManage => TenantDiscountManage);
permission_guard!(RequireTenantRateLimitRead => TenantRateLimitRead);
permission_guard!(RequireTenantRateLimitManage => TenantRateLimitManage);
permission_guard!(RequireUsageRead => UsageRead);
permission_guard!(RequireBillingItemRead => BillingItemRead);
permission_guard!(RequireBillingItemManage => BillingItemManage);
permission_guard!(RequireUsageMappingRead => UsageMappingRead);
permission_guard!(RequireUsageMappingManage => UsageMappingManage);
permission_guard!(RequireAuditRead => AuditRead);
permission_guard!(RequireConfigRead => ConfigRead);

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
            .unwrap_or_else(mf_obs::request_id::generate_candidate);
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
        .nest("/tenant-rate-limits", tenant_rate_limits::router())
        .nest("/config", config_revisions::router())
        .nest("/settings", settings::router())
        .nest("/system", system::router())
        .nest(
            "/notifications",
            crate::modules::notifications::admin_notification_router(),
        )
        .nest("/usage-mappings", usage_mappings::router())
        .nest("/usage", usage::router())
        .nest("/users", users::router())
        .nest("/wallets", wallets::router())
}
