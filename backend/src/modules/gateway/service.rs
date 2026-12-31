use crate::modules::channels::auth::AuthConfig;
use crate::modules::common::DomainError;
use crate::modules::gateway::dto::{
    SnapshotAlias, SnapshotAliasItem, SnapshotAliasRoute, SnapshotBillingItem, SnapshotBody,
    SnapshotChannel, SnapshotChannelKey, SnapshotFxRate, SnapshotHolidays, SnapshotProvider,
    SnapshotTenant, SnapshotTenantDiscount, SnapshotTenantRateLimit, SnapshotUser,
    SnapshotVirtualKey, SNAPSHOT_SCHEMA_VERSION,
};
use crate::modules::gateway::repository::{self, PriceItemRow};
use crate::modules::protocols::{mapping_protocol_code, STANDARD_MAPPING_PROTOCOLS};
use crate::modules::settings::dto as settings_dto;
use crate::state::AppState;
use mf_billing::{
    compile_mapping, compile_price_book, CompiledExpr, PriceBookConfig, PriceItemConfig,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

const GATEWAY_SETTING_KEYS: [&str; 8] = [
    settings_dto::KEY_FX_MARKUP,
    settings_dto::KEY_FX_PROVIDER_URL,
    settings_dto::KEY_FX_REFRESH_SECONDS,
    settings_dto::KEY_FX_STALE_SECONDS,
    settings_dto::KEY_FX_MANUAL_RATES,
    settings_dto::KEY_PLATFORM_RATE_LIMIT_ENABLED,
    settings_dto::KEY_PLATFORM_DEFAULT_RPM_LIMIT,
    settings_dto::KEY_PLATFORM_DEFAULT_TPM_LIMIT,
];

const DEFAULT_CURRENCY: &str = "CNY";

#[derive(Debug, thiserror::Error)]
#[error("invalid gateway snapshot data: {0}")]
struct SnapshotDataError(String);

fn invalid_snapshot(message: impl Into<String>) -> DomainError {
    DomainError::internal(SnapshotDataError(message.into()))
}

pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn snapshot_hash(value: &Value) -> Result<String, DomainError> {
    let bytes = serde_json::to_vec(value).map_err(|error| invalid_snapshot(error.to_string()))?;
    Ok(hex_lower(&Sha256::digest(&bytes)))
}

fn parse_price_map(
    value: &Value,
    field: &str,
    item_code: &str,
) -> Result<BTreeMap<String, i64>, DomainError> {
    if value.is_null() {
        return Ok(BTreeMap::new());
    }
    let Some(object) = value.as_object() else {
        return Err(invalid_snapshot(format!(
            "{item_code}.{field} must be an object"
        )));
    };
    let mut map = BTreeMap::new();
    for (key, price) in object {
        let Some(price) = price.as_i64() else {
            return Err(invalid_snapshot(format!(
                "{item_code}.{field}.{key} must be an integer"
            )));
        };
        map.insert(key.clone(), price);
    }
    Ok(map)
}

fn normalized_cost_mapping(row: &PriceItemRow) -> Option<Value> {
    match &row.cost_mapping {
        Value::Null => None,
        Value::Object(map) if map.is_empty() => None,
        other if row.cost_mode == "mapped" => Some(other.clone()),
        _ => None,
    }
}

fn missing_mapping_expr() -> CompiledExpr {
    CompiledExpr {
        terms: Vec::new(),
        scale_num: 1,
        scale_den: 1,
        clamp_min: 0,
        always_missing: true,
    }
}

/// 兼容旧字段 `reasoning_effort`：优先 high，其次按强度从高到低取所选集合中最高档。
fn legacy_reasoning_effort(efforts: &[String]) -> String {
    if efforts.iter().any(|effort| effort == "high") {
        return "high".to_owned();
    }
    for candidate in ["max", "xhigh", "high", "medium", "low"] {
        if efforts.iter().any(|effort| effort == candidate) {
            return candidate.to_owned();
        }
    }
    "high".to_owned()
}

pub struct GatewayService {
    pool: PgPool,
}

impl GatewayService {
    /// 内部网关快照读取使用 reader 池（未配置 replica 时回退 primary）。
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.reader().clone(),
        }
    }

    pub async fn revisions(&self) -> Result<(i64, i64), DomainError> {
        let config_revision = repository::config_revision(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        let fx_revision = repository::fx_revision(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        Ok((config_revision, fx_revision))
    }

    pub async fn build_snapshot(
        &self,
        config_revision: i64,
        fx_revision: i64,
    ) -> Result<Value, DomainError> {
        let alias_rows = repository::list_snapshot_aliases(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        let version_ids: Vec<Uuid> = alias_rows.iter().map(|row| row.active_version_id).collect();
        let alias_ids: Vec<Uuid> = alias_rows.iter().map(|row| row.id).collect();

        let mut routes_by_version: HashMap<Uuid, Vec<repository::RouteRow>> = HashMap::new();
        for row in repository::list_routes_for_versions(&self.pool, &version_ids)
            .await
            .map_err(DomainError::internal)?
        {
            routes_by_version
                .entry(row.version_id)
                .or_default()
                .push(row);
        }

        let prices_by_version: HashMap<Uuid, repository::PriceRow> =
            repository::list_prices_for_versions(&self.pool, &version_ids)
                .await
                .map_err(DomainError::internal)?
                .into_iter()
                .map(|row| (row.version_id, row))
                .collect();
        let price_ids: Vec<Uuid> = prices_by_version.values().map(|row| row.id).collect();
        let mut items_by_price: HashMap<Uuid, Vec<PriceItemRow>> = HashMap::new();
        for row in repository::list_price_items_for_prices(&self.pool, &price_ids)
            .await
            .map_err(DomainError::internal)?
        {
            items_by_price.entry(row.price_id).or_default().push(row);
        }

        let mut templates: HashMap<String, BTreeMap<String, Value>> = HashMap::new();
        let mut overrides: HashMap<Uuid, BTreeMap<String, Value>> = HashMap::new();
        for row in
            repository::list_active_mappings(&self.pool, &alias_ids, &STANDARD_MAPPING_PROTOCOLS)
                .await
                .map_err(DomainError::internal)?
        {
            if let Some(alias_id) = row.alias_id {
                overrides
                    .entry(alias_id)
                    .or_default()
                    .insert(row.item_code, row.config);
            } else if let Some(protocol_code) = row.protocol_code {
                templates
                    .entry(protocol_code)
                    .or_default()
                    .insert(row.item_code, row.config);
            }
        }

        let mut aliases = Vec::with_capacity(alias_rows.len());
        for alias in alias_rows {
            let version_id = alias.active_version_id;
            let route_rows = routes_by_version.remove(&version_id).unwrap_or_default();
            if route_rows.is_empty() {
                continue;
            }
            let route_dtos: Vec<SnapshotAliasRoute> = route_rows
                .into_iter()
                .map(|route| SnapshotAliasRoute {
                    route_target_id: route.id,
                    version_id: route.version_id,
                    channel_id: route.channel_id,
                    upstream_model: route.upstream_model,
                    protocols: route.protocols,
                    normalize_targets: route.normalize_targets,
                    priority: route.priority,
                    weight: route.weight,
                })
                .collect();

            let (currency, tier_scheme, schedule, item_rows) =
                match prices_by_version.get(&version_id) {
                    Some(price) => {
                        let rows = items_by_price.remove(&price.id).unwrap_or_default();
                        (
                            price.currency.clone(),
                            price.tier_scheme.clone(),
                            price.schedule.clone(),
                            rows,
                        )
                    }
                    None => (
                        DEFAULT_CURRENCY.to_owned(),
                        json!({"levels": []}),
                        json!({}),
                        Vec::new(),
                    ),
                };

            let mut protocol_keys: BTreeSet<String> = STANDARD_MAPPING_PROTOCOLS
                .iter()
                .map(|code| (*code).to_owned())
                .collect();
            for route in &route_dtos {
                for protocol in &route.protocols {
                    protocol_keys.insert(protocol.clone());
                }
            }
            let alias_overrides = overrides.get(&alias.id);
            let mut mappings_by_protocol = BTreeMap::new();
            for protocol in &protocol_keys {
                let standard = mapping_protocol_code(protocol).unwrap_or(protocol.as_str());
                let mut merged = templates.get(standard).cloned().unwrap_or_default();
                if let Some(override_map) = alias_overrides {
                    for (item_code, config) in override_map {
                        merged.insert(item_code.clone(), config.clone());
                    }
                }
                mappings_by_protocol.insert(protocol.clone(), merged);
            }

            for (protocol, merged) in &mappings_by_protocol {
                for (item_code, config) in merged {
                    compile_mapping(config).map_err(|error| {
                        invalid_snapshot(format!(
                            "{}.{protocol}.{item_code} mapping: {error}",
                            alias.name
                        ))
                    })?;
                }
            }

            let primary_protocol = route_dtos
                .first()
                .and_then(|route| route.protocols.first())
                .map(|protocol| mapping_protocol_code(protocol).unwrap_or(protocol.as_str()))
                .unwrap_or("openai_chat");
            let primary_mappings: BTreeMap<String, Value> = mappings_by_protocol
                .get(primary_protocol)
                .cloned()
                .unwrap_or_default();

            let mut items = Vec::with_capacity(item_rows.len());
            let mut item_configs = Vec::with_capacity(item_rows.len());
            for row in item_rows {
                let prices = parse_price_map(&row.prices, "prices", &row.item_code)?;
                let cost_prices = parse_price_map(&row.cost_prices, "cost_prices", &row.item_code)?;
                let mapping = match primary_mappings.get(&row.item_code) {
                    Some(config) => compile_mapping(config).map_err(|error| {
                        invalid_snapshot(format!(
                            "{}.{}.mapping: {error}",
                            alias.name, row.item_code
                        ))
                    })?,
                    None => missing_mapping_expr(),
                };
                let cost_mapping = normalized_cost_mapping(&row);
                item_configs.push(PriceItemConfig {
                    item_code: row.item_code.clone(),
                    unit: row.unit.clone(),
                    category: row.category.clone(),
                    per_units: row.per_units,
                    prices: prices.clone(),
                    cost_prices: cost_prices.clone(),
                    cost_mode: row.cost_mode.clone(),
                    cost_mapping,
                    status: row.status.clone(),
                });
                items.push(SnapshotAliasItem {
                    item_code: row.item_code,
                    unit: row.unit,
                    category: row.category,
                    per_units: row.per_units,
                    prices,
                    cost_prices,
                    cost_mode: row.cost_mode,
                    cost_mapping: row.cost_mapping,
                    status: row.status,
                    mapping,
                });
            }

            let book_config = PriceBookConfig {
                alias_id: Some(alias.id.to_string()),
                alias_name: alias.name.clone(),
                currency: currency.clone(),
                tier_scheme: tier_scheme.clone(),
                schedule: schedule.clone(),
                items: item_configs,
                mappings: primary_mappings,
                config_revision: Some(config_revision),
            };
            compile_price_book(&book_config)
                .map_err(|error| invalid_snapshot(format!("{} price book: {error}", alias.name)))?;

            let legacy_effort = legacy_reasoning_effort(&alias.reasoning_efforts);
            aliases.push(SnapshotAlias {
                alias_id: alias.id,
                name: alias.name,
                owned_by: alias.owned_by,
                description: alias.description,
                status: alias.status,
                provider_id: alias.provider_id,
                provider_code: alias.provider_code,
                provider_name: alias.provider_name,
                active_version_id: version_id,
                active_version: alias.active_version,
                thinking_enabled: alias.thinking_enabled,
                reasoning_efforts: alias.reasoning_efforts,
                reasoning_effort: legacy_effort,
                entry_protocols: alias.entry_protocols,
                input_modalities: alias.input_modalities,
                output_modalities: alias.output_modalities,
                supports_structured_output: alias.supports_structured_output,
                supports_tools: alias.supports_tools,
                discount_bp: alias.discount_bp,
                max_context_tokens: alias.max_context_tokens,
                max_output_tokens: alias.max_output_tokens,
                currency,
                tier_scheme,
                schedule,
                items,
                routes: route_dtos,
                mappings_by_protocol,
            });
        }

        let providers = repository::list_providers(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotProvider {
                id: row.id,
                code: row.code,
                name: row.name,
                status: row.status,
            })
            .collect();

        let channels = repository::list_channels(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| {
                let auth = AuthConfig::from_parts(
                    row.auth_type,
                    row.auth_header_name,
                    row.auth_value_prefix,
                    row.extra_headers,
                    row.service_account_email,
                    row.service_account_token_uri,
                    row.service_account_scope,
                );
                SnapshotChannel {
                    id: row.id,
                    name: row.name,
                    base_url: row.base_url,
                    protocol_base_urls: row.protocol_base_urls,
                    weight: row.weight,
                    cost_discount_bp: row.cost_discount_bp,
                    status: row.status,
                    auth_type: auth.auth_type,
                    auth_header_name: auth.auth_header_name,
                    auth_value_prefix: auth.auth_value_prefix,
                    extra_headers: auth.extra_headers,
                    service_account_email: auth.service_account_email,
                    service_account_token_uri: auth.service_account_token_uri,
                    service_account_scope: auth.service_account_scope,
                }
            })
            .collect();

        let channel_keys = repository::list_channel_keys(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotChannelKey {
                id: row.id,
                channel_id: row.channel_id,
                label: row.label,
                secret_ciphertext: row.secret_ciphertext,
                secret_last4: row.secret_last4,
                status: row.status,
                weight: row.weight,
                expires_at: row.expires_at,
            })
            .collect();

        let virtual_keys = repository::list_virtual_keys(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| {
                let prefix = row.key_prefix;
                SnapshotVirtualKey {
                    id: row.id,
                    tenant_id: row.tenant_id,
                    created_by: row.created_by,
                    assigned_user_id: row.assigned_user_id,
                    name: row.name,
                    key_hash: hex_lower(&row.key_hash),
                    key_prefix: prefix.clone(),
                    prefix,
                    status: row.status,
                    approval_status: row.approval_status,
                    allowed_models: row.allowed_models,
                    rpm_limit: row.rpm_limit,
                    tpm_limit: row.tpm_limit,
                    expires_at: None,
                }
            })
            .collect();

        let tenants = repository::list_tenants(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotTenant {
                id: row.id,
                status: row.status,
            })
            .collect();

        let tenant_rate_limits = repository::list_tenant_rate_limits(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotTenantRateLimit {
                id: row.id,
                tenant_id: row.tenant_id,
                alias_id: row.alias_id,
                rpm_limit: row.rpm_limit,
                tpm_limit: row.tpm_limit,
            })
            .collect();

        let tenant_discounts = repository::list_tenant_discounts(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotTenantDiscount {
                id: row.id,
                tenant_id: row.tenant_id,
                alias_id: row.alias_id,
                channel_id: row.channel_id,
                channel_key_id: row.channel_key_id,
                discount_bp: row.discount_bp,
            })
            .collect();

        let users = repository::list_users(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotUser {
                id: row.id,
                tenant_id: row.tenant_id,
                status: row.status,
            })
            .collect();

        let billing_items = repository::list_billing_items(&self.pool)
            .await
            .map_err(DomainError::internal)?
            .into_iter()
            .map(|row| SnapshotBillingItem {
                id: row.id,
                code: row.code,
                name: row.name,
                unit: row.unit,
                category: row.category,
                description: row.description,
                status: row.status,
            })
            .collect();

        let mut fx = BTreeMap::new();
        for row in repository::list_current_fx(&self.pool)
            .await
            .map_err(DomainError::internal)?
        {
            fx.insert(
                row.base_currency.clone(),
                SnapshotFxRate {
                    base_currency: row.base_currency,
                    quote_currency: row.quote_currency,
                    market_rate: row.market_rate,
                    markup_bp: row.markup_bp,
                    effective_rate: row.effective_rate,
                    rate_id: row.id.to_string(),
                    source: row.source,
                    fetched_at: row.fetched_at,
                },
            );
        }

        let holidays = SnapshotHolidays {
            calendar: repository::list_holidays(&self.pool)
                .await
                .map_err(DomainError::internal)?,
        };

        let mut settings: BTreeMap<String, Value> = BTreeMap::new();
        for key in GATEWAY_SETTING_KEYS {
            settings.insert(
                key.to_owned(),
                settings_dto::default_value(key).unwrap_or(Value::Null),
            );
        }
        for row in repository::list_settings(&self.pool, &GATEWAY_SETTING_KEYS)
            .await
            .map_err(DomainError::internal)?
        {
            settings.insert(row.key, row.value);
        }

        let body = SnapshotBody {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            config_revision,
            fx_revision,
            aliases,
            providers,
            channels,
            channel_keys,
            virtual_keys,
            tenants,
            tenant_discounts,
            tenant_rate_limits,
            users,
            billing_items,
            fx,
            holidays,
            settings,
        };
        let mut value =
            serde_json::to_value(&body).map_err(|error| invalid_snapshot(error.to_string()))?;
        let hash = snapshot_hash(&value)?;
        let Some(object) = value.as_object_mut() else {
            return Err(invalid_snapshot("snapshot body must be an object"));
        };
        object.insert("snapshot_hash".to_owned(), Value::String(hash));
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_legacy_reasoning_effort() {
        assert_eq!(hex_lower(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(
            legacy_reasoning_effort(&["low".to_owned(), "high".to_owned()]),
            "high"
        );
        assert_eq!(
            legacy_reasoning_effort(&["low".to_owned(), "max".to_owned()]),
            "max"
        );
        assert_eq!(legacy_reasoning_effort(&["low".to_owned()]), "low");
        assert_eq!(legacy_reasoning_effort(&[]), "high");
    }
}
