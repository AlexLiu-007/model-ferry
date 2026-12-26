use crate::modules::prices::dto::ModelPriceItemInput;
use crate::modules::usage_mappings::validation as mapping_validation;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub const DEFAULT_CURRENCY: &str = "CNY";
pub const DEFAULT_PER_UNITS: i64 = 1_000_000;
pub const MAX_PER_UNITS: i64 = 1_000_000_000;
pub const MAX_PRICE_MICRO: i64 = 1_000_000_000_000_000;
pub const MAX_MULTIPLIER_BP: i64 = 1_000_000;

const BUILTIN_DIMENSIONS: [&str; 4] = ["context", "pixels", "resolution", "service_tier"];
const TIER_TOP_KEYS: [&str; 2] = ["dimensions", "levels"];
const TIER_LEVEL_KEYS: [&str; 2] = ["key", "when"];
const DIMENSION_SPEC_KEYS: [&str; 5] = ["mode", "path", "paths", "fallback", "items"];
const SCHEDULE_KEYS: [&str; 3] = ["timezone", "holiday_calendar", "rules"];
const RULE_KEYS: [&str; 4] = ["key", "when", "multiplier_bp", "applies_to"];
const RULE_WHEN_KEYS: [&str; 3] = ["days", "time", "holiday"];
const DAYS_SINGLE: [&str; 10] = [
    "*", "mon-fri", "sat-sun", "mon", "tue", "wed", "thu", "fri", "sat", "sun",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedPriceItem {
    pub item_code: String,
    pub per_units: i64,
    pub prices: Value,
    pub cost_prices: Value,
    pub cost_mode: String,
    pub cost_mapping: Value,
    pub status: String,
}

pub fn currency_or_default(currency: Option<&str>) -> &str {
    currency.unwrap_or(DEFAULT_CURRENCY)
}

/// 模型计价币种白名单：仅 CNY / USD。
pub fn currency_is_valid(currency: &str) -> bool {
    matches!(currency, "CNY" | "USD")
}

pub fn price_is_valid(value: i64) -> bool {
    (0..=MAX_PRICE_MICRO).contains(&value)
}

pub fn per_units_is_valid(value: i64) -> bool {
    (1..=MAX_PER_UNITS).contains(&value)
}

fn keys_allowed(object: &Map<String, Value>, allowed: &[&str]) -> bool {
    object.keys().all(|key| allowed.contains(&key.as_str()))
}

fn path_expr_is_valid(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 256
        && trimmed.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '_' | '.' | '[' | ']' | '*' | '+' | '-' | '/')
        })
}

fn condition_value_is_valid(dimension: &str, value: &Value) -> bool {
    match value {
        Value::Number(number) => {
            if dimension == "service_tier" {
                return false;
            }
            number
                .as_i64()
                .map(|v| v >= 0)
                .or_else(|| number.as_f64().map(|v| v.is_finite() && v >= 0.0))
                .unwrap_or(false)
        }
        Value::String(raw) => {
            let value = raw.trim();
            if value.is_empty() || value.len() > 128 {
                return false;
            }
            for operator in ["<=", ">=", "==", "<", ">"] {
                if let Some(rest) = value.strip_prefix(operator) {
                    return !rest.trim().is_empty();
                }
            }
            if let Some(rest) = value.strip_prefix("in[") {
                let Some(inner) = rest.strip_suffix(']') else {
                    return false;
                };
                return !inner.trim().is_empty()
                    && inner.split(',').all(|part| !part.trim().is_empty());
            }
            // 普通字符串仅用于 resolution/service_tier（如 1080P、batch）。
            matches!(dimension, "resolution" | "service_tier")
        }
        _ => false,
    }
}

fn tier_when_is_valid(value: &Value) -> Option<Map<String, Value>> {
    let object = value.as_object()?;
    if !keys_allowed(object, &BUILTIN_DIMENSIONS) {
        return None;
    }
    for (dimension, condition) in object {
        if !condition_value_is_valid(dimension, condition) {
            return None;
        }
    }
    Some(object.clone())
}

