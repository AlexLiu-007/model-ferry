use crate::modules::prices::repository::ModelPriceSummary;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelPriceRequest {
    pub alias_id: Uuid,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub sale_input_per_million: Option<i64>,
    #[serde(default)]
    pub sale_output_per_million: Option<i64>,
    #[serde(default)]
    pub sale_cached_input_per_million: Option<i64>,
    #[serde(default)]
    pub sale_cache_write_per_million: Option<i64>,
    #[serde(default)]
    pub sale_reasoning_per_million: Option<i64>,
    #[serde(default)]
    pub cost_input_per_million: Option<i64>,
    #[serde(default)]
    pub cost_output_per_million: Option<i64>,
    #[serde(default)]
    pub cost_cached_input_per_million: Option<i64>,
    #[serde(default)]
    pub cost_cache_write_per_million: Option<i64>,
    #[serde(default)]
    pub cost_reasoning_per_million: Option<i64>,
    #[serde(default)]
    pub per_request: Option<i64>,
    #[serde(default)]
    pub tiers: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelPriceRequest {
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub sale_input_per_million: Option<i64>,
    #[serde(default)]
    pub sale_output_per_million: Option<i64>,
    #[serde(default)]
    pub sale_cached_input_per_million: Option<i64>,
    #[serde(default)]
    pub sale_cache_write_per_million: Option<i64>,
    #[serde(default)]
    pub sale_reasoning_per_million: Option<i64>,
    #[serde(default)]
    pub cost_input_per_million: Option<i64>,
    #[serde(default)]
    pub cost_output_per_million: Option<i64>,
    #[serde(default)]
    pub cost_cached_input_per_million: Option<i64>,
    #[serde(default)]
    pub cost_cache_write_per_million: Option<i64>,
    #[serde(default)]
    pub cost_reasoning_per_million: Option<i64>,
    #[serde(default)]
    pub per_request: Option<i64>,
    #[serde(default)]
    pub tiers: Option<Value>,
}

impl UpdateModelPriceRequest {
    pub fn has_fields(&self) -> bool {
        self.currency.is_some()
            || self.sale_input_per_million.is_some()
            || self.sale_output_per_million.is_some()
            || self.sale_cached_input_per_million.is_some()
            || self.sale_cache_write_per_million.is_some()
            || self.sale_reasoning_per_million.is_some()
            || self.cost_input_per_million.is_some()
            || self.cost_output_per_million.is_some()
            || self.cost_cached_input_per_million.is_some()
            || self.cost_cache_write_per_million.is_some()
            || self.cost_reasoning_per_million.is_some()
            || self.per_request.is_some()
            || self.tiers.is_some()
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
