use crate::modules::admin_users::repository::AdminUserSummary;
use crate::modules::auth::credential::CredentialEnvelope;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAdminUserRequest {
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAdminUserRequest {
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub role: Option<String>,
    pub status: Option<String>,
}

impl UpdateAdminUserRequest {
    pub fn has_fields(&self) -> bool {
        self.display_name.is_some()
            || self.email.is_some()
            || self.role.is_some()
            || self.status.is_some()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetPasswordRequest {
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
pub struct ListAdminUsersQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Serialize)]
pub struct AdminUserListResponse {
    pub items: Vec<AdminUserSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
