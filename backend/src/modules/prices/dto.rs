use crate::modules::prices::repository::ModelPriceSummary;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelPriceItemInput {
    pub item_code: String,
    #[serde(default)]
    pub per_units: Option<i64>,
    #[serde(default)]
    pub prices: Option<Value>,
    #[serde(default)]
    pub cost_prices: Option<Value>,
    #[serde(default)]
    pub cost_mode: Option<String>,
    #[serde(default)]
    pub cost_mapping: Option<Value>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelPriceRequest {
    pub alias_id: Uuid,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub tier_scheme: Option<Value>,
    #[serde(default)]
    pub schedule: Option<Value>,
    pub items: Vec<ModelPriceItemInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelPriceRequest {
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub tier_scheme: Option<Value>,
    #[serde(default)]
    pub schedule: Option<Value>,
    #[serde(default)]
    pub items: Option<Vec<ModelPriceItemInput>>,
}

impl UpdateModelPriceRequest {
    pub fn has_fields(&self) -> bool {
        self.currency.is_some()
            || self.tier_scheme.is_some()
            || self.schedule.is_some()
            || self.items.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListModelPricesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Serialize)]
pub struct ModelPriceListResponse {
    pub items: Vec<ModelPriceSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
