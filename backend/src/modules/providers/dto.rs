use crate::modules::channels::auth::AuthConfigInput;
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
    #[serde(default)]
    pub auth_config: Option<AuthConfigInput>,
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
    #[serde(default)]
    pub auth_config: Option<AuthConfigInput>,
}

impl UpdateProviderRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.status.is_some()
            || self.remark.is_some()
            || self.auth_config.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_requests_carry_optional_auth_config() {
        let create: CreateProviderRequest = serde_json::from_str(
            r#"{"code":"anthropic","name":"Anthropic","auth_config":{"auth_type":"api_key_header","auth_header_name":"x-api-key","extra_headers":[{"name":"anthropic-version","value":"2023-06-01"}]}}"#,
        )
        .expect("create provider with auth config");
        assert_eq!(
            create
                .auth_config
                .as_ref()
                .map(|config| config.auth_type.as_deref()),
            Some(Some("api_key_header"))
        );
        let update: UpdateProviderRequest =
            serde_json::from_str(r#"{"auth_config":{"auth_type":"none"}}"#)
                .expect("update provider auth only");
        assert!(update.has_fields());
        assert!(serde_json::from_str::<CreateProviderRequest>(
            r#"{"code":"anthropic","name":"Anthropic","auth_config":{"unknown":true}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateProviderRequest>(r#"{"auth_config":1}"#).is_err());
        assert!(serde_json::from_str::<CreateProviderRequest>(
            r#"{"code":"anthropic","name":"Anthropic","auth_config":{"auth_type":"query","auth_query_name":"key"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateProviderRequest>(
            r#"{"auth_config":{"auth_type":"bearer","extra_query":[{"name":"api-version","value":"2024-02-01"}]}}"#
        )
        .is_err());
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
