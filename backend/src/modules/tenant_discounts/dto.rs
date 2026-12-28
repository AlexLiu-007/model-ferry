use crate::modules::tenant_discounts::repository::TenantDiscountGroup;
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
pub struct CreateTenantDiscountBatchRequest {
    pub tenant_id: Uuid,
    pub alias_ids: Vec<Uuid>,
    #[serde(default)]
    pub channel_id: Option<Uuid>,
    #[serde(default)]
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i64,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateTenantDiscountBatchRequest {
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
    #[serde(default)]
    pub alias_ids: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub channel_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub channel_key_id: Option<Option<Uuid>>,
    #[serde(default)]
    pub discount_bp: Option<i64>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateTenantDiscountBatchRequest {
    pub fn has_fields(&self) -> bool {
        self.tenant_id.is_some()
            || self.alias_ids.is_some()
            || self.channel_id.is_some()
            || self.channel_key_id.is_some()
            || self.discount_bp.is_some()
            || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListTenantDiscountsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct TenantDiscountListResponse {
    pub items: Vec<TenantDiscountGroup>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
