use Permission::{
    AdminUserManage, AuditRead, BillingItemManage, BillingItemRead, BillingReportRead,
    ChannelCostManage, ChannelManage, ChannelRead, ConfigRead, FxManage, FxRead,
    ModelDiscountManage, ModelDiscountRead, ModelManage, ModelPriceManage, ModelPriceRead,
    ModelRead, ModelVersionRead, ProviderManage, ProviderRead, RechargeRead, RechargeReview,
    RouteTargetManage, RouteTargetRead, ScheduleManage, ScheduleRead, SettingsManage, TenantDelete,
    TenantDiscountManage, TenantDiscountRead, TenantKeyManage, TenantKeyRead, TenantManage,
    TenantRateLimitManage, TenantRateLimitRead, TenantRead, UsageFinancial, UsageMappingManage,
    UsageMappingRead, UsageRead, UserDelete, UserManage, WalletAdjust, WalletRead,
};

pub const ROLE_SUPER_ADMIN: &str = "super_admin";
pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_OPERATIONS: &str = "operations";
pub const ROLE_FINANCE: &str = "finance";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Permission {
    AdminUserManage,
    SettingsManage,
    FxRead,
    FxManage,
    ScheduleRead,
    ScheduleManage,
    TenantRead,
    TenantManage,
    TenantDelete,
    TenantKeyRead,
    TenantKeyManage,
    UserManage,
    UserDelete,
    WalletRead,
    WalletAdjust,
    RechargeRead,
    RechargeReview,
    BillingReportRead,
    ChannelRead,
    ChannelManage,
    ChannelCostManage,
    ProviderRead,
    ProviderManage,
    ModelRead,
    ModelManage,
    ModelVersionRead,
    ModelDiscountRead,
    ModelDiscountManage,
    ModelPriceRead,
    ModelPriceManage,
    RouteTargetRead,
    RouteTargetManage,
    TenantDiscountRead,
    TenantDiscountManage,
    TenantRateLimitRead,
    TenantRateLimitManage,
    UsageRead,
    UsageFinancial,
    BillingItemRead,
    BillingItemManage,
    UsageMappingRead,
    UsageMappingManage,
    AuditRead,
    ConfigRead,
}

impl Permission {
    pub const fn as_str(self) -> &'static str {
        match self {
            AdminUserManage => "admin_user:manage",
            SettingsManage => "settings:manage",
            FxRead => "fx:read",
            FxManage => "fx:manage",
            ScheduleRead => "schedule:read",
            ScheduleManage => "schedule:manage",
            TenantRead => "tenant:read",
            TenantManage => "tenant:manage",
            TenantDelete => "tenant:delete",
            TenantKeyRead => "tenant_key:read",
            TenantKeyManage => "tenant_key:manage",
            UserManage => "user:manage",
            UserDelete => "user:delete",
            WalletRead => "wallet:read",
            WalletAdjust => "wallet:adjust",
            RechargeRead => "recharge:read",
            RechargeReview => "recharge:review",
            BillingReportRead => "billing_report:read",
            ChannelRead => "channel:read",
            ChannelManage => "channel:manage",
            ChannelCostManage => "channel:cost_manage",
            ProviderRead => "provider:read",
            ProviderManage => "provider:manage",
            ModelRead => "model:read",
            ModelManage => "model:manage",
            ModelVersionRead => "model_version:read",
            ModelDiscountRead => "model_discount:read",
            ModelDiscountManage => "model_discount:manage",
            ModelPriceRead => "model_price:read",
            ModelPriceManage => "model_price:manage",
            RouteTargetRead => "route_target:read",
            RouteTargetManage => "route_target:manage",
            TenantDiscountRead => "tenant_discount:read",
            TenantDiscountManage => "tenant_discount:manage",
            TenantRateLimitRead => "tenant_rate_limit:read",
            TenantRateLimitManage => "tenant_rate_limit:manage",
            UsageRead => "usage:read",
            UsageFinancial => "usage:financial",
            BillingItemRead => "billing_item:read",
            BillingItemManage => "billing_item:manage",
            UsageMappingRead => "usage_mapping:read",
            UsageMappingManage => "usage_mapping:manage",
            AuditRead => "audit:read",
            ConfigRead => "config:read",
        }
    }
}

const ALL_PERMISSIONS: [Permission; 44] = [
    AdminUserManage,
    SettingsManage,
    FxRead,
    FxManage,
    ScheduleRead,
    ScheduleManage,
    TenantRead,
    TenantManage,
    TenantDelete,
    TenantKeyRead,
    TenantKeyManage,
    UserManage,
    UserDelete,
    WalletRead,
    WalletAdjust,
    RechargeRead,
    RechargeReview,
    BillingReportRead,
    ChannelRead,
    ChannelManage,
    ChannelCostManage,
    ProviderRead,
    ProviderManage,
    ModelRead,
    ModelManage,
    ModelVersionRead,
    ModelDiscountRead,
    ModelDiscountManage,
    ModelPriceRead,
    ModelPriceManage,
    RouteTargetRead,
    RouteTargetManage,
    TenantDiscountRead,
    TenantDiscountManage,
    TenantRateLimitRead,
    TenantRateLimitManage,
    UsageRead,
    UsageFinancial,
    BillingItemRead,
    BillingItemManage,
    UsageMappingRead,
    UsageMappingManage,
    AuditRead,
    ConfigRead,
];

