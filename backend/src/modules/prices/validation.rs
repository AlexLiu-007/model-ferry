use serde_json::Value;

pub const DEFAULT_CURRENCY: &str = "USD";
pub const DEFAULT_PRICE_MICRO: i64 = 0;
pub const MAX_PRICE_MICRO: i64 = 1_000_000_000_000;
pub const MAX_TIERS: usize = 10;

pub fn currency_or_default(currency: Option<&str>) -> &str {
    currency.unwrap_or(DEFAULT_CURRENCY)
}

pub fn price_or_default(value: Option<i64>) -> i64 {
    value.unwrap_or(DEFAULT_PRICE_MICRO)
}

pub fn currency_is_valid(currency: &str) -> bool {
    currency.len() == 3 && currency.chars().all(|value| value.is_ascii_uppercase())
}

pub fn price_is_valid(value: i64) -> bool {
    (0..=MAX_PRICE_MICRO).contains(&value)
}

pub fn tiers_is_valid(tiers: &Value) -> bool {
    let Some(items) = tiers.as_array() else {
        return false;
    };
    if items.len() > MAX_TIERS {
        return false;
    }
    items.iter().all(|item| {
        item.as_object().is_some_and(|object| {
            object
                .values()
                .all(|value| value.is_string() || value.is_number() || value.is_boolean())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn model_price_currency_boundaries() {
        assert!(currency_is_valid("USD"));
        assert!(currency_is_valid("CNY"));
        assert!(currency_is_valid("EUR"));
        assert!(!currency_is_valid("usd"));
        assert!(!currency_is_valid("US"));
        assert!(!currency_is_valid("USDT"));
        assert!(!currency_is_valid("U1D"));
        assert!(!currency_is_valid(""));
    }

    #[test]
    fn model_price_integer_boundaries() {
        assert!(price_is_valid(0));
        assert!(price_is_valid(2_500_000));
        assert!(price_is_valid(MAX_PRICE_MICRO));
        assert!(!price_is_valid(-1));
        assert!(!price_is_valid(MAX_PRICE_MICRO + 1));
    }

    #[test]
    fn model_price_tiers_structure() {
        assert!(tiers_is_valid(&json!([])));
        assert!(tiers_is_valid(&json!([
            {"max_input_tokens": 128000, "sale_input_per_million": 1500000},
            {"label": "long", "enabled": true}
        ])));
        assert!(tiers_is_valid(&json!([{}])));
        assert!(tiers_is_valid(&Value::Array(
            (0..MAX_TIERS).map(|_| json!({"k": 1})).collect()
        )));
        assert!(!tiers_is_valid(&Value::Array(
            (0..MAX_TIERS + 1).map(|_| json!({"k": 1})).collect()
        )));
        assert!(!tiers_is_valid(&json!({"max_input_tokens": 128000})));
        assert!(!tiers_is_valid(&json!(["not-an-object"])));
        assert!(!tiers_is_valid(&json!([{"nested": {"a": 1}}])));
        assert!(!tiers_is_valid(&json!([{"list": [1, 2]}])));
        assert!(!tiers_is_valid(&json!([{"empty": null}])));
        assert!(!tiers_is_valid(&json!(null)));
    }

    #[test]
    fn model_price_defaults_when_fields_absent() {
        assert_eq!(currency_or_default(None), "USD");
        assert_eq!(currency_or_default(Some("CNY")), "CNY");
        assert_eq!(price_or_default(None), 0);
        assert_eq!(price_or_default(Some(2_500_000)), 2_500_000);
    }
}
