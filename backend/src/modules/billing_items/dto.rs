use crate::modules::billing_items::repository::BillingItem;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBillingItemRequest {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBillingItemRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl UpdateBillingItemRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.unit.is_some()
            || self.category.is_some()
            || self.description.is_some()
            || self.status.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListBillingItemsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct BillingItemListResponse {
    pub items: Vec<BillingItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
