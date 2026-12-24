use crate::modules::users::repository::UserSummary;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateUserRequest {
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUserRequest {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateUserRequest {
    pub fn has_fields(&self) -> bool {
        self.email.is_some() || self.display_name.is_some() || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListUsersQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub tenant_id: Option<String>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Serialize)]
pub struct UserListResponse {
    pub items: Vec<UserSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
