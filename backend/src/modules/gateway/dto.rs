use crate::modules::channels::auth::AuthPair;
use crate::modules::common::DomainError;
use chrono::{DateTime, NaiveDate, Utc};
use mf_billing::CompiledExpr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

pub const SNAPSHOT_SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Default, Deserialize)]
pub struct SnapshotQuery {
    pub since_revision: Option<String>,
    pub since_fx_revision: Option<String>,
}

/// `since_revision` 支持两种写法：
/// - 单独整数：仅比较 config_revision；
/// - `<config_revision>:<fx_revision>`：同时比较 config_revision 与 fx_revision。
///
/// 另可通过 `since_fx_revision` 单独传入 fx_revision 与 `since_revision` 一起比较。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SinceCursor {
    pub config: Option<i64>,
    pub fx: Option<i64>,
}

impl SinceCursor {
    pub fn matches(&self, config_revision: i64, fx_revision: i64) -> bool {
        let Some(config) = self.config else {
            return false;
        };
        if config != config_revision {
            return false;
        }
        match self.fx {
            Some(fx) => fx == fx_revision,
            None => true,
        }
    }
}

fn parse_non_negative(raw: &str) -> Result<i64, DomainError> {
    let trimmed = raw.trim();
    let value = trimmed
        .parse::<i64>()
        .map_err(|_| DomainError::InvalidRequest)?;
    if value < 0 {
        return Err(DomainError::InvalidRequest);
    }
    Ok(value)
}

fn parse_optional_revision(raw: Option<&str>) -> Result<Option<i64>, DomainError> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => parse_non_negative(value).map(Some),
        None => Ok(None),
    }
}

