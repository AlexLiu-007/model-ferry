use crate::modules::tenants::repository::TenantSummary;
use serde::{Deserialize, Serialize};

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
}

impl UpdateTenantRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.slug.is_some()
            || self.contact_email.is_some()
            || self.contact_phone.is_some()
            || self.remark.is_some()
            || self.status.is_some()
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
