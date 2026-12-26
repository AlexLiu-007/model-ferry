//! 配置快照反序列化、校验与编译（请求路径只读内存编译结果）。

use crate::config::GatewayConfig;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::{DateTime, FixedOffset, NaiveDate};
use mf_billing::{
    compile_price_book, CompiledPriceBook, FxRate, FxSnapshot, HolidaySet, PriceBookConfig,
    PriceItemConfig, Rate,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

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
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

fn default_active() -> String {
    "active".to_owned()
}
fn default_true() -> bool {
    true
}
fn default_openai_protocols() -> Vec<String> {
    vec!["openai_chat".to_owned()]
}
fn default_priority() -> i32 {
    100
}
fn default_weight() -> i32 {
    1
}
fn default_per_units() -> i64 {
    1_000_000
}
fn default_cost_mode() -> String {
    "computed".to_owned()
}
fn default_transform() -> String {
    "passthrough".to_owned()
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
    pub users: Vec<SnapshotUser>,
    #[serde(default)]
    pub groups: BTreeMap<String, i64>,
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
    pub priority: Option<i32>,
    #[serde(default)]
    pub weight: Option<i32>,
    #[serde(default)]
    pub transform: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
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
    #[serde(default)]
    pub group_id: Option<String>,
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

#[derive(Clone, Debug)]
pub struct RouteTarget {
    pub route_target_id: String,
    pub version_id: Option<String>,
    pub channel_id: String,
    pub upstream_model: String,
    pub protocols: Vec<String>,
    pub priority: i32,
    pub weight: i32,
    pub transform: String,
    pub capabilities: Vec<String>,
}

impl RouteTarget {
    pub fn effective_protocols(&self) -> Vec<String> {
        if self.protocols.is_empty() {
            default_openai_protocols()
        } else {
            self.protocols.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChannelKeyCfg {
    pub id: String,
    pub channel_id: String,
    pub secret_ciphertext: String,
    pub status: String,
    pub weight: i32,
    pub expires_at: Option<DateTime<FixedOffset>>,
}

impl ChannelKeyCfg {
    pub fn is_usable(&self, now: DateTime<FixedOffset>) -> bool {
        self.status == "active"
            && self.weight > 0
            && self.expires_at.map(|exp| exp > now).unwrap_or(true)
    }
}

#[derive(Clone, Debug)]
pub struct ChannelCfg {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub protocol_base_urls: BTreeMap<String, String>,
    pub status: String,
    pub auth_type: String,
    pub auth_header_name: String,
    pub auth_value_prefix: String,
    pub auth_query_name: String,
    pub extra_headers: Vec<(String, String)>,
    pub extra_query: Vec<(String, String)>,
    pub keys: Vec<ChannelKeyCfg>,
}

impl ChannelCfg {
    pub fn is_active(&self) -> bool {
        self.status == "active"
    }

    pub fn effective_base_url(&self, protocol: &str) -> String {
        self.protocol_base_urls
            .get(protocol)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| self.base_url.trim().to_owned())
    }
}

#[derive(Clone, Debug)]
pub struct VirtualKeyCfg {
    pub id: String,
    pub tenant_id: String,
    pub created_by: String,
    pub assigned_user_id: Option<String>,
    pub name: String,
    pub key_hash: [u8; 32],
    pub key_prefix: String,
    pub status: String,
    pub approval_status: String,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub expires_at: Option<DateTime<FixedOffset>>,
}

#[derive(Clone, Debug, Default)]
pub struct TenantCfg {
    pub status: String,
    pub group_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct UserCfg {
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct CompiledAlias {
    pub alias_id: String,
    pub name: String,
    pub owned_by: String,
    pub description: String,
    pub status: String,
    pub provider_id: Option<String>,
    pub provider_code: String,
    pub provider_name: String,
    pub active_version_id: Option<String>,
    pub active_version: String,
    pub thinking_enabled: bool,
    pub reasoning_effort: String,
    pub currency: String,
    pub book: CompiledPriceBook,
    pub routes: Vec<RouteTarget>,
    pub created_at: Option<i64>,
}

impl CompiledAlias {
    /// 对外可路由（active + 有生效路由目标）。
    pub fn is_listed(&self) -> bool {
        self.status == "active" && !self.routes.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct CompiledSnapshot {
    pub config_revision: i64,
    pub fx_revision: i64,
    pub snapshot_hash: String,
    pub aliases: HashMap<String, CompiledAlias>,
    pub channels: HashMap<String, ChannelCfg>,
    pub channel_keys_by_channel: HashMap<String, Vec<ChannelKeyCfg>>,
    pub keys_by_hash: HashMap<[u8; 32], VirtualKeyCfg>,
    pub tenants: HashMap<String, TenantCfg>,
    pub users: HashMap<String, UserCfg>,
    pub groups: HashMap<String, i64>,
    pub fx: FxSnapshot,
    pub holidays: HolidaySet,
    pub settings: Value,
}

fn parse_optional_timestamp(
    field: &str,
    raw: &Option<String>,
) -> Result<Option<DateTime<FixedOffset>>, String> {
    match raw {
        None => Ok(None),
        Some(text) if text.trim().is_empty() => Ok(None),
        Some(text) => DateTime::parse_from_rfc3339(text.trim())
            .map(Some)
            .map_err(|_| format!("invalid {field} timestamp: {text}")),
    }
}

fn decode_key_hash(raw: &str) -> Result<[u8; 32], String> {
    let raw = raw.trim();
    if raw.len() == 64 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut key = [0u8; 32];
        for (index, chunk) in raw.as_bytes().chunks(2).enumerate() {
            let text = std::str::from_utf8(chunk).map_err(|_| "invalid key_hash hex")?;
            key[index] = u8::from_str_radix(text, 16).map_err(|_| "invalid key_hash hex")?;
        }
        return Ok(key);
    }
    let decoded = STANDARD
        .decode(raw)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(raw))
        .map_err(|_| "invalid key_hash encoding".to_owned())?;
    <[u8; 32]>::try_from(decoded.as_slice()).map_err(|_| "key_hash must be 32 bytes".to_owned())
}

fn compile_alias(alias: &SnapshotAlias) -> Result<CompiledAlias, String> {
    if alias.name.trim().is_empty() {
        return Err("alias name is empty".to_owned());
    }
    let protocol_mappings = alias
        .mappings_by_protocol
        .get("openai_chat")
        .and_then(Value::as_object)
        .cloned()
        .or_else(|| {
            alias
                .mappings_by_protocol
                .get("default")
                .and_then(Value::as_object)
                .cloned()
        })
        .unwrap_or_default();
    let mut mappings: BTreeMap<String, Value> = BTreeMap::new();
    for (item_code, value) in &protocol_mappings {
        mappings.insert(item_code.clone(), value.clone());
    }
    let mut items = Vec::with_capacity(alias.items.len());
    for item in &alias.items {
        if !mappings.contains_key(&item.item_code) {
            if let Some(mapping) = &item.mapping {
                if !mapping.is_null() {
                    mappings.insert(item.item_code.clone(), mapping.clone());
                }
            }
        }
        let cost_mapping = item.cost_mapping.clone().filter(|value| {
            !(value.is_null() || value.as_object().is_some_and(|obj| obj.is_empty()))
        });
        items.push(PriceItemConfig {
            item_code: item.item_code.clone(),
            unit: item.unit.clone(),
            category: item.category.clone(),
            per_units: if item.per_units == 0 {
                default_per_units()
            } else {
                item.per_units
            },
            prices: item.prices.clone(),
            cost_prices: item.cost_prices.clone(),
            cost_mode: if item.cost_mode.is_empty() {
                default_cost_mode()
            } else {
                item.cost_mode.clone()
            },
            cost_mapping,
            status: if item.status.is_empty() {
                "active".to_owned()
            } else {
                item.status.clone()
            },
        });
    }
    let currency = if alias.currency.is_empty() {
        "USD".to_owned()
    } else {
        alias.currency.clone()
    };
    let book = compile_price_book(&PriceBookConfig {
        alias_id: if alias.alias_id.is_empty() {
            None
        } else {
            Some(alias.alias_id.clone())
        },
        alias_name: alias.name.clone(),
        currency,
        tier_scheme: alias.tier_scheme.clone(),
        schedule: alias.schedule.clone(),
        items,
        mappings,
        config_revision: None,
    })
    .map_err(|err| format!("alias {} price book invalid: {err}", alias.name))?;

    let routes = alias
        .routes
        .iter()
        .map(|route| RouteTarget {
            route_target_id: route.route_target_id.clone(),
            version_id: route.version_id.clone(),
            channel_id: route.channel_id.clone(),
            upstream_model: route.upstream_model.clone(),
            protocols: route.protocols.clone(),
            priority: route.priority.unwrap_or_else(default_priority),
            weight: route.weight.unwrap_or_else(default_weight),
            transform: if route.transform.is_empty() {
                default_transform()
            } else {
                route.transform.clone()
            },
            capabilities: route.capabilities.clone(),
        })
        .collect();

    Ok(CompiledAlias {
        alias_id: alias.alias_id.clone(),
        name: alias.name.clone(),
        owned_by: alias.owned_by.clone(),
        description: alias.description.clone(),
        status: alias.status.clone(),
        provider_id: alias.provider_id.clone(),
        provider_code: alias.provider_code.clone(),
        provider_name: alias.provider_name.clone(),
        active_version_id: alias.active_version_id.clone(),
        active_version: alias.active_version.clone(),
        thinking_enabled: alias.thinking_enabled,
        reasoning_effort: alias.reasoning_effort.clone(),
        currency: book.currency.clone(),
        book,
        routes,
        created_at: alias
            .created_at
            .as_deref()
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
            .map(|dt| dt.timestamp()),
    })
}

pub fn compile_snapshot(payload: &SnapshotPayload) -> Result<CompiledSnapshot, String> {
    if payload.schema_version != 0 && payload.schema_version != 1 {
        return Err(format!(
            "unsupported snapshot schema_version {}",
            payload.schema_version
        ));
    }
    if payload.aliases.is_empty() && payload.virtual_keys.is_empty() && payload.channels.is_empty()
    {
        return Err("snapshot contains no aliases/channels/virtual_keys".to_owned());
    }
    let mut aliases = HashMap::new();
    for alias in &payload.aliases {
        let compiled = compile_alias(alias)?;
        aliases.insert(compiled.name.to_ascii_lowercase(), compiled);
    }

    let mut channels: HashMap<String, ChannelCfg> = HashMap::new();
    for channel in &payload.channels {
        channels.insert(
            channel.id.clone(),
            ChannelCfg {
                id: channel.id.clone(),
                name: channel.name.clone(),
                base_url: channel.base_url.clone(),
                protocol_base_urls: channel.protocol_base_urls.clone(),
                status: if channel.status.is_empty() {
                    "active".to_owned()
                } else {
                    channel.status.clone()
                },
                auth_type: if channel.auth_type.is_empty() {
                    "bearer".to_owned()
                } else {
                    channel.auth_type.clone()
                },
                auth_header_name: if channel.auth_header_name.is_empty() {
                    "Authorization".to_owned()
                } else {
                    channel.auth_header_name.clone()
                },
                auth_value_prefix: if channel.auth_type.is_empty()
                    && channel.auth_value_prefix.is_empty()
                {
                    "Bearer ".to_owned()
                } else {
                    channel.auth_value_prefix.clone()
                },
                auth_query_name: channel.auth_query_name.clone(),
                extra_headers: channel
                    .extra_headers
                    .iter()
                    .filter(|pair| !pair.name.is_empty())
                    .map(|pair| (pair.name.clone(), pair.value.clone()))
                    .collect(),
                extra_query: channel
                    .extra_query
                    .iter()
                    .filter(|pair| !pair.name.is_empty())
                    .map(|pair| (pair.name.clone(), pair.value.clone()))
                    .collect(),
                keys: Vec::new(),
            },
        );
    }
    let mut channel_keys_by_channel: HashMap<String, Vec<ChannelKeyCfg>> = HashMap::new();
    for key in &payload.channel_keys {
        let compiled = ChannelKeyCfg {
            id: key.id.clone(),
            channel_id: key.channel_id.clone(),
            secret_ciphertext: key.secret_ciphertext.clone(),
            status: if key.status.is_empty() {
                "active".to_owned()
            } else {
                key.status.clone()
            },
            weight: key.weight.unwrap_or_else(default_weight),
            expires_at: parse_optional_timestamp("channel_key.expires_at", &key.expires_at)?,
        };
        channel_keys_by_channel
            .entry(key.channel_id.clone())
            .or_default()
            .push(compiled);
    }
    for (channel_id, keys) in &channel_keys_by_channel {
        if let Some(channel) = channels.get_mut(channel_id) {
            channel.keys = keys.clone();
        }
    }

    let mut keys_by_hash = HashMap::new();
    for key in &payload.virtual_keys {
        let hash = decode_key_hash(&key.key_hash)
            .map_err(|err| format!("virtual key {} invalid key_hash: {err}", key.id))?;
        let cfg = VirtualKeyCfg {
            id: key.id.clone(),
            tenant_id: key.tenant_id.clone(),
            created_by: key.created_by.clone(),
            assigned_user_id: key.assigned_user_id.clone(),
            name: key.name.clone(),
            key_hash: hash,
            key_prefix: key.key_prefix.clone(),
            status: if key.status.is_empty() {
                "active".to_owned()
            } else {
                key.status.clone()
            },
            approval_status: if key.approval_status.is_empty() {
                "approved".to_owned()
            } else {
                key.approval_status.clone()
            },
            allowed_models: key.allowed_models.clone(),
            rpm_limit: key.rpm_limit,
            tpm_limit: key.tpm_limit,
            expires_at: parse_optional_timestamp("virtual_key.expires_at", &key.expires_at)?,
        };
        keys_by_hash.insert(hash, cfg);
    }

    let mut tenants = HashMap::new();
    for tenant in &payload.tenants {
        tenants.insert(
            tenant.id.clone(),
            TenantCfg {
                status: if tenant.status.is_empty() {
                    "active".to_owned()
                } else {
                    tenant.status.clone()
                },
                group_id: tenant.group_id.clone(),
            },
        );
    }
    let mut users = HashMap::new();
    for user in &payload.users {
        users.insert(
            user.id.clone(),
            UserCfg {
                status: if user.status.is_empty() {
                    "active".to_owned()
                } else {
                    user.status.clone()
                },
            },
        );
    }
    let groups: HashMap<String, i64> = payload
        .groups
        .iter()
        .map(|(id, bp)| (id.clone(), *bp))
        .collect();

    let mut fx = FxSnapshot::empty();
    fx.revision = Some(payload.fx_revision);
    for (currency, rate) in &payload.fx {
        let market = Rate::parse_json(&rate.market_rate)
            .map_err(|err| format!("fx {currency} market_rate invalid: {err}"))?;
        let mut compiled = FxRate::new(market, rate.markup_bp)
            .map_err(|err| format!("fx {currency} invalid: {err}"))?;
        if let Some(effective) = &rate.effective_rate {
            if !effective.is_null() {
                let parsed = Rate::parse_json(effective)
                    .map_err(|err| format!("fx {currency} effective_rate invalid: {err}"))?;
                compiled.effective_rate = parsed;
            }
        }
        let fetched_at = parse_optional_timestamp("fx.fetched_at", &rate.fetched_at)?;
        fx.insert(
            currency.clone(),
            compiled.with_metadata(rate.rate_id.clone(), rate.source.clone(), fetched_at),
        );
    }

    let mut dates = Vec::new();
    for values in payload.holidays.values() {
        for raw in values {
            if let Ok(date) = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
                dates.push(date);
            }
        }
    }
    let holidays = HolidaySet::from_dates(dates);

    Ok(CompiledSnapshot {
        config_revision: payload.config_revision,
        fx_revision: payload.fx_revision,
        snapshot_hash: payload.snapshot_hash.clone(),
        aliases,
        channels,
        channel_keys_by_channel,
        keys_by_hash,
        tenants,
        users,
        groups,
        fx,
        holidays,
        settings: payload.settings.clone(),
    })
}

#[derive(Debug)]
pub enum SnapshotFetchError {
    Http(String),
    Status(u16),
    Decode(String),
    Compile(String),
}

impl std::fmt::Display for SnapshotFetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnapshotFetchError::Http(err) => write!(f, "snapshot http error: {err}"),
            SnapshotFetchError::Status(status) => write!(f, "snapshot endpoint status {status}"),
            SnapshotFetchError::Decode(err) => write!(f, "snapshot decode error: {err}"),
            SnapshotFetchError::Compile(err) => write!(f, "snapshot compile error: {err}"),
        }
    }
}

/// 拉取快照；304 或 `{not_modified:true}` 返回 `Ok(None)`。
pub async fn fetch_snapshot(
    client: &reqwest::Client,
    config: &GatewayConfig,
    since_revision: Option<i64>,
    since_fx_revision: Option<i64>,
) -> Result<Option<CompiledSnapshot>, SnapshotFetchError> {
    let base = config.internal_url.as_deref().ok_or_else(|| {
        SnapshotFetchError::Http("GATEWAY_INTERNAL_URL is not configured".to_owned())
    })?;
    let token = config.internal_token.as_deref().ok_or_else(|| {
        SnapshotFetchError::Http("GATEWAY_INTERNAL_TOKEN is not configured".to_owned())
    })?;
    let mut url = format!(
        "{}/internal/gateway/v1/snapshot",
        base.trim_end_matches('/')
    );
    let mut query = Vec::new();
    if let Some(revision) = since_revision {
        query.push(format!("since_revision={revision}"));
    }
    if let Some(revision) = since_fx_revision {
        query.push(format!("since_fx_revision={revision}"));
    }
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query.join("&"));
    }
    let response = client
        .get(&url)
        .header("X-Gateway-Token", token)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|err| SnapshotFetchError::Http(err.to_string()))?;
    let status = response.status();
    if status.as_u16() == 304 {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(SnapshotFetchError::Status(status.as_u16()));
    }
    let body = response
        .bytes()
        .await
        .map_err(|err| SnapshotFetchError::Http(err.to_string()))?;
    let value: Value =
        serde_json::from_slice(&body).map_err(|err| SnapshotFetchError::Decode(err.to_string()))?;
    if value
        .get("not_modified")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let payload: SnapshotPayload =
        serde_json::from_value(value).map_err(|err| SnapshotFetchError::Decode(err.to_string()))?;
    let compiled = compile_snapshot(&payload).map_err(SnapshotFetchError::Compile)?;
    Ok(Some(compiled))
}