fn dimension_spec_is_valid(value: &Value) -> bool {
    let Some(spec) = value.as_object() else {
        return false;
    };
    if spec.is_empty() || !keys_allowed(spec, &DIMENSION_SPEC_KEYS) {
        return false;
    }
    let Some(mode) = spec.get("mode").and_then(Value::as_str) else {
        return false;
    };
    if !matches!(mode, "path" | "product" | "sum_items") {
        return false;
    }
    if let Some(path) = spec.get("path") {
        if !path.as_str().is_some_and(path_expr_is_valid) {
            return false;
        }
    }
    if let Some(paths) = spec.get("paths") {
        let valid = paths.as_array().is_some_and(|paths| {
            !paths.is_empty()
                && paths
                    .iter()
                    .all(|path| path.as_str().is_some_and(path_expr_is_valid))
        });
        if !valid {
            return false;
        }
    }
    if let Some(fallback) = spec.get("fallback") {
        if !fallback.as_str().is_some_and(path_expr_is_valid) {
            return false;
        }
    }
    if let Some(items) = spec.get("items") {
        let valid = items.as_array().is_some_and(|items| {
            items.iter().all(|item| {
                item.as_str()
                    .is_some_and(|code| !code.is_empty() && code.len() <= 128)
            })
        });
        if !valid {
            return false;
        }
    }
    true
}

pub fn tier_scheme_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !keys_allowed(object, &TIER_TOP_KEYS) {
        return false;
    }
    let Some(levels) = object.get("levels").and_then(Value::as_array) else {
        return false;
    };
    let mut keys = HashSet::new();
    for (index, level) in levels.iter().enumerate() {
        let Some(level) = level.as_object() else {
            return false;
        };
        if !level.is_empty() && !keys_allowed(level, &TIER_LEVEL_KEYS) {
            return false;
        }
        if level
            .keys()
            .any(|key| !TIER_LEVEL_KEYS.contains(&key.as_str()))
        {
            return false;
        }
        let Some(key) = level.get("key").and_then(Value::as_str) else {
            return false;
        };
        let trimmed = key.trim();
        if trimmed.is_empty() || trimmed.len() > 64 || !keys.insert(trimmed.to_owned()) {
            return false;
        }
        let Some(when) = level.get("when") else {
            return false;
        };
        let Some(when) = tier_when_is_valid(when) else {
            return false;
        };
        if index + 1 == levels.len() && !when.is_empty() {
            return false;
        }
    }
    if let Some(dimensions) = object.get("dimensions") {
        let Some(dimensions) = dimensions.as_object() else {
            return false;
        };
        if dimensions.is_empty()
            || !dimensions
                .keys()
                .all(|key| BUILTIN_DIMENSIONS.contains(&key.as_str()))
            || !dimensions.values().all(dimension_spec_is_valid)
        {
            return false;
        }
    }
    true
}

