use crate::modules::prices::repository::ModelPriceSummary;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// 将显式 `null` 反序列化为 `Some(None)`，字段缺省保持 `None`（用于 PATCH 区分「清除」与「不修改」）。
fn deserialize_some_schedule_id<'de, D>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Uuid>::deserialize(deserializer).map(Some)
}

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
    pub version_id: Option<Uuid>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub tier_scheme: Option<Value>,
    #[serde(default)]
    pub schedule_id: Option<Uuid>,
    /// 仅用于拒绝旧的内嵌时段规则请求（非空即返回 400 invalid_request）。
    #[serde(default)]
    pub schedule: Option<Value>,
    pub items: Vec<ModelPriceItemInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelPriceRequest {
    /// 兼容前端价格抽屉：PATCH 可携带目标版本，存在时必须等于该价格所属版本（否则 400）。
    #[serde(default)]
    pub version_id: Option<Uuid>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub tier_scheme: Option<Value>,
    #[serde(default, deserialize_with = "deserialize_some_schedule_id")]
    pub schedule_id: Option<Option<Uuid>>,
    /// 仅用于拒绝旧的内嵌时段规则请求（非空即返回 400 invalid_request）。
    #[serde(default)]
    pub schedule: Option<Value>,
    #[serde(default)]
    pub items: Option<Vec<ModelPriceItemInput>>,
}

impl UpdateModelPriceRequest {
    pub fn has_fields(&self) -> bool {
        self.currency.is_some()
            || self.tier_scheme.is_some()
            || self.schedule_id.is_some()
            || self.schedule.is_some()
            || self.items.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListModelPricesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub alias_id: Option<String>,
    pub version_id: Option<String>,
}

#[derive(Serialize)]
pub struct ModelPriceListResponse {
    pub items: Vec<ModelPriceSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
