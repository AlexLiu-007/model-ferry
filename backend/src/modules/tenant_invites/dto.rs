use crate::modules::tenant_invites::repository::InviteSummary;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInviteRequest {
    pub email: String,
    #[serde(default)]
    pub expires_in_seconds: Option<i64>,
}

#[derive(Deserialize)]
pub struct ListInvitesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct InviteCreatedResponse {
    pub id: Uuid,
    pub email: String,
    pub token: String,
    pub url: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Serialize)]
pub struct InviteListResponse {
    pub items: Vec<InviteSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
