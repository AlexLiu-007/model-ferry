use crate::modules::tenant_rate_limits::repository::TenantRateLimitItem;
use serde::{Deserialize, Deserializer, Serialize};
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
pub struct CreateTenantRateLimitRequest {
    pub tenant_id: Uuid,
    #[serde(default)]
    pub alias_id: Option<Uuid>,
    #[serde(default)]
    pub rpm_limit: Option<i64>,
    #[serde(default)]
    pub tpm_limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateTenantRateLimitRequest {
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub alias_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub rpm_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub tpm_limit: Option<Option<i64>>,
}

impl UpdateTenantRateLimitRequest {
    pub fn has_fields(&self) -> bool {
        self.tenant_id.is_some()
            || self.alias_id.is_some()
            || self.rpm_limit.is_some()
            || self.tpm_limit.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListTenantRateLimitsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Serialize)]
pub struct TenantRateLimitListResponse {
    pub items: Vec<TenantRateLimitItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_fields_distinguish_absent_null_and_value() {
        let absent: UpdateTenantRateLimitRequest = serde_json::from_str("{}").expect("absent");
        assert!(!absent.has_fields());
        assert_eq!(absent.alias_id, None);
        assert_eq!(absent.rpm_limit, None);

        let cleared: UpdateTenantRateLimitRequest =
            serde_json::from_str(r#"{"alias_id":null,"rpm_limit":null,"tpm_limit":null}"#)
                .expect("cleared");
        assert!(cleared.has_fields());
        assert_eq!(cleared.alias_id, Some(None));
        assert_eq!(cleared.rpm_limit, Some(None));
        assert_eq!(cleared.tpm_limit, Some(None));

        let set: UpdateTenantRateLimitRequest = serde_json::from_str(
            r#"{"alias_id":"11111111-1111-1111-1111-111111111111","rpm_limit":60}"#,
        )
        .expect("set");
        assert_eq!(
            set.alias_id,
            Some(Some(Uuid::from_u128(
                0x1111_1111_1111_1111_1111_1111_1111_1111
            )))
        );
        assert_eq!(set.rpm_limit, Some(Some(60)));
        assert_eq!(set.tpm_limit, None);
    }
}
