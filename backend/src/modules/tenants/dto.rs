use crate::modules::tenants::repository::TenantSummary;
use crate::modules::users::repository::UserSummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTenantRequest {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateTenantRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub restore_user_ids: Option<Vec<Uuid>>,
}

impl UpdateTenantRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.slug.is_some()
            || self.contact_email.is_some()
            || self.contact_phone.is_some()
            || self.remark.is_some()
            || self.status.is_some()
            || self.restore_user_ids.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListTenantsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct TenantListResponse {
    pub items: Vec<TenantSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct TenantTreeItem {
    #[serde(flatten)]
    pub tenant: TenantSummary,
    pub users: Vec<UserSummary>,
}

#[derive(Serialize)]
pub struct TenantTreeResponse {
    pub items: Vec<TenantTreeItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct DisabledUserItem {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub disabled_reason: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct DisabledUsersResponse {
    pub items: Vec<DisabledUserItem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenant_rate_limit_fields_are_rejected() {
        let request =
            serde_json::from_str::<UpdateTenantRequest>(r#"{"rpm_limit":60,"tpm_limit":100000}"#);
        assert!(request.is_err());
    }
}
