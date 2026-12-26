//! 价格表快照编译/校验：从配置结构编译为不可变 `CompiledPriceBook`（供网关/worker/试算复用）。

use crate::mapping::{compile_mapping, CompiledExpr};
use crate::model::{PriceError, MAX_PER_UNITS, MAX_PRICE_MICRO};
use crate::schedule::{compile_schedule, CompiledSchedule};
use crate::tier::{compile_tier_scheme, CompiledTierScheme};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const UNITS: [&str; 7] = [
    "token",
    "image",
    "second",
    "request",
    "page",
    "character",
    "custom",
];
const CATEGORIES: [&str; 6] = ["input", "output", "cache", "media", "tool", "fixed"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CostMode {
    Computed,
    Mapped,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompiledCostMapping {
    pub expr: CompiledExpr,
    pub currency: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompiledItem {
    pub item_code: String,
    pub unit: String,
    pub category: String,
    pub per_units: i64,
    pub prices: BTreeMap<String, i64>,
    pub cost_prices: BTreeMap<String, i64>,
    pub cost_mode: CostMode,
    #[serde(default)]
    pub cost_mapping: Option<CompiledCostMapping>,
    pub mapping: CompiledExpr,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompiledPriceBook {
    #[serde(default)]
    pub alias_id: Option<String>,
    pub alias_name: String,
    pub currency: String,
    pub tier_scheme: CompiledTierScheme,
    pub schedule: CompiledSchedule,
    pub items: Vec<CompiledItem>,
    #[serde(default)]
    pub config_revision: Option<i64>,
}

/// 价格明细配置（由 DB 行或配置 JSON 组装）。
#[derive(Clone, Debug)]
pub struct PriceItemConfig {
    pub item_code: String,
    pub unit: String,
    pub category: String,
    pub per_units: i64,
    pub prices: BTreeMap<String, i64>,
    pub cost_prices: BTreeMap<String, i64>,
    pub cost_mode: String,
    pub cost_mapping: Option<Value>,
    pub status: String,
}

/// 价格表配置（编译输入）。
#[derive(Clone, Debug)]
pub struct PriceBookConfig {
    pub alias_id: Option<String>,
    pub alias_name: String,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
    pub items: Vec<PriceItemConfig>,
    /// item_code -> usage mapping config（调用方按 alias 覆盖 > provider 默认合并）
    pub mappings: BTreeMap<String, Value>,
    pub config_revision: Option<i64>,
}

fn currency_is_valid(currency: &str) -> bool {
    currency.len() == 3 && currency.chars().all(|c| c.is_ascii_uppercase())
}

fn validate_price_map(
    map: &BTreeMap<String, i64>,
    default_map: &BTreeMap<String, i64>,
    levels: &[String],
    field: &str,
    item_code: &str,
) -> Result<BTreeMap<String, i64>, PriceError> {
    let map = if map.is_empty() {
        default_map.clone()
    } else {
        map.clone()
    };
    if map.is_empty() {
        return Err(PriceError::InvalidBook(format!(
            "{item_code}.{field} must not be empty"
        )));
    }
    for (key, value) in &map {
        if key != "default" && !levels.iter().any(|level| level == key) {
            return Err(PriceError::InvalidBook(format!(
                "{item_code}.{field} references unknown level {key}"
            )));
        }
        if !(0..=MAX_PRICE_MICRO).contains(value) {
            return Err(PriceError::InvalidBook(format!(
                "{item_code}.{field} price out of range"
            )));
        }
    }
    let covered = if levels.is_empty() {
        map.contains_key("default")
    } else {
        map.contains_key("default") || levels.iter().all(|level| map.contains_key(level))
    };
    if !covered {
        return Err(PriceError::InvalidBook(format!(
            "{item_code}.{field} does not cover all tier levels or default"
        )));
    }
    Ok(map)
}

fn compile_cost_mapping(value: &Value, item_code: &str) -> Result<CompiledCostMapping, PriceError> {
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(format!(
            "{item_code}.cost_mapping must be an object"
        )));
    };
    let Some(currency) = object.get("currency").and_then(Value::as_str) else {
        return Err(PriceError::InvalidBook(format!(
            "{item_code}.cost_mapping requires currency"
        )));
    };
    if !currency_is_valid(currency) {
        return Err(PriceError::InvalidBook(format!(
            "{item_code}.cost_mapping currency invalid"
        )));
    }
    let mut mapping_config = Map::new();
    for (key, value) in object {
        if key == "currency" {
            continue;
        }
        if key != "sources" && key != "array" && key != "constant" {
            return Err(PriceError::InvalidBook(format!(
                "{item_code}.cost_mapping unknown field {key}"
            )));
        }
        mapping_config.insert(key.clone(), value.clone());
    }
    let expr = compile_mapping(&Value::Object(mapping_config))
        .map_err(|error| PriceError::InvalidBook(format!("{item_code}.cost_mapping: {error}")))?;
    Ok(CompiledCostMapping {
        expr,
        currency: currency.to_owned(),
    })
}

/// 从配置结构编译并校验价格表快照。
pub fn compile_price_book(config: &PriceBookConfig) -> Result<CompiledPriceBook, PriceError> {
    if !currency_is_valid(&config.currency) {
        return Err(PriceError::InvalidBook(format!(
            "invalid currency {}",
            config.currency
        )));
    }
    let tier_scheme = compile_tier_scheme(&config.tier_scheme)?;
    let schedule = compile_schedule(&config.schedule)?;
    let levels: Vec<String> = tier_scheme
        .levels
        .iter()
        .map(|level| level.key.clone())
        .collect();
    let empty_cost: BTreeMap<String, i64> = BTreeMap::new();
    let default_cost: BTreeMap<String, i64> = BTreeMap::from([("default".to_owned(), 0)]);
    let mut seen = BTreeSet::new();
    let mut items = Vec::with_capacity(config.items.len());
    if config.items.len() > 200 {
        return Err(PriceError::InvalidBook("too many price items".to_owned()));
    }
    for item in &config.items {
        if item.item_code.is_empty()
            || item.item_code.len() > 128
            || !seen.insert(item.item_code.clone())
        {
            return Err(PriceError::InvalidBook(format!(
                "invalid or duplicate item_code {}",
                item.item_code
            )));
        }
        if !UNITS.contains(&item.unit.as_str()) {
            return Err(PriceError::InvalidBook(format!(
                "{}.unit invalid",
                item.item_code
            )));
        }
        if !CATEGORIES.contains(&item.category.as_str()) {
            return Err(PriceError::InvalidBook(format!(
                "{}.category invalid",
                item.item_code
            )));
        }
        if !(1..=MAX_PER_UNITS).contains(&item.per_units) {
            return Err(PriceError::InvalidBook(format!(
                "{}.per_units out of range",
                item.item_code
            )));
        }
        let prices = validate_price_map(
            &item.prices,
            &empty_cost,
            &levels,
            "prices",
            &item.item_code,
        )?;
        let cost_prices = validate_price_map(
            &item.cost_prices,
            &default_cost,
            &levels,
            "cost_prices",
            &item.item_code,
        )?;
        let cost_mode = match item.cost_mode.as_str() {
            "" | "computed" => CostMode::Computed,
            "mapped" => CostMode::Mapped,
            other => {
                return Err(PriceError::InvalidBook(format!(
                    "{}.cost_mode invalid {other}",
                    item.item_code
                )))
            }
        };
        let status = if item.status.is_empty() {
            "active"
        } else {
            item.status.as_str()
        };
        if !matches!(status, "active" | "disabled") {
            return Err(PriceError::InvalidBook(format!(
                "{}.status invalid",
                item.item_code
            )));
        }
        if status == "disabled" {
            continue;
        }
        let cost_mapping = match (cost_mode, &item.cost_mapping) {
            (CostMode::Mapped, Some(value)) => Some(compile_cost_mapping(value, &item.item_code)?),
            (CostMode::Mapped, None) => {
                return Err(PriceError::InvalidBook(format!(
                    "{}.cost_mapping required for mapped cost",
                    item.item_code
                )))
            }
            (CostMode::Computed, _) => None,
        };
        let mapping = match config.mappings.get(&item.item_code) {
            Some(value) => compile_mapping(value).map_err(|error| {
                PriceError::InvalidBook(format!("{}.mapping: {error}", item.item_code))
            })?,
            None => CompiledExpr::missing_always(),
        };
        items.push(CompiledItem {
            item_code: item.item_code.clone(),
            unit: item.unit.clone(),
            category: item.category.clone(),
            per_units: item.per_units,
            prices,
            cost_prices,
            cost_mode,
            cost_mapping,
            mapping,
        });
    }
    Ok(CompiledPriceBook {
        alias_id: config.alias_id.clone(),
        alias_name: config.alias_name.clone(),
        currency: config.currency.clone(),
        tier_scheme,
        schedule,
        items,
        config_revision: config.config_revision,
    })
}

impl CompiledPriceBook {
    pub fn from_config(config: &PriceBookConfig) -> Result<Self, PriceError> {
        compile_price_book(config)
    }
}
