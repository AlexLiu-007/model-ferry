use crate::modules::providers::repository::ProviderSummary;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateProviderRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateProviderRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
}

impl UpdateProviderRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some() || self.status.is_some() || self.remark.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_requests_reject_auth_config() {
        assert!(serde_json::from_str::<CreateProviderRequest>(
            r#"{"code":"anthropic","name":"Anthropic","auth_config":{"auth_type":"bearer"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateProviderRequest>(
            r#"{"auth_config":{"auth_type":"none"}}"#
        )
        .is_err());
        let update: UpdateProviderRequest =
            serde_json::from_str(r#"{"name":"Anthropic"}"#).expect("update name");
        assert!(update.has_fields());
    }
}

#[derive(Deserialize)]
pub struct ListProvidersQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct ProviderListResponse {
    pub items: Vec<ProviderSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