const ADMIN_PERMISSIONS: [Permission; 39] = [
    FxRead,
    ScheduleRead,
    TenantRead,
    TenantManage,
    TenantDelete,
    TenantKeyRead,
    TenantKeyManage,
    UserManage,
    UserDelete,
    WalletRead,
    WalletAdjust,
    RechargeRead,
    RechargeReview,
    BillingReportRead,
    ChannelRead,
    ChannelManage,
    ChannelCostManage,
    ProviderRead,
    ProviderManage,
    ModelRead,
    ModelManage,
    ModelVersionRead,
    ModelDiscountRead,
    ModelDiscountManage,
    ModelPriceRead,
    ModelPriceManage,
    RouteTargetRead,
    RouteTargetManage,
    TenantDiscountRead,
    TenantDiscountManage,
    TenantRateLimitRead,
    TenantRateLimitManage,
    UsageRead,
    UsageFinancial,
    BillingItemRead,
    BillingItemManage,
    UsageMappingRead,
    AuditRead,
    ConfigRead,
];

const OPERATIONS_PERMISSIONS: [Permission; 15] = [
    TenantRead,
    TenantManage,
    TenantKeyRead,
    TenantRateLimitRead,
    TenantRateLimitManage,
    UserManage,
    ChannelRead,
    ChannelManage,
    ProviderRead,
    ModelRead,
    ModelManage,
    ModelVersionRead,
    RouteTargetRead,
    RouteTargetManage,
    UsageRead,
];

const FINANCE_PERMISSIONS: [Permission; 28] = [
    FxRead,
    FxManage,
    ScheduleRead,
    ScheduleManage,
    TenantRead,
    WalletRead,
    WalletAdjust,
    RechargeRead,
    RechargeReview,
    BillingReportRead,
    ChannelRead,
    ChannelCostManage,
    ProviderRead,
    ModelRead,
    ModelVersionRead,
    ModelDiscountRead,
    ModelDiscountManage,
    ModelPriceRead,
    ModelPriceManage,
    TenantDiscountRead,
    TenantDiscountManage,
    TenantRateLimitRead,
    UsageRead,
    UsageFinancial,
    BillingItemRead,
    BillingItemManage,
    UsageMappingRead,
    AuditRead,
];

pub fn permissions_for_role(role: &str) -> Vec<Permission> {
    match role {
        ROLE_SUPER_ADMIN => ALL_PERMISSIONS.to_vec(),
        ROLE_ADMIN => ADMIN_PERMISSIONS.to_vec(),
        ROLE_OPERATIONS => OPERATIONS_PERMISSIONS.to_vec(),
        ROLE_FINANCE => FINANCE_PERMISSIONS.to_vec(),
        _ => Vec::new(),
    }
}

pub fn role_has_permission(role: &str, permission: Permission) -> bool {
    permissions_for_role(role).contains(&permission)
}

pub fn permission_names_for_role(role: &str) -> Vec<&'static str> {
    permissions_for_role(role)
        .into_iter()
        .map(Permission::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_permissions_follow_least_privilege() {
        assert!(role_has_permission(ROLE_SUPER_ADMIN, AdminUserManage));
        assert!(role_has_permission(ROLE_SUPER_ADMIN, SettingsManage));

        assert!(role_has_permission(ROLE_ADMIN, ChannelManage));
        assert!(role_has_permission(ROLE_ADMIN, WalletAdjust));
        assert!(!role_has_permission(ROLE_ADMIN, AdminUserManage));
        assert!(!role_has_permission(ROLE_ADMIN, SettingsManage));
        assert!(!role_has_permission(ROLE_ADMIN, FxManage));
        assert!(!role_has_permission(ROLE_ADMIN, ScheduleManage));
        assert!(!role_has_permission(ROLE_ADMIN, UsageMappingManage));

        assert!(role_has_permission(ROLE_OPERATIONS, ChannelManage));
        assert!(role_has_permission(ROLE_OPERATIONS, ModelManage));
        assert!(role_has_permission(ROLE_OPERATIONS, UsageRead));
        assert!(!role_has_permission(ROLE_OPERATIONS, UsageFinancial));
        assert!(!role_has_permission(ROLE_OPERATIONS, WalletRead));
        assert!(!role_has_permission(ROLE_OPERATIONS, WalletAdjust));
        assert!(!role_has_permission(ROLE_OPERATIONS, ChannelCostManage));
        assert!(!role_has_permission(ROLE_OPERATIONS, ModelPriceManage));
        assert!(!role_has_permission(ROLE_OPERATIONS, TenantDiscountRead));
        assert!(!role_has_permission(ROLE_OPERATIONS, AdminUserManage));

        assert!(role_has_permission(ROLE_FINANCE, WalletAdjust));
        assert!(role_has_permission(ROLE_FINANCE, RechargeReview));
        assert!(role_has_permission(ROLE_FINANCE, FxManage));
        assert!(role_has_permission(ROLE_FINANCE, ScheduleManage));
        assert!(role_has_permission(ROLE_FINANCE, ModelPriceManage));
        assert!(role_has_permission(ROLE_FINANCE, ChannelCostManage));
        assert!(role_has_permission(ROLE_FINANCE, BillingItemManage));
        assert!(role_has_permission(ROLE_FINANCE, AuditRead));
        assert!(!role_has_permission(ROLE_FINANCE, ChannelManage));
        assert!(!role_has_permission(ROLE_FINANCE, ModelManage));
        assert!(!role_has_permission(ROLE_FINANCE, TenantManage));
        assert!(!role_has_permission(ROLE_FINANCE, RouteTargetManage));
        assert!(!role_has_permission(ROLE_FINANCE, AdminUserManage));
        assert!(!role_has_permission(ROLE_FINANCE, SettingsManage));
    }
}
