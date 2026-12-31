//! 快照校验与编译：DTO → 不可变 `CompiledSnapshot`（含 `mf_billing::CompiledPriceBook`）。

use super::dto::*;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::{DateTime, FixedOffset, NaiveDate};
use mf_billing::{
    compile_price_book, CompiledPriceBook, FxRate, FxSnapshot, HolidaySet, PriceBookConfig,
    PriceItemConfig, Rate,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug)]
pub struct RouteTarget {
    pub route_target_id: String,
    pub version_id: Option<String>,
    pub channel_id: String,
    pub upstream_model: String,
    pub protocols: Vec<String>,
    pub normalize_targets: BTreeMap<String, String>,
    pub priority: i32,
    pub weight: i32,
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
    pub label: String,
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
    pub cost_discount_bp: i32,
    pub status: String,
    pub auth_type: String,
    pub auth_header_name: String,
    pub auth_value_prefix: String,
    pub auth_query_name: String,
    pub extra_headers: Vec<(String, String)>,
    pub extra_query: Vec<(String, String)>,
    pub service_account_email: String,
    pub service_account_token_uri: String,
    pub service_account_scope: String,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateLimitRuleCfg {
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct TenantRateLimitCfg {
    /// 租户级规则（alias_id 为空），对所有未命中模型规则的请求生效。
    pub tenant: Option<RateLimitRuleCfg>,
    /// 租户+模型规则，key 为 alias_id。
    pub models: HashMap<String, RateLimitRuleCfg>,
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
    /// 模型支持的推理强度集合（ADR-008 §2.2.2；非空，默认全选）。
    pub reasoning_efforts: Vec<String>,
    pub entry_protocols: Vec<String>,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub discount_bp: i32,
    pub max_context_tokens: Option<i64>,
    pub max_output_tokens: Option<i64>,
    pub currency: String,
    /// 兼容旧逻辑/预留估算使用的 `openai_chat`（或 `default`）价格表。
    pub book: CompiledPriceBook,
    /// 按上游协议编译的价格表（`mappings_by_protocol` 各协议键；缺失回退 `openai_chat`/`default`）。
    pub books_by_protocol: HashMap<String, CompiledPriceBook>,
    pub routes: Vec<RouteTarget>,
    pub created_at: Option<i64>,
}

impl CompiledAlias {
    /// 对外可路由（active + 有生效路由目标）。
    pub fn is_listed(&self) -> bool {
        self.status == "active" && !self.routes.is_empty()
    }

    /// 模型是否声明支持该入口协议。
    pub fn supports_entry_protocol(&self, protocol: &str) -> bool {
        self.entry_protocols.iter().any(|entry| entry == protocol)
    }

    /// 按上游协议选择价格表；缺失时回退 `openai_chat` → `default` → 旧 `book`。
    pub fn book_for_protocol(&self, protocol: &str) -> &CompiledPriceBook {
        self.books_by_protocol
            .get(protocol)
            .or_else(|| self.books_by_protocol.get("openai_chat"))
            .or_else(|| self.books_by_protocol.get("default"))
            .unwrap_or(&self.book)
    }
}

#[derive(Clone, Debug)]
pub struct TenantDiscountCfg {
    pub id: String,
    pub tenant_id: String,
    pub alias_id: String,
    pub channel_id: Option<String>,
    pub channel_key_id: Option<String>,
    pub discount_bp: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformRateLimitCfg {
    pub enabled: bool,
    pub rpm_limit: i64,
    pub tpm_limit: i64,
}

impl Default for PlatformRateLimitCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            rpm_limit: 100,
            tpm_limit: 1_000_000,
        }
    }
}

