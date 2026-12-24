use crate::modules::users::repository::{TenantMemberSummary, UserSummary};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUserRequest {
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct ListUsersQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub tenant_id: Option<String>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Deserialize)]
pub struct ListTenantMembersQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Serialize)]
pub struct UserListResponse {
    pub items: Vec<UserSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct TenantMemberListResponse {
    pub items: Vec<TenantMemberSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
