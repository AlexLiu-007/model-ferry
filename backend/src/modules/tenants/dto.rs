use crate::modules::tenants::repository::TenantSummary;
use crate::modules::users::repository::UserSummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

fn deserialize_nullable_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    <Option<String> as Deserialize>::deserialize(deserializer).map(Some)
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
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub contact_email: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub contact_phone: Option<Option<String>>,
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

    #[test]
    fn tenant_contact_fields_distinguish_missing_null_and_value() {
        let omitted =
            serde_json::from_str::<UpdateTenantRequest>("{}").expect("omitted fields parse");
        assert!(omitted.contact_email.is_none());
        assert!(omitted.contact_phone.is_none());
        assert!(!omitted.has_fields());

        let cleared = serde_json::from_str::<UpdateTenantRequest>(
            r#"{"contact_email":null,"contact_phone":null}"#,
        )
        .expect("explicit nulls parse");
        assert_eq!(cleared.contact_email, Some(None));
        assert_eq!(cleared.contact_phone, Some(None));
        assert!(cleared.has_fields());

        let set = serde_json::from_str::<UpdateTenantRequest>(
            r#"{"contact_email":"ops@acme.test","contact_phone":"13800000000"}"#,
        )
        .expect("values parse");
        assert_eq!(set.contact_email, Some(Some("ops@acme.test".to_owned())));
        assert_eq!(set.contact_phone, Some(Some("13800000000".to_owned())));
    }
}
