use crate::modules::models::repository::{ModelAliasSummary, PortalModelSummary};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelAliasRequest {
    pub name: String,
    #[serde(default)]
    pub owned_by: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelAliasRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub owned_by: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateModelAliasRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.owned_by.is_some()
            || self.description.is_some()
            || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListModelAliasesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct ModelAliasListResponse {
    pub items: Vec<ModelAliasSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct PortalModelListResponse {
    pub items: Vec<PortalModelSummary>,
}