pub fn level_keys(tier_scheme: &Value) -> Vec<String> {
    tier_scheme
        .get("levels")
        .and_then(Value::as_array)
        .map(|levels| {
            levels
                .iter()
                .filter_map(|level| level.get("key").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn days_is_valid(value: &Value) -> bool {
    match value {
        Value::String(day) => DAYS_SINGLE.contains(&day.as_str()),
        Value::Array(days) => {
            !days.is_empty()
                && days.iter().all(|day| {
                    day.as_str().is_some_and(|day| {
                        matches!(day, "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun")
                    })
                })
        }
        _ => false,
    }
}

fn time_point_is_valid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    let hour_ok = value[0..2].parse::<u32>().is_ok_and(|hour| hour <= 23)
        && bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit();
    let minute_ok = value[3..5].parse::<u32>().is_ok_and(|minute| minute <= 59)
        && bytes[3].is_ascii_digit()
        && bytes[4].is_ascii_digit();
    hour_ok && minute_ok
}

fn time_window_is_valid(value: &str) -> bool {
    let Some((start, end)) = value.split_once('-') else {
        return false;
    };
    time_point_is_valid(start) && time_point_is_valid(end)
}

fn time_is_valid(value: &Value) -> bool {
    match value {
        Value::String(window) => time_window_is_valid(window),
        Value::Array(windows) => {
            !windows.is_empty()
                && windows
                    .iter()
                    .all(|window| window.as_str().is_some_and(time_window_is_valid))
        }
        _ => false,
    }
}

fn rule_when_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !keys_allowed(object, &RULE_WHEN_KEYS) {
        return false;
    }
    if let Some(days) = object.get("days") {
        if !days_is_valid(days) {
            return false;
        }
    }
    if let Some(time) = object.get("time") {
        if !time_is_valid(time) {
            return false;
        }
    }
    if let Some(holiday) = object.get("holiday") {
        if !holiday
            .as_str()
            .is_some_and(|value| matches!(value, "exclude" | "only" | "ignore"))
        {
            return false;
        }
    }
    true
}

pub const MAX_SCHEDULE_RULES: usize = 20;

fn rule_is_valid(rule: &Value) -> bool {
    let Some(rule) = rule.as_object() else {
        return false;
    };
    if !keys_allowed(rule, &RULE_KEYS) {
        return false;
    }
    if let Some(key) = rule.get("key") {
        let Some(key) = key.as_str() else {
            return false;
        };
        let trimmed = key.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return false;
        }
    }
    let Some(multiplier) = rule.get("multiplier_bp").and_then(Value::as_i64) else {
        return false;
    };
    if !(0..=MAX_MULTIPLIER_BP).contains(&multiplier) {
        return false;
    }
    if let Some(applies_to) = rule.get("applies_to") {
        if !applies_to
            .as_str()
            .is_some_and(|value| matches!(value, "sale" | "cost" | "both"))
        {
            return false;
        }
    }
    if let Some(when) = rule.get("when") {
        if !rule_when_is_valid(when) {
            return false;
        }
    }
    true
}

/// 时段规则数组校验（billing_schedules.rules）：至少 1 条、至多 20 条，
/// 每条规则合法；不要求兜底规则（未命中任何规则时按基础价 1× 计算）。
pub fn schedule_rules_are_valid(value: &Value) -> bool {
    let Some(rules) = value.as_array() else {
        return false;
    };
    if rules.is_empty() || rules.len() > MAX_SCHEDULE_RULES {
        return false;
    }
    rules.iter().all(rule_is_valid)
}

pub fn schedule_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !keys_allowed(object, &SCHEDULE_KEYS) {
        return false;
    }
    if let Some(timezone) = object.get("timezone") {
        let Some(timezone) = timezone.as_str() else {
            return false;
        };
        let trimmed = timezone.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return false;
        }
    }
    if let Some(calendar) = object.get("holiday_calendar") {
        let Some(calendar) = calendar.as_str() else {
            return false;
        };
        let trimmed = calendar.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return false;
        }
    }
    if let Some(rules) = object.get("rules") {
        if !schedule_rules_are_valid(rules) {
            return false;
        }
    }
    true
}

fn price_map_is_valid(value: &Value, levels: &[String]) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if object.is_empty() {
        return false;
    }
    for (key, price) in object {
        if key != "default" && !levels.iter().any(|level| level == key) {
            return false;
        }
        let Some(price) = price.as_i64() else {
            return false;
        };
        if !price_is_valid(price) {
            return false;
        }
    }
    if levels.is_empty() {
        object.contains_key("default")
    } else {
        object.contains_key("default")
            || levels
                .iter()
                .all(|level| object.contains_key(level.as_str()))
    }
}

