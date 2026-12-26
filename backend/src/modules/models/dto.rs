use crate::modules::models::repository::{ModelAliasSummary, PortalModelSummary};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelAliasRequest {
    pub name: String,
    pub provider_id: Uuid,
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
    pub provider_id: Option<Uuid>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateModelAliasRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.provider_id.is_some()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_requests_require_provider_and_reject_owned_by() {
        let provider_id = Uuid::nil();
        let create: CreateModelAliasRequest = serde_json::from_str(&format!(
            r#"{{"name":"gpt-4o","provider_id":"{provider_id}"}}"#
        ))
        .expect("create model alias");
        assert_eq!(create.provider_id, provider_id);

        assert!(serde_json::from_str::<CreateModelAliasRequest>(r#"{"name":"gpt-4o"}"#).is_err());
        assert!(serde_json::from_str::<CreateModelAliasRequest>(&format!(
            r#"{{"name":"gpt-4o","provider_id":"{provider_id}","owned_by":"OpenAI"}}"#
        ))
        .is_err());
        assert!(
            serde_json::from_str::<UpdateModelAliasRequest>(r#"{"owned_by":"OpenAI"}"#).is_err()
        );
    }
}