impl PlatformRateLimitCfg {
    pub fn from_settings(settings: &Value) -> Self {
        let defaults = Self::default();
        let enabled = settings
            .get("platform_rate_limit_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(defaults.enabled);
        let rpm_limit = settings
            .get("platform_default_rpm_limit")
            .and_then(Value::as_i64)
            .filter(|value| (1..=1_000_000).contains(value))
            .unwrap_or(defaults.rpm_limit);
        let tpm_limit = settings
            .get("platform_default_tpm_limit")
            .and_then(Value::as_i64)
            .filter(|value| (1..=1_000_000_000).contains(value))
            .unwrap_or(defaults.tpm_limit);
        Self {
            enabled,
            rpm_limit,
            tpm_limit,
        }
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
    pub tenant_discounts: HashMap<String, Vec<TenantDiscountCfg>>,
    pub tenant_rate_limits: HashMap<String, TenantRateLimitCfg>,
    pub users: HashMap<String, UserCfg>,
    pub fx: FxSnapshot,
    pub holidays: HolidaySet,
    pub settings: Value,
    pub platform_rate_limit: PlatformRateLimitCfg,
}

fn compile_rate_limit_rule(
    field: &str,
    rpm_limit: Option<i64>,
    tpm_limit: Option<i64>,
) -> Result<RateLimitRuleCfg, String> {
    if rpm_limit.is_none() && tpm_limit.is_none() {
        return Err(format!("{field} must configure rpm_limit or tpm_limit"));
    }
    if let Some(value) = rpm_limit {
        if !(1..=1_000_000).contains(&value) {
            return Err(format!("{field}.rpm_limit must be within 1..=1000000"));
        }
    }
    if let Some(value) = tpm_limit {
        if !(1..=1_000_000_000).contains(&value) {
            return Err(format!("{field}.tpm_limit must be within 1..=1000000000"));
        }
    }
    Ok(RateLimitRuleCfg {
        rpm_limit,
        tpm_limit,
    })
}

fn compile_discount_bp(field: &str, raw: Option<i64>) -> Result<i32, String> {
    let value = raw.unwrap_or(10_000);
    if !(1..=100_000).contains(&value) {
        return Err(format!("{field} must be within 1..=100000"));
    }
    Ok(value as i32)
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

fn protocol_mappings(alias: &SnapshotAlias, protocol: &str) -> BTreeMap<String, Value> {
    // 按协议取映射；该协议缺失或为空时回退 openai_chat → default（仍为空则用 item.mapping）。
    let source = [protocol, "openai_chat", "default"]
        .into_iter()
        .filter_map(|key| alias.mappings_by_protocol.get(key))
        .filter_map(Value::as_object)
        .find(|map| !map.is_empty());
    let mut mappings = BTreeMap::new();
    if let Some(source) = source {
        for (item_code, value) in source {
            mappings.insert(item_code.clone(), value.clone());
        }
    }
    for item in &alias.items {
        if !mappings.contains_key(&item.item_code) {
            if let Some(mapping) = &item.mapping {
                if is_raw_mapping_config(mapping) {
                    mappings.insert(item.item_code.clone(), mapping.clone());
                }
            }
        }
    }
    mappings
}

/// `items[].mapping` 在新版快照中可能是后端编译后的 AST（含 `always_missing`/`terms` 等字段）；
/// 这种形状不能再交给 `compile_mapping` 二次编译，缺失项应按无映射处理。
fn is_raw_mapping_config(mapping: &Value) -> bool {
    if mapping.is_null() {
        return false;
    }
    if let Some(object) = mapping.as_object() {
        if object.is_empty() {
            return false;
        }
        if object.contains_key("always_missing") || object.contains_key("terms") {
            return false;
        }
    }
    true
}

fn compile_book_for_protocol(
    alias: &SnapshotAlias,
    protocol: &str,
    items: &[PriceItemConfig],
    currency: &str,
) -> Result<CompiledPriceBook, String> {
    compile_price_book(&PriceBookConfig {
        alias_id: if alias.alias_id.is_empty() {
            None
        } else {
            Some(alias.alias_id.clone())
        },
        alias_name: alias.name.clone(),
        currency: currency.to_owned(),
        tier_scheme: alias.tier_scheme.clone(),
        schedule: alias.schedule.clone(),
        items: items.to_vec(),
        mappings: protocol_mappings(alias, protocol),
        config_revision: None,
    })
    .map_err(|err| {
        format!(
            "alias {} price book ({protocol}) invalid: {err}",
            alias.name
        )
    })
}

fn compile_alias(alias: &SnapshotAlias) -> Result<CompiledAlias, String> {
    if alias.name.trim().is_empty() {
        return Err("alias name is empty".to_owned());
    }
    let mut items = Vec::with_capacity(alias.items.len());
    for item in &alias.items {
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
    let mut protocol_keys: std::collections::BTreeSet<String> =
        alias.mappings_by_protocol.keys().cloned().collect();
    protocol_keys.insert("openai_chat".to_owned());
    let mut books_by_protocol = HashMap::with_capacity(protocol_keys.len());
    for protocol in &protocol_keys {
        books_by_protocol.insert(
            protocol.clone(),
            compile_book_for_protocol(alias, protocol, &items, &currency)?,
        );
    }
    let book = books_by_protocol
        .get("openai_chat")
        .cloned()
        .ok_or_else(|| format!("alias {} price book (openai_chat) missing", alias.name))?;

    let routes = alias
        .routes
        .iter()
        .map(|route| RouteTarget {
            route_target_id: route.route_target_id.clone(),
            version_id: route.version_id.clone(),
            channel_id: route.channel_id.clone(),
            upstream_model: route.upstream_model.clone(),
            protocols: route.protocols.clone(),
            normalize_targets: route.normalize_targets.clone(),
            priority: route.priority.unwrap_or_else(default_priority),
            weight: route.weight.unwrap_or_else(default_weight),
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
        reasoning_efforts: if alias.reasoning_efforts.is_empty() {
            default_reasoning_efforts()
        } else {
            alias.reasoning_efforts.clone()
        },
        entry_protocols: alias.entry_protocols.clone(),
        input_modalities: if alias.input_modalities.is_empty() {
            default_modalities()
        } else {
            alias.input_modalities.clone()
        },
        output_modalities: if alias.output_modalities.is_empty() {
            default_modalities()
        } else {
            alias.output_modalities.clone()
        },
        discount_bp: compile_discount_bp("alias.discount_bp", alias.discount_bp)?,
        max_context_tokens: alias.max_context_tokens,
        max_output_tokens: alias.max_output_tokens,
        currency: book.currency.clone(),
        book,
        books_by_protocol,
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
    let mut alias_ids = std::collections::HashSet::new();
    for alias in &payload.aliases {
        let compiled = compile_alias(alias)?;
        let lower_name = compiled.name.to_ascii_lowercase();
        if aliases.contains_key(&lower_name) {
            return Err(format!("duplicate alias name: {}", compiled.name));
        }
        if !compiled.alias_id.trim().is_empty() && !alias_ids.insert(compiled.alias_id.clone()) {
            return Err(format!("duplicate alias id: {}", compiled.alias_id));
        }
        aliases.insert(lower_name, compiled);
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
                cost_discount_bp: compile_discount_bp(
                    "channel.cost_discount_bp",
                    channel.cost_discount_bp,
                )?,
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
                auth_value_prefix: if (channel.auth_type.is_empty()
                    || channel.auth_type == "service_account")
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
                service_account_email: channel.service_account_email.trim().to_owned(),
                service_account_token_uri: channel.service_account_token_uri.trim().to_owned(),
                service_account_scope: channel.service_account_scope.trim().to_owned(),
                keys: Vec::new(),
            },
        );
    }
    let mut channel_keys_by_channel: HashMap<String, Vec<ChannelKeyCfg>> = HashMap::new();
    for key in &payload.channel_keys {
        let compiled = ChannelKeyCfg {
            id: key.id.clone(),
            channel_id: key.channel_id.clone(),
            label: key.label.clone(),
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
        if keys_by_hash.insert(hash, cfg).is_some() {
            return Err(format!("duplicate virtual key_hash for key {}", key.id));
        }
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
            },
        );
    }
    let mut tenant_rate_limits: HashMap<String, TenantRateLimitCfg> = HashMap::new();
    for rule in &payload.tenant_rate_limits {
        if rule.tenant_id.trim().is_empty() {
            return Err("tenant rate limit missing tenant_id".to_owned());
        }
        if !tenants.contains_key(&rule.tenant_id) {
            return Err(format!(
                "tenant rate limit references unknown tenant {}",
                rule.tenant_id
            ));
        }
        let limits = compile_rate_limit_rule(
            &format!("tenant_rate_limit.{}", rule.id),
            rule.rpm_limit,
            rule.tpm_limit,
        )?;
        let entry = tenant_rate_limits
            .entry(rule.tenant_id.clone())
            .or_default();
        match rule.alias_id.as_deref() {
            Some(alias_id) if alias_id.trim().is_empty() => {
                return Err(format!("tenant rate limit {} has empty alias_id", rule.id));
            }
            Some(alias_id) => {
                if entry.models.insert(alias_id.to_owned(), limits).is_some() {
                    return Err(format!(
                        "duplicate tenant rate limit for tenant {} model {}",
                        rule.tenant_id, alias_id
                    ));
                }
            }
            None => {
                if entry.tenant.is_some() {
                    return Err(format!(
                        "duplicate tenant-level rate limit for tenant {}",
                        rule.tenant_id
                    ));
                }
                entry.tenant = Some(limits);
            }
        }
    }
    let mut tenant_discounts: HashMap<String, Vec<TenantDiscountCfg>> = HashMap::new();
    for discount in &payload.tenant_discounts {
        if discount.id.is_empty()
            || discount.tenant_id.is_empty()
            || discount.alias_id.is_empty()
            || discount
                .channel_key_id
                .as_deref()
                .is_some_and(|_| discount.channel_id.as_deref().is_none_or(str::is_empty))
        {
            return Err("tenant discount has invalid scope".to_owned());
        }
        let compiled = TenantDiscountCfg {
            id: discount.id.clone(),
            tenant_id: discount.tenant_id.clone(),
            alias_id: discount.alias_id.clone(),
            channel_id: discount.channel_id.clone(),
            channel_key_id: discount.channel_key_id.clone(),
            discount_bp: compile_discount_bp("tenant_discount.discount_bp", discount.discount_bp)?,
        };
        tenant_discounts
            .entry(discount.tenant_id.clone())
            .or_default()
            .push(compiled);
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
    let platform_rate_limit = PlatformRateLimitCfg::from_settings(&payload.settings);

    Ok(CompiledSnapshot {
        config_revision: payload.config_revision,
        fx_revision: payload.fx_revision,
        snapshot_hash: payload.snapshot_hash.clone(),
        aliases,
        channels,
        channel_keys_by_channel,
        keys_by_hash,
        tenants,
        tenant_discounts,
        tenant_rate_limits,
        users,
        fx,
        holidays,
        settings: payload.settings.clone(),
        platform_rate_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn alias_with_item_mapping(mapping: Value) -> SnapshotAlias {
        serde_json::from_value(json!({
            "name": "test-model",
            "mappings_by_protocol": {
                "openai_audio": {"text_input": "usage.prompt_tokens"}
            },
            "items": [{
                "item_code": "cache_read",
                "mapping": mapping
            }]
        }))
        .expect("deserialize alias fixture")
    }

    #[test]
    fn protocol_mappings_skips_compiled_ast_fallback() {
        let alias = alias_with_item_mapping(json!({
            "always_missing": false,
            "terms": [],
            "scale_num": 1,
            "scale_den": 1,
            "clamp_min": 0
        }));
        let mappings = protocol_mappings(&alias, "openai_audio");
        assert_eq!(mappings.len(), 1);
        assert!(!mappings.contains_key("cache_read"));
    }

    #[test]
    fn protocol_mappings_keeps_raw_config_fallback() {
        let alias = alias_with_item_mapping(json!({
            "optional": true,
            "sources": [{"paths": ["usage.prompt_tokens_details.cached_tokens"], "sign": 1}]
        }));
        let mappings = protocol_mappings(&alias, "openai_audio");
        assert_eq!(mappings.len(), 2);
        assert!(mappings.contains_key("cache_read"));
    }
}
