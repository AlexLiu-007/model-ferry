use crate::modules::billing_schedules::repository::BillingSchedule;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// PATCH 中显式传入 `null` 也保留为 `Some(Value::Null)`，交给校验返回 400。
fn deserialize_present_value<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBillingScheduleRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub holiday_calendar: Option<String>,
    pub rules: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBillingScheduleRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub holiday_calendar: Option<String>,
    #[serde(default, deserialize_with = "deserialize_present_value")]
    pub rules: Option<Value>,
}

impl UpdateBillingScheduleRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.description.is_some()
            || self.timezone.is_some()
            || self.holiday_calendar.is_some()
            || self.rules.is_some()
    }
}

#[derive(Serialize)]
pub struct BillingScheduleListResponse {
    pub items: Vec<BillingSchedule>,
}