/// 现有价格明细在新 `tier_scheme` 下的价格键校验（PATCH 仅改档位未提供 items 时使用）。
pub fn existing_item_maps_valid(prices: &Value, cost_prices: &Value, levels: &[String]) -> bool {
    price_map_is_valid(prices, levels) && price_map_is_valid(cost_prices, levels)
}

fn cost_prices_normalized(value: Option<&Value>, levels: &[String]) -> Option<Value> {
    match value {
        None => Some(json!({"default": 0})),
        Some(Value::Object(object)) if object.is_empty() => Some(json!({"default": 0})),
        Some(value) if price_map_is_valid(value, levels) => Some(value.clone()),
        Some(_) => None,
    }
}

pub fn validate_items(
    items: &[ModelPriceItemInput],
    levels: &[String],
) -> Option<Vec<ValidatedPriceItem>> {
    if items.is_empty() || items.len() > 200 {
        return None;
    }
    let mut seen = HashSet::new();
    let mut validated = Vec::with_capacity(items.len());
    for item in items {
        if item.item_code.is_empty()
            || item.item_code.len() > 128
            || !seen.insert(item.item_code.clone())
        {
            return None;
        }
        let per_units = item.per_units.unwrap_or(DEFAULT_PER_UNITS);
        if !per_units_is_valid(per_units) {
            return None;
        }
        let prices = item.prices.as_ref()?;
        if !price_map_is_valid(prices, levels) {
            return None;
        }
        let cost_prices = cost_prices_normalized(item.cost_prices.as_ref(), levels)?;
        let cost_mode = item.cost_mode.as_deref().unwrap_or("computed").to_owned();
        if !matches!(cost_mode.as_str(), "computed" | "mapped") {
            return None;
        }
        let cost_mapping = match item.cost_mapping.as_ref() {
            Some(value) => value.clone(),
            None => json!({}),
        };
        if !cost_mapping.is_object() {
            return None;
        }
        if cost_mode == "mapped" && !mapping_validation::cost_mapping_is_valid(&cost_mapping) {
            return None;
        }
        let status = item.status.as_deref().unwrap_or("active").to_owned();
        if !matches!(status.as_str(), "active" | "disabled") {
            return None;
        }
        validated.push(ValidatedPriceItem {
            item_code: item.item_code.clone(),
            per_units,
            prices: prices.clone(),
            cost_prices,
            cost_mode,
            cost_mapping,
            status,
        });
    }
    Some(validated)
}

