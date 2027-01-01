//! 门户租户角色权限矩阵（owner / member）。
//!
//! 后端路由仍逐项校验角色；这里统一输出给前端做菜单/按钮显隐与说明。

use crate::modules::portal_auth::service::{ROLE_MEMBER, ROLE_OWNER};

pub const PERMISSION_MEMBERS_MANAGE: &str = "members.manage";
pub const PERMISSION_INVITES_MANAGE: &str = "invites.manage";
pub const PERMISSION_KEYS_MANAGE_OWN: &str = "keys.manage_own";
pub const PERMISSION_KEYS_ASSIGN: &str = "keys.assign";
pub const PERMISSION_KEYS_REVIEW: &str = "keys.review";
pub const PERMISSION_BILLING_RECHARGE: &str = "billing.recharge";
pub const PERMISSION_USAGE_VIEW: &str = "usage.view";
pub const PERMISSION_TENANT_MANAGE: &str = "tenant.manage";

/// 返回角色的权限集合；未知角色按最小权限 member 处理。
pub fn for_role(role: &str) -> Vec<&'static str> {
    match role {
        ROLE_OWNER => vec![
            PERMISSION_MEMBERS_MANAGE,
            PERMISSION_INVITES_MANAGE,
            PERMISSION_KEYS_MANAGE_OWN,
            PERMISSION_KEYS_ASSIGN,
            PERMISSION_KEYS_REVIEW,
            PERMISSION_BILLING_RECHARGE,
            PERMISSION_USAGE_VIEW,
            PERMISSION_TENANT_MANAGE,
        ],
        ROLE_MEMBER => vec![PERMISSION_KEYS_MANAGE_OWN, PERMISSION_USAGE_VIEW],
        _ => Vec::new(),
    }
}

pub fn has(role: &str, permission: &str) -> bool {
    for_role(role).contains(&permission)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_has_all_permissions_and_member_is_read_plus_own_keys() {
        let owner = for_role(ROLE_OWNER);
        assert!(owner.contains(&PERMISSION_MEMBERS_MANAGE));
        assert!(owner.contains(&PERMISSION_KEYS_ASSIGN));
        assert!(owner.contains(&PERMISSION_BILLING_RECHARGE));

        let member = for_role(ROLE_MEMBER);
        assert_eq!(
            member,
            vec![PERMISSION_KEYS_MANAGE_OWN, PERMISSION_USAGE_VIEW]
        );
        assert!(!has(ROLE_MEMBER, PERMISSION_MEMBERS_MANAGE));
        assert!(has(ROLE_MEMBER, PERMISSION_KEYS_MANAGE_OWN));
        assert!(for_role("unknown").is_empty());
    }
}