#[derive(Clone, Debug, Serialize)]
pub struct HeartbeatBody {
    pub node_id: String,
    pub config_revision: i64,
    pub fx_revision: i64,
    pub started_at: String,
}

pub async fn send_heartbeat(
    client: &reqwest::Client,
    config: &GatewayConfig,
    body: &HeartbeatBody,
) -> Result<(), String> {
    let Some(base) = config.internal_url.as_deref() else {
        return Ok(());
    };
    let Some(token) = config.internal_token.as_deref() else {
        return Ok(());
    };
    let url = format!(
        "{}/internal/gateway/v1/nodes/heartbeat",
        base.trim_end_matches('/')
    );
    let response = client
        .post(&url)
        .header("X-Gateway-Token", token)
        .timeout(Duration::from_secs(5))
        .json(body)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("heartbeat status {}", response.status()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn admin_shaped_snapshot() -> Value {
        json!({
            "schema_version": 1,
            "config_revision": 5,
            "fx_revision": 1700000000i64,
            "aliases": [{
                "alias_id": "11111111-1111-1111-1111-111111111111",
                "name": "deepseek-chat",
                "owned_by": "DeepSeek",
                "description": "desc",
                "status": "active",
                "provider_id": "22222222-2222-2222-2222-222222222222",
                "provider_code": "deepseek",
                "provider_name": "DeepSeek",
                "active_version_id": "33333333-3333-3333-3333-333333333333",
                "active_version": "v1",
                "thinking_enabled": true,
                "reasoning_efforts": ["low", "high"],
                "reasoning_effort": "high",
                "input_modalities": ["text"],
                "output_modalities": ["text"],
                "supports_structured_output": false,
                "supports_tools": true,
                "max_context_tokens": 128000,
                "max_output_tokens": 8192,
                "currency": "USD",
                "tier_scheme": {"levels": []},
                "schedule": {},
                "items": [{
                    "item_code": "text_input",
                    "unit": "token",
                    "category": "input",
                    "per_units": 1000000,
                    "prices": {"default": 1000000},
                    "cost_prices": {"default": 500000},
                    "cost_mode": "computed",
                    "cost_mapping": {},
                    "status": "active",
                    "mapping": {
                        "terms": [{"path": ["usage", "prompt_tokens"], "sign": 1}],
                        "scale_num": 1,
                        "scale_den": 1,
                        "clamp_min": 0,
                        "always_missing": false
                    }
                }],
                "routes": [{
                    "route_target_id": "44444444-4444-4444-4444-444444444444",
                    "version_id": "33333333-3333-3333-3333-333333333333",
                    "channel_id": "55555555-5555-5555-5555-555555555555",
                    "upstream_model": "deepseek-chat",
                    "protocols": ["openai_chat"],
                    "priority": 10,
                    "weight": 1,
                    "transform": "passthrough",
                    "capabilities": []
                }],
                "mappings_by_protocol": {
                    "openai_chat": {
                        "text_input": {
                            "sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]
                        }
                    },
                    "anthropic_messages": {}
                }
            }],
            "providers": [{"id": "22222222-2222-2222-2222-222222222222", "code": "deepseek", "name": "DeepSeek", "status": "active"}],
            "channels": [{
                "id": "55555555-5555-5555-5555-555555555555",
                "name": "chan",
                "base_url": "https://api.deepseek.com",
                "protocol_base_urls": {"openai_chat": "https://api.deepseek.com"},
                "weight": 1,
                "status": "active",
                "auth_type": "bearer",
                "auth_header_name": "Authorization",
                "auth_value_prefix": "Bearer ",
                "extra_headers": [{"name": "x-extra", "value": "1"}]
            }],
            "channel_keys": [{
                "id": "66666666-6666-6666-6666-666666666666",
                "channel_id": "55555555-5555-5555-5555-555555555555",
                "label": "primary",
                "secret_ciphertext": "v1:abc",
                "secret_last4": "1234",
                "status": "active",
                "weight": 1,
                "expires_at": null
            }],
            "virtual_keys": [{
                "id": "77777777-7777-7777-7777-777777777777",
                "tenant_id": "88888888-8888-8888-8888-888888888888",
                "created_by": "99999999-9999-9999-9999-999999999999",
                "assigned_user_id": null,
                "name": "k",
                "key_hash": "0000000000000000000000000000000000000000000000000000000000000000",
                "key_prefix": "sk-mf-abcdef",
                "prefix": "sk-mf-abcdef",
                "status": "active",
                "approval_status": "approved",
                "allowed_models": ["deepseek-chat"],
                "rpm_limit": 10,
                "tpm_limit": null,
                "expires_at": null
            }],
            "tenants": [{"id": "88888888-8888-8888-8888-888888888888", "status": "active", "group_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"}],
            "users": [{"id": "99999999-9999-9999-9999-999999999999", "tenant_id": "88888888-8888-8888-8888-888888888888", "status": "active"}],
            "billing_items": [{"id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "code": "text_input", "name": "Text", "unit": "token", "category": "input", "description": "", "status": "active"}],
            "fx": {
                "USD": {
                    "base_currency": "USD",
                    "quote_currency": "CNY",
                    "market_rate": "7.0000000000",
                    "markup_bp": 200,
                    "effective_rate": "7.1400000000",
                    "rate_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "source": "provider",
                    "fetched_at": "2026-12-27T10:00:00.123456789Z"
                }
            },
            "holidays": {"calendar": ["2026-01-01"]},
            "groups": {"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa": 12000},
            "settings": {"fx_markup": {"default_bp": 200}},
            "snapshot_hash": "deadbeef"
        })
    }

    #[test]
    fn compiles_admin_shaped_snapshot() {
        let value = admin_shaped_snapshot();
        let payload: SnapshotPayload =
            serde_json::from_value(value).expect("deserialize admin shape");
        let snapshot = compile_snapshot(&payload).expect("compile");
        assert_eq!(snapshot.config_revision, 5);
        assert_eq!(snapshot.fx_revision, 1_700_000_000);
        assert_eq!(snapshot.snapshot_hash, "deadbeef");
        let alias = snapshot.aliases.get("deepseek-chat").expect("alias");
        assert!(alias.is_listed());
        assert_eq!(alias.provider_code, "deepseek");
        assert_eq!(alias.book.items.len(), 1);
        assert_eq!(alias.routes.len(), 1);
        let channel = snapshot
            .channels
            .get("55555555-5555-5555-5555-555555555555")
            .expect("channel");
        assert_eq!(
            channel.effective_base_url("openai_chat"),
            "https://api.deepseek.com"
        );
        assert_eq!(
            channel.extra_headers,
            vec![("x-extra".to_owned(), "1".to_owned())]
        );
        assert_eq!(channel.keys.len(), 1);
        assert_eq!(snapshot.keys_by_hash.len(), 1);
        assert_eq!(snapshot.tenants.len(), 1);
        assert_eq!(
            snapshot.groups.get("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"),
            Some(&12000)
        );
        let fx_rate = snapshot.fx.get("USD").expect("fx");
        assert_eq!(fx_rate.effective_rate.format_decimal(), "7.1400000000");
        assert!(snapshot
            .holidays
            .contains(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()));
    }

    #[test]
    fn rejects_invalid_snapshot_alias_price_book() {
        let mut value = admin_shaped_snapshot();
        value["aliases"][0]["currency"] = json!("usd");
        let payload: SnapshotPayload = serde_json::from_value(value).expect("deserialize");
        assert!(compile_snapshot(&payload).is_err());
        assert!(serde_json::from_value::<SnapshotPayload>(json!({"schema_version": 2})).is_ok());
    }
}
