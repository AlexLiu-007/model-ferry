//! 快照 DTO（与 `mf-admin` `GET /internal/gateway/v1/snapshot` 响应 JSON 对齐的原始结构）。

use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::BTreeMap;

fn deserialize_string_map<'de, D>(deserializer: D) -> Result<BTreeMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    let mut map = BTreeMap::new();
    if let Value::Object(object) = value {
        for (key, entry) in object {
            if let Some(text) = entry.as_str() {
                map.insert(key, text.to_owned());
            }
        }
    }
    Ok(map)
}

pub(crate) fn default_active() -> String {
    "active".to_owned()
}
pub(crate) fn default_true() -> bool {
    true
}
pub(crate) fn default_openai_protocols() -> Vec<String> {
    vec!["openai_chat".to_owned()]
}
pub(crate) fn default_modalities() -> Vec<String> {
    vec!["text".to_owned()]
}
pub(crate) fn default_entry_protocols() -> Vec<String> {
    vec![
        "openai_chat".to_owned(),
        "openai_responses".to_owned(),
        "anthropic_messages".to_owned(),
        "gemini_generate_content".to_owned(),
    ]
}
/// 模型支持的推理强度集合（ADR-008 §2.2.2；旧快照缺字段时默认全选）。
pub(crate) fn default_reasoning_efforts() -> Vec<String> {
    ["low", "medium", "high", "xhigh", "max"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}
pub(crate) fn default_priority() -> i32 {
    100
}
pub(crate) fn default_weight() -> i32 {
    1
}
pub(crate) fn default_per_units() -> i64 {
    1_000_000
}
pub(crate) fn default_cost_mode() -> String {
    "computed".to_owned()
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotPayload {
    #[serde(default)]
    pub schema_version: i64,
    #[serde(default)]
    pub config_revision: i64,
    #[serde(default)]
    pub fx_revision: i64,
    #[serde(default)]
    pub snapshot_hash: String,
    #[serde(default)]
    pub aliases: Vec<SnapshotAlias>,
    #[serde(default)]
    pub providers: Vec<SnapshotProvider>,
    #[serde(default)]
    pub channels: Vec<SnapshotChannel>,
    #[serde(default)]
    pub channel_keys: Vec<SnapshotChannelKey>,
    #[serde(default)]
    pub virtual_keys: Vec<SnapshotVirtualKey>,
    #[serde(default)]
    pub tenants: Vec<SnapshotTenant>,
    #[serde(default)]
    pub tenant_discounts: Vec<SnapshotTenantDiscount>,
    #[serde(default)]
    pub tenant_rate_limits: Vec<SnapshotTenantRateLimit>,
    #[serde(default)]
    pub users: Vec<SnapshotUser>,
    #[serde(default)]
    pub fx: BTreeMap<String, SnapshotFxRate>,
    #[serde(default)]
    pub holidays: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub billing_items: Vec<Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SnapshotAlias {
    #[serde(default, alias = "id")]
    pub alias_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub owned_by: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_active")]
    pub status: String,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_code: String,
    #[serde(default)]
    pub provider_name: String,
    #[serde(default)]
    pub active_version_id: Option<String>,
    #[serde(default)]
    pub active_version: String,
    #[serde(default = "default_true")]
    pub thinking_enabled: bool,
    #[serde(default)]
    pub reasoning_effort: String,
    #[serde(default = "default_reasoning_efforts")]
    pub reasoning_efforts: Vec<String>,
    #[serde(default = "default_entry_protocols")]
    pub entry_protocols: Vec<String>,
    #[serde(default = "default_modalities")]
    pub input_modalities: Vec<String>,
    #[serde(default = "default_modalities")]
    pub output_modalities: Vec<String>,
    #[serde(default)]
    pub discount_bp: Option<i64>,
    #[serde(default)]
    pub max_context_tokens: Option<i64>,
    #[serde(default)]
    pub max_output_tokens: Option<i64>,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub tier_scheme: Value,
    #[serde(default)]
    pub schedule: Value,
    #[serde(default)]
    pub items: Vec<SnapshotPriceItem>,
    #[serde(default)]
    pub routes: Vec<SnapshotRouteTarget>,
    #[serde(default)]
    pub mappings_by_protocol: BTreeMap<String, Value>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotPriceItem {
    #[serde(default)]
    pub item_code: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub per_units: i64,
    #[serde(default)]
    pub prices: BTreeMap<String, i64>,
    #[serde(default)]
    pub cost_prices: BTreeMap<String, i64>,
    #[serde(default)]
    pub cost_mode: String,
    #[serde(default)]
    pub cost_mapping: Option<Value>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub mapping: Option<Value>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotRouteTarget {
    #[serde(default, alias = "id")]
    pub route_target_id: String,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub upstream_model: String,
    #[serde(default)]
    pub protocols: Vec<String>,
    #[serde(default)]
    pub normalize_targets: BTreeMap<String, String>,
    #[serde(default)]
    pub priority: Option<i32>,
    #[serde(default)]
    pub weight: Option<i32>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotProvider {
    #[serde(default, alias = "provider_id")]
    pub id: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotChannel {
    #[serde(default, alias = "channel_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default, deserialize_with = "deserialize_string_map")]
    pub protocol_base_urls: BTreeMap<String, String>,
    #[serde(default)]
    pub weight: Option<i32>,
    #[serde(default)]
    pub cost_discount_bp: Option<i64>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub auth_type: String,
    #[serde(default)]
    pub auth_header_name: String,
    #[serde(default)]
    pub auth_value_prefix: String,
    #[serde(default)]
    pub auth_query_name: String,
    #[serde(default)]
    pub extra_headers: Vec<SnapshotAuthPair>,
    #[serde(default)]
    pub extra_query: Vec<SnapshotAuthPair>,
    #[serde(default)]
    pub service_account_email: String,
    #[serde(default)]
    pub service_account_token_uri: String,
    #[serde(default)]
    pub service_account_scope: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotAuthPair {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotChannelKey {
    #[serde(default, alias = "key_id")]
    pub id: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub secret_ciphertext: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub weight: Option<i32>,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotVirtualKey {
    #[serde(default, alias = "key_id")]
    pub id: String,
    #[serde(default)]
    pub tenant_id: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub assigned_user_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub key_hash: String,
    #[serde(default)]
    pub key_prefix: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub approval_status: String,
    #[serde(default)]
    pub allowed_models: Vec<String>,
    #[serde(default)]
    pub rpm_limit: Option<i64>,
    #[serde(default)]
    pub tpm_limit: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotTenant {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotTenantRateLimit {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tenant_id: String,
    #[serde(default)]
    pub alias_id: Option<String>,
    #[serde(default)]
    pub rpm_limit: Option<i64>,
    #[serde(default)]
    pub tpm_limit: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotTenantDiscount {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tenant_id: String,
    #[serde(default)]
    pub alias_id: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub channel_key_id: Option<String>,
    #[serde(default)]
    pub discount_bp: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotUser {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct SnapshotFxRate {
    #[serde(default)]
    pub base_currency: String,
    #[serde(default)]
    pub quote_currency: String,
    #[serde(default)]
    pub market_rate: Value,
    #[serde(default)]
    pub markup_bp: i32,
    #[serde(default)]
    pub effective_rate: Option<Value>,
    #[serde(default)]
    pub rate_id: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub fetched_at: Option<String>,
}
