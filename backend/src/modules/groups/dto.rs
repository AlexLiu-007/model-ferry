use crate::modules::groups::repository::GroupSummary;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateGroupRequest {
    pub name: String,
    pub multiplier_bp: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateGroupRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub multiplier_bp: Option<i64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateGroupRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.multiplier_bp.is_some()
            || self.description.is_some()
            || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListGroupsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct GroupListResponse {
    pub items: Vec<GroupSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