pub fn parse_since(query: &SnapshotQuery) -> Result<SinceCursor, DomainError> {
    let fx_explicit = parse_optional_revision(query.since_fx_revision.as_deref())?;
    let raw_config = query
        .since_revision
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut cursor = SinceCursor {
        config: None,
        fx: fx_explicit,
    };
    let Some(raw_config) = raw_config else {
        return Ok(cursor);
    };
    if let Some((config_raw, fx_raw)) = raw_config.split_once(':') {
        let config = parse_non_negative(config_raw)?;
        let fx = parse_non_negative(fx_raw)?;
        if let Some(explicit_fx) = fx_explicit {
            if explicit_fx != fx {
                return Err(DomainError::InvalidRequest);
            }
        }
        cursor.config = Some(config);
        cursor.fx = Some(fx);
    } else {
        cursor.config = Some(parse_non_negative(raw_config)?);
    }
    Ok(cursor)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeHeartbeatRecord {
    pub node_id: String,
    pub config_revision: i64,
    pub fx_revision: i64,
    pub started_at: Value,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct HeartbeatRequest {
    pub node_id: String,
    #[serde(default)]
    pub config_revision: Option<i64>,
    #[serde(default)]
    pub fx_revision: Option<i64>,
    #[serde(default)]
    pub started_at: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotBody {
    pub schema_version: i64,
    pub config_revision: i64,
    pub fx_revision: i64,
    pub aliases: Vec<SnapshotAlias>,
    pub providers: Vec<SnapshotProvider>,
    pub channels: Vec<SnapshotChannel>,
    pub channel_keys: Vec<SnapshotChannelKey>,
    pub virtual_keys: Vec<SnapshotVirtualKey>,
    pub tenants: Vec<SnapshotTenant>,
    pub tenant_discounts: Vec<SnapshotTenantDiscount>,
    pub tenant_rate_limits: Vec<SnapshotTenantRateLimit>,
    pub users: Vec<SnapshotUser>,
    pub billing_items: Vec<SnapshotBillingItem>,
    pub fx: BTreeMap<String, SnapshotFxRate>,
    pub holidays: SnapshotHolidays,
    pub settings: BTreeMap<String, Value>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotAlias {
    pub alias_id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub description: String,
    pub status: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub provider_name: String,
    pub active_version_id: Uuid,
    pub active_version: String,
    pub thinking_enabled: bool,
    pub reasoning_efforts: Vec<String>,
    pub reasoning_effort: String,
    pub entry_protocols: Vec<String>,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub supports_structured_output: bool,
    pub supports_tools: bool,
    pub discount_bp: i32,
    pub max_context_tokens: Option<i32>,
    pub max_output_tokens: Option<i32>,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
    pub items: Vec<SnapshotAliasItem>,
    pub routes: Vec<SnapshotAliasRoute>,
    pub mappings_by_protocol: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotAliasItem {
    pub item_code: String,
    pub unit: String,
    pub category: String,
    pub per_units: i64,
    pub prices: BTreeMap<String, i64>,
    pub cost_prices: BTreeMap<String, i64>,
    pub cost_mode: String,
    pub cost_mapping: Value,
    pub status: String,
    pub mapping: CompiledExpr,
}

#[derive(Debug, Serialize)]
pub struct SnapshotAliasRoute {
    pub route_target_id: Uuid,
    pub version_id: Uuid,
    pub channel_id: Uuid,
    pub upstream_model: String,
    pub protocols: Vec<String>,
    pub normalize_targets: BTreeMap<String, String>,
    pub priority: i32,
    pub weight: i32,
}

#[derive(Debug, Serialize)]
pub struct SnapshotProvider {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotChannel {
    pub id: Uuid,
    pub name: String,
    pub base_url: String,
    pub protocol_base_urls: Value,
    pub weight: i32,
    pub cost_discount_bp: i32,
    pub status: String,
    pub auth_type: String,
    pub auth_header_name: String,
    pub auth_value_prefix: String,
    pub extra_headers: Vec<AuthPair>,
    pub service_account_email: String,
    pub service_account_token_uri: String,
    pub service_account_scope: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotChannelKey {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub label: String,
    pub secret_ciphertext: String,
    pub secret_last4: String,
    pub status: String,
    pub weight: i32,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotVirtualKey {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub created_by: Uuid,
    pub assigned_user_id: Option<Uuid>,
    pub name: String,
    pub key_hash: String,
    pub key_prefix: String,
    pub prefix: String,
    pub status: String,
    pub approval_status: String,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotTenant {
    pub id: Uuid,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotTenantRateLimit {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub alias_id: Option<Uuid>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotTenantDiscount {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub alias_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
}

#[derive(Debug, Serialize)]
pub struct SnapshotUser {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotBillingItem {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    pub description: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotFxRate {
    pub base_currency: String,
    pub quote_currency: String,
    pub market_rate: String,
    pub markup_bp: i32,
    pub effective_rate: String,
    pub rate_id: String,
    pub source: String,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Default, Serialize)]
pub struct SnapshotHolidays {
    pub calendar: Vec<NaiveDate>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(since: Option<&str>, fx: Option<&str>) -> SnapshotQuery {
        SnapshotQuery {
            since_revision: since.map(str::to_owned),
            since_fx_revision: fx.map(str::to_owned),
        }
    }

    #[test]
    fn parse_since_matches_config_and_optional_fx() {
        let only_config = parse_since(&query(Some("12"), None)).expect("parse only config");
        assert_eq!(
            only_config,
            SinceCursor {
                config: Some(12),
                fx: None
            }
        );
        assert!(only_config.matches(12, 1700000000));
        assert!(!only_config.matches(11, 1700000000));

        let both = parse_since(&query(Some("12"), Some("1700000000"))).expect("parse both");
        assert!(both.matches(12, 1700000000));
        assert!(!both.matches(12, 1700000001));
        assert!(!both.matches(11, 1700000000));

        let composite = parse_since(&query(Some("12:1700000000"), None)).expect("parse composite");
        assert_eq!(composite, both);
        assert!(parse_since(&query(Some("12:1700000000"), Some("5"))).is_err());

        assert!(!parse_since(&query(None, None))
            .expect("empty")
            .matches(0, 0));
        assert!(!parse_since(&query(None, Some("5")))
            .expect("fx only")
            .matches(0, 5));
        assert!(parse_since(&query(Some("-1"), None)).is_err());
        assert!(parse_since(&query(Some("abc"), None)).is_err());
        assert!(parse_since(&query(Some("12"), Some("-2"))).is_err());
    }
}