pub fn default_tier_scheme() -> Value {
    json!({"levels": []})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(value: Value) -> Result<ModelPriceItemInput, serde_json::Error> {
        serde_json::from_value(value)
    }

    #[test]
    fn currency_and_price_boundaries() {
        assert!(currency_is_valid("USD"));
        assert!(currency_is_valid("CNY"));
        assert!(!currency_is_valid("usd"));
        assert!(!currency_is_valid("EUR"));
        assert!(!currency_is_valid("JPY"));
        assert!(!currency_is_valid("US"));
        assert!(!currency_is_valid("USDT"));
        assert!(!currency_is_valid(""));
        assert!(price_is_valid(0));
        assert!(price_is_valid(MAX_PRICE_MICRO));
        assert!(!price_is_valid(-1));
        assert!(!price_is_valid(MAX_PRICE_MICRO + 1));
        assert!(per_units_is_valid(1));
        assert!(per_units_is_valid(MAX_PER_UNITS));
        assert!(!per_units_is_valid(0));
        assert!(!per_units_is_valid(MAX_PER_UNITS + 1));
        assert_eq!(currency_or_default(None), "CNY");
        assert_eq!(default_tier_scheme(), json!({"levels": []}));
    }

    #[test]
    fn tier_scheme_rules() {
        assert!(tier_scheme_is_valid(&json!({"levels": []})));
        assert!(tier_scheme_is_valid(&json!({
            "levels": [
                {"key": "base", "when": {"context": "<=272000"}},
                {"key": "long", "when": {}}
            ]
        })));
        assert!(tier_scheme_is_valid(&json!({
            "dimensions": {
                "pixels": {"mode": "product", "paths": ["response.width", "response.height"], "fallback": "usage.output_tokens*256"},
                "resolution": {"mode": "path", "path": "request.resolution"}
            },
            "levels": [
                {"key": "low", "when": {"pixels": 1000000, "resolution": "720P", "service_tier": "in[standard,priority]"}},
                {"key": "default", "when": {}}
            ]
        })));
        assert!(!tier_scheme_is_valid(
            &json!({"levels": [{"key": "base", "when": {"context": "<=1"}}]})
        ));
        assert!(!tier_scheme_is_valid(&json!({"levels": [
            {"key": "a", "when": {}},
            {"key": "a", "when": {}}
        ]})));
        assert!(!tier_scheme_is_valid(&json!({"levels": [
            {"key": "a", "when": {"unknown": 1}},
            {"key": "default", "when": {}}
        ]})));
        assert!(!tier_scheme_is_valid(&json!({"levels": [
            {"key": "a", "when": {"context": "abc"}},
            {"key": "default", "when": {}}
        ]})));
        assert!(!tier_scheme_is_valid(&json!({"levels": [
            {"key": "a", "when": {"context": 1, "extra": 1}},
            {"key": "default", "when": {}}
        ]})));
        assert!(!tier_scheme_is_valid(
            &json!({"levels": [{"key": "a", "when": {}}], "extra": 1})
        ));
        assert!(!tier_scheme_is_valid(
            &json!({"dimensions": {"pixels": {"mode": "bad"}}, "levels": []})
        ));
        assert!(!tier_scheme_is_valid(&json!({"levels": [{"key": "a"}]})));
        assert_eq!(
            level_keys(
                &json!({"levels": [{"key": "base", "when": {}}, {"key": "long", "when": {}}]})
            ),
            vec!["base".to_owned(), "long".to_owned()]
        );
    }

    #[test]
    fn schedule_rules() {
        assert!(schedule_is_valid(&json!({})));
        assert!(schedule_is_valid(&json!({
            "timezone": "Asia/Shanghai",
            "holiday_calendar": "CN",
            "rules": [
                {"key": "peak", "when": {"days": "mon-fri", "time": ["09:00-12:00", "14:00-18:00"], "holiday": "exclude"}, "multiplier_bp": 10000},
                {"key": "offpeak", "when": {}, "multiplier_bp": 5000, "applies_to": "both"}
            ]
        })));
        assert!(schedule_is_valid(&json!({
            "rules": [
                {"when": {"days": ["sat", "sun"], "time": "22:00-06:00"}, "multiplier_bp": 5000, "applies_to": "sale"},
                {"when": {}, "multiplier_bp": 10000}
            ]
        })));
        assert!(schedule_is_valid(&json!({
            "rules": [{"when": {"days": ["sat", "sun"], "time": "22:00-06:00"}, "multiplier_bp": 5000, "applies_to": "sale"}]
        })));
        assert!(schedule_is_valid(
            &json!({"rules": [{"when": {"days": "mon-fri"}, "multiplier_bp": 10000}]})
        ));
        assert!(schedule_is_valid(&json!({
            "rules": [
                {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000},
                {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
            ]
        })));
        assert!(schedule_is_valid(
            &json!({"rules": [{"when": {}, "multiplier_bp": 10000}]})
        ));
        assert!(!schedule_is_valid(
            &json!({"rules": [{"when": {}, "multiplier_bp": 1000001}]})
        ));
        assert!(!schedule_is_valid(
            &json!({"rules": [{"when": {}, "multiplier_bp": -1}]})
        ));
        assert!(!schedule_is_valid(
            &json!({"rules": [{"when": {"days": "mon"}, "multiplier_bp": 1}, {"when": {}, "multiplier_bp": 2, "applies_to": "other"}]})
        ));
        assert!(!schedule_is_valid(
            &json!({"rules": [{"when": {"time": "25:00-01:00"}, "multiplier_bp": 1}, {"when": {}, "multiplier_bp": 2}]})
        ));
        assert!(!schedule_is_valid(
            &json!({"rules": [{"when": {"holiday": "always"}, "multiplier_bp": 1}, {"when": {}, "multiplier_bp": 2}]})
        ));
        assert!(!schedule_is_valid(&json!({"timezone": "", "rules": []})));
        assert!(!schedule_is_valid(&json!({"unknown": 1})));
    }

    #[test]
    fn item_validation_and_cover_rules() {
        let none_levels: Vec<String> = vec![];
        let levels = vec!["base".to_owned(), "long".to_owned()];

        let ok = item(json!({
            "item_code": "text_input",
            "prices": {"default": 2500000},
            "cost_prices": {"default": 1000000}
        }))
        .unwrap();
        let validated = validate_items(std::slice::from_ref(&ok), &none_levels).unwrap();
        assert_eq!(validated[0].per_units, 1_000_000);
        assert_eq!(validated[0].cost_mode, "computed");
        assert_eq!(validated[0].status, "active");

        let per_level = item(json!({
            "item_code": "text_input",
            "per_units": 1000000,
            "prices": {"base": 2500000, "long": 5000000},
            "cost_prices": {"default": 0},
            "status": "disabled"
        }))
        .unwrap();
        assert!(validate_items(&[per_level], &levels).is_some());

        assert!(validate_items(std::slice::from_ref(&ok), &levels).is_some());
        let missing_level = item(json!({
            "item_code": "text_input",
            "prices": {"base": 1}
        }))
        .unwrap();
        assert!(validate_items(&[missing_level], &levels).is_none());
        let missing_default = item(json!({
            "item_code": "text_input",
            "prices": {"base": 1}
        }))
        .unwrap();
        assert!(validate_items(&[missing_default], &none_levels).is_none());

        let duplicates = vec![ok.clone(), ok.clone()];
        assert!(validate_items(&duplicates, &none_levels).is_none());
        assert!(validate_items(&[], &none_levels).is_none());

        let negative = item(json!({"item_code": "text_input", "prices": {"default": -1}})).unwrap();
        assert!(validate_items(&[negative], &none_levels).is_none());
        let too_big =
            item(json!({"item_code": "text_input", "prices": {"default": MAX_PRICE_MICRO + 1}}))
                .unwrap();
        assert!(validate_items(&[too_big], &none_levels).is_none());
        let float_price =
            item(json!({"item_code": "text_input", "prices": {"default": 1.5}})).unwrap();
        assert!(validate_items(&[float_price], &none_levels).is_none());
        let bad_units =
            item(json!({"item_code": "text_input", "per_units": 0, "prices": {"default": 0}}))
                .unwrap();
        assert!(validate_items(&[bad_units], &none_levels).is_none());
        let unknown_key = item(json!({"item_code": "text_input", "prices": {"other": 0}})).unwrap();
        assert!(validate_items(&[unknown_key], &none_levels).is_none());

        let mapped_ok = item(json!({
            "item_code": "text_input",
            "prices": {"default": 1},
            "cost_mode": "mapped",
            "cost_mapping": {"sources": [{"paths": ["usage.cost"], "sign": 1}], "currency": "USD"}
        }))
        .unwrap();
        assert!(validate_items(&[mapped_ok], &none_levels).is_some());
        let mapped_missing = item(json!({
            "item_code": "text_input",
            "prices": {"default": 1},
            "cost_mode": "mapped"
        }))
        .unwrap();
        assert!(validate_items(&[mapped_missing], &none_levels).is_none());
        let bad_mode =
            item(json!({"item_code": "text_input", "prices": {"default": 1}, "cost_mode": "x"}))
                .unwrap();
        assert!(validate_items(&[bad_mode], &none_levels).is_none());
        assert!(item(json!({"item_code": "x", "prices": {"default": 1}, "extra": 1})).is_err());
    }
}
