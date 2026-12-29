use crate::modules::channels::auth::AuthConfigInput;
use crate::modules::channels::keys::ChannelKeySummary;
use crate::modules::channels::repository::ChannelSummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

fn deserialize_optional_field<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateChannelRequest {
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub protocol_base_urls: Option<Value>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
    #[serde(default)]
    pub auth_config: Option<AuthConfigInput>,
    #[serde(default)]
    pub initial_secret: Option<String>,
    #[serde(default)]
    pub cost_discount_bp: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateChannelRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub protocol_base_urls: Option<Value>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub remark: Option<String>,
    #[serde(default)]
    pub auth_config: Option<AuthConfigInput>,
    #[serde(default)]
    pub cost_discount_bp: Option<i64>,
}

impl UpdateChannelRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.base_url.is_some()
            || self.protocol_base_urls.is_some()
            || self.weight.is_some()
            || self.status.is_some()
            || self.remark.is_some()
            || self.auth_config.is_some()
            || self.cost_discount_bp.is_some()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateChannelCostDiscountRequest {
    pub cost_discount_bp: i64,
}

#[derive(Deserialize)]
pub struct ListChannelsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct ChannelListResponse {
    pub items: Vec<ChannelSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct ChannelTestResponse {
    pub channel_id: Uuid,
    pub status: &'static str,
    pub message: &'static str,
}

pub const CHANNEL_TEST_MESSAGE: &str = "连通性测试占位：网关数据面接入后启用";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateChannelKeyRequest {
    pub label: String,
    pub secret: String,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateChannelKeyRequest {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub expires_at: Option<Option<DateTime<Utc>>>,
}

impl UpdateChannelKeyRequest {
    pub fn has_fields(&self) -> bool {
        self.label.is_some()
            || self.secret.is_some()
            || self.weight.is_some()
            || self.status.is_some()
            || self.expires_at.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListChannelKeysQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct ChannelKeyListResponse {
    pub items: Vec<ChannelKeySummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_key_update_distinguishes_absent_and_null_expiry() {
        let absent: UpdateChannelKeyRequest =
            serde_json::from_str(r#"{"status":"disabled"}"#).expect("absent expiry");
        assert_eq!(absent.expires_at, None);
        assert!(absent.has_fields());

        let cleared: UpdateChannelKeyRequest =
            serde_json::from_str(r#"{"expires_at":null}"#).expect("null expiry");
        assert_eq!(cleared.expires_at, Some(None));
        assert!(cleared.has_fields());

        let scheduled: UpdateChannelKeyRequest =
            serde_json::from_str(r#"{"expires_at":"2027-01-02T03:04:05Z"}"#)
                .expect("scheduled expiry");
        assert!(scheduled.expires_at.is_some_and(|value| value.is_some()));

        assert!(!serde_json::from_str::<UpdateChannelKeyRequest>("{}")
            .expect("empty object")
            .has_fields());
        assert!(serde_json::from_str::<UpdateChannelKeyRequest>(r#"{"unknown":1}"#).is_err());
        assert!(serde_json::from_str::<CreateChannelKeyRequest>(
            r#"{"label":"primary","secret":"12345678","priority_group":"primary"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateChannelKeyRequest>(
            r#"{"priority_group":"fallback"}"#
        )
        .is_err());
    }

    #[test]
    fn channel_requests_accept_auth_config_and_initial_secret() {
        let create: CreateChannelRequest = serde_json::from_str(
            r#"{"name":"main","base_url":"https://api.example.com","auth_config":{"auth_type":"bearer","auth_header_name":"Authorization","auth_value_prefix":"Bearer "},"initial_secret":"sk-test-12345678"}"#,
        )
        .expect("create channel");
        let auth = create.auth_config.expect("auth config");
        assert_eq!(auth.auth_type.as_deref(), Some("bearer"));
        assert_eq!(create.initial_secret.as_deref(), Some("sk-test-12345678"));

        let create_without_auth: CreateChannelRequest =
            serde_json::from_str(r#"{"name":"main","base_url":"https://api.example.com"}"#)
                .expect("create channel defaults");
        assert!(create_without_auth.auth_config.is_none());
        assert!(create_without_auth.initial_secret.is_none());

        let update: UpdateChannelRequest = serde_json::from_str(
            r#"{"auth_config":{"auth_type":"bearer","auth_header_name":"Authorization"}}"#,
        )
        .expect("update auth only");
        assert!(update.has_fields());
        assert!(serde_json::from_str::<UpdateChannelRequest>(
            r#"{"auth_config":{"auth_type":"query","auth_query_name":"key"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateChannelRequest>(
            r#"{"auth_config":{"auth_type":"bearer","extra_query":[]}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<CreateChannelRequest>(
            r#"{"name":"main","base_url":"https://api.example.com","auth_config":{"extra":[]}}"#
        )
        .is_err());
    }

    #[test]
    fn channel_requests_reject_provider_id() {
        assert!(serde_json::from_str::<CreateChannelRequest>(
            r#"{"provider_id":"00000000-0000-0000-0000-000000000000","name":"main","base_url":"https://api.example.com"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UpdateChannelRequest>(
            r#"{"provider_id":"00000000-0000-0000-0000-000000000000"}"#
        )
        .is_err());
    }
}
