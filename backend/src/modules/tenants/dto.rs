use crate::modules::tenants::repository::TenantSummary;
use crate::modules::users::repository::UserSummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::FromRow;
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
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub rpm_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub tpm_limit: Option<Option<i64>>,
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
            || self.rpm_limit.is_some()
            || self.tpm_limit.is_some()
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
    fn rate_limit_fields_distinguish_absent_null_and_value() {
        let absent: UpdateTenantRequest = serde_json::from_str("{}").expect("absent");
        assert!(!absent.has_fields());
        assert_eq!(absent.rpm_limit, None);

        let cleared: UpdateTenantRequest =
            serde_json::from_str(r#"{"rpm_limit":null,"tpm_limit":null}"#).expect("cleared");
        assert!(cleared.has_fields());
        assert_eq!(cleared.rpm_limit, Some(None));
        assert_eq!(cleared.tpm_limit, Some(None));

        let set: UpdateTenantRequest =
            serde_json::from_str(r#"{"rpm_limit":60,"tpm_limit":100000}"#).expect("set");
        assert_eq!(set.rpm_limit, Some(Some(60)));
        assert_eq!(set.tpm_limit, Some(Some(100_000)));
    }
}
