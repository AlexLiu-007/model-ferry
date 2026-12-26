use crate::modules::usage_mappings::repository::UsageMappingSummary;
use crate::modules::usage_mappings::templates::ProviderTemplate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpsertUsageMappingRequest {
    #[serde(default)]
    pub provider_id: Option<Uuid>,
    #[serde(default)]
    pub alias_id: Option<Uuid>,
    pub item_code: String,
    pub config: Value,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUsageMappingRequest {
    #[serde(default)]
    pub config: Option<Value>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateUsageMappingRequest {
    pub fn has_fields(&self) -> bool {
        self.config.is_some() || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListUsageMappingsQuery {
    pub provider_id: Option<String>,
    pub alias_id: Option<String>,
    pub item_code: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize)]
pub struct UsageMappingListResponse {
    pub items: Vec<UsageMappingSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyTemplateRequest {
    #[serde(default)]
    pub provider_id: Option<Uuid>,
    #[serde(default)]
    pub alias_id: Option<Uuid>,
    #[serde(default)]
    pub provider_code: Option<String>,
}

#[derive(Serialize)]
pub struct ApplyTemplateResponse {
    pub applied: usize,
    pub provider_code: String,
}

#[derive(Serialize)]
pub struct TemplatesResponse {
    pub templates: Vec<ProviderTemplate>,
}
