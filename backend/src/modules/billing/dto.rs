use chrono::{DateTime, FixedOffset};
use mf_billing::Charge;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxOverride {
    pub currency: String,
    pub market_rate: Value,
    #[serde(default)]
    pub markup_bp: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillingPreviewRequest {
    pub alias_id: Uuid,
    #[serde(default)]
    pub version_id: Option<Uuid>,
    pub usage: Value,
    #[serde(default)]
    pub request: Option<Value>,
    #[serde(default)]
    pub response: Option<Value>,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub requested_at: Option<DateTime<FixedOffset>>,
    #[serde(default)]
    pub group_id: Option<Uuid>,
    #[serde(default)]
    pub fx_override: Option<FxOverride>,
}

#[derive(Debug, Serialize)]
pub struct BillingPreviewResponse {
    pub protocol: String,
    pub version_id: Uuid,
    pub version: String,
    pub charge: Charge,
    pub level_key: String,
    pub schedule_rule_key: Option<String>,
    pub mapping_misses: Vec<String>,
    pub warnings: Vec<String>,
}
