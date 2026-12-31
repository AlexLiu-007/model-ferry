use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::FromRow;
use uuid::Uuid;

pub const KEY_PLATFORM_NAME: &str = "platform_name";
pub const KEY_PORTAL_REGISTRATION_ENABLED: &str = "portal_registration_enabled";
pub const KEY_PORTAL_INVITE_ENABLED: &str = "portal_invite_enabled";
pub const KEY_FX_MARKUP: &str = "fx_markup";
pub const KEY_FX_PROVIDER_URL: &str = "fx_provider_url";
pub const KEY_FX_REFRESH_SECONDS: &str = "fx_refresh_seconds";
pub const KEY_FX_STALE_SECONDS: &str = "fx_stale_seconds";
pub const KEY_FX_MANUAL_RATES: &str = "fx_manual_rates";
pub const KEY_PLATFORM_RATE_LIMIT_ENABLED: &str = "platform_rate_limit_enabled";
pub const KEY_PLATFORM_DEFAULT_RPM_LIMIT: &str = "platform_default_rpm_limit";
pub const KEY_PLATFORM_DEFAULT_TPM_LIMIT: &str = "platform_default_tpm_limit";
pub const KEY_RECHARGE_ACCOUNT_NAME: &str = "recharge_account_name";
pub const KEY_RECHARGE_BANK_NAME: &str = "recharge_bank_name";
pub const KEY_RECHARGE_ACCOUNT_NUMBER: &str = "recharge_account_number";
pub const KEY_RECHARGE_INSTRUCTIONS: &str = "recharge_instructions";

pub const DEFAULT_PLATFORM_NAME: &str = "模渡";
pub const DEFAULT_FX_PROVIDER_URL: &str = "https://open.er-api.com/v6/latest/USD";
pub const MAX_PLATFORM_NAME_CHARS: usize = 64;
pub const MAX_URL_CHARS: usize = 255;
pub const MIN_FX_REFRESH_SECONDS: i64 = 60;
pub const DEFAULT_FX_REFRESH_SECONDS: i64 = 600;
pub const DEFAULT_FX_STALE_SECONDS: i64 = 3600;
pub const MAX_FX_MARKUP_BP: i64 = 100_000;
pub const DEFAULT_PLATFORM_RPM_LIMIT: i64 = 100;
pub const DEFAULT_PLATFORM_TPM_LIMIT: i64 = 1_000_000;
pub const MAX_PLATFORM_RPM_LIMIT: i64 = 1_000_000;
pub const MAX_PLATFORM_TPM_LIMIT: i64 = 1_000_000_000;
pub const MAX_RECHARGE_ACCOUNT_NAME_CHARS: usize = 64;
pub const MAX_RECHARGE_BANK_NAME_CHARS: usize = 128;
pub const MAX_RECHARGE_ACCOUNT_NUMBER_CHARS: usize = 64;
pub const MAX_RECHARGE_INSTRUCTIONS_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Text,
    Bool,
    Int,
    Json,
}

impl SettingKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "string",
            Self::Bool => "boolean",
            Self::Int => "int",
            Self::Json => "json",
        }
    }
}

#[derive(Clone, Copy)]
pub struct SettingDefinition {
    pub key: &'static str,
    pub kind: SettingKind,
    pub default_value: fn() -> Value,
    pub description: &'static str,
}

/// 白名单顺序即 `GET /settings` 返回顺序。
pub const DEFINITIONS: [SettingDefinition; 15] = [
    SettingDefinition {
        key: KEY_PLATFORM_NAME,
        kind: SettingKind::Text,
        default_value: default_platform_name,
        description: "平台显示名称，1~64 个字符，默认「模渡」",
    },
    SettingDefinition {
        key: KEY_PORTAL_REGISTRATION_ENABLED,
        kind: SettingKind::Bool,
        default_value: default_true,
        description: "门户注册开关，false 时租户/成员注册返回 403 registration_disabled",
    },
    SettingDefinition {
        key: KEY_PORTAL_INVITE_ENABLED,
        kind: SettingKind::Bool,
        default_value: default_true,
        description: "租户成员邀请开关，false 时创建邀请返回 403 invites_disabled",
    },
    SettingDefinition {
        key: KEY_FX_MARKUP,
        kind: SettingKind::Json,
        default_value: default_fx_markup,
        description:
            "汇率换算成本加价（万分比），JSON：{\"default_bp\":200,\"by_currency\":{}}，bp 0~100000",
    },
    SettingDefinition {
        key: KEY_FX_PROVIDER_URL,
        kind: SettingKind::Text,
        default_value: default_fx_provider_url,
        description: "实时汇率源 URL，空或 http(s) 地址，最长 255 个字符；默认 https://open.er-api.com/v6/latest/USD（免费 USD 基准 rates JSON）",
    },
    SettingDefinition {
        key: KEY_FX_REFRESH_SECONDS,
        kind: SettingKind::Int,
        default_value: default_fx_refresh_seconds,
        description: "汇率自动抓取周期（秒），不小于 60，默认 600",
    },
    SettingDefinition {
        key: KEY_FX_STALE_SECONDS,
        kind: SettingKind::Int,
        default_value: default_fx_stale_seconds,
        description: "汇率过期告警阈值（秒），不小于刷新周期，默认 3600",
    },
    SettingDefinition {
        key: KEY_FX_MANUAL_RATES,
        kind: SettingKind::Json,
        default_value: default_fx_manual_rates,
        description: "手动覆盖汇率，JSON：币种（3 位大写）-> 正数汇率，优先于自动抓取，默认 {}",
    },
    SettingDefinition {
        key: KEY_PLATFORM_RATE_LIMIT_ENABLED,
        kind: SettingKind::Bool,
        default_value: default_true,
        description: "平台默认限流开关；true 时未配置租户级 RPM/TPM 的租户使用平台默认限流",
    },
    SettingDefinition {
        key: KEY_PLATFORM_DEFAULT_RPM_LIMIT,
        kind: SettingKind::Int,
        default_value: default_platform_rpm_limit,
        description: "平台默认每分钟请求数（RPM），1~1000000，默认 100",
    },
    SettingDefinition {
        key: KEY_PLATFORM_DEFAULT_TPM_LIMIT,
        kind: SettingKind::Int,
        default_value: default_platform_tpm_limit,
        description: "平台默认每分钟 Token 数（TPM），1~1000000000，默认 1000000",
    },
    SettingDefinition {
        key: KEY_RECHARGE_ACCOUNT_NAME,
        kind: SettingKind::Text,
        default_value: default_empty_text,
        description: "充值收款户名，0~64 个字符，默认空字符串",
    },
    SettingDefinition {
        key: KEY_RECHARGE_BANK_NAME,
        kind: SettingKind::Text,
        default_value: default_empty_text,
        description: "充值收款开户行，0~128 个字符，默认空字符串",
    },
    SettingDefinition {
        key: KEY_RECHARGE_ACCOUNT_NUMBER,
        kind: SettingKind::Text,
        default_value: default_empty_text,
        description: "充值收款账号，0~64 个字符，默认空字符串",
    },
    SettingDefinition {
        key: KEY_RECHARGE_INSTRUCTIONS,
        kind: SettingKind::Text,
        default_value: default_empty_text,
        description: "充值说明文案，0~500 个字符，默认空字符串",
    },
];

fn default_platform_name() -> Value {
    Value::String(DEFAULT_PLATFORM_NAME.to_owned())
}

fn default_true() -> Value {
    Value::Bool(true)
}

fn default_fx_markup() -> Value {
    json!({"default_bp": 200, "by_currency": {}})
}

fn default_fx_provider_url() -> Value {
    Value::String(DEFAULT_FX_PROVIDER_URL.to_owned())
}

fn default_fx_refresh_seconds() -> Value {
    Value::Number(DEFAULT_FX_REFRESH_SECONDS.into())
}

fn default_fx_stale_seconds() -> Value {
    Value::Number(DEFAULT_FX_STALE_SECONDS.into())
}

fn default_fx_manual_rates() -> Value {
    json!({})
}

fn default_platform_rpm_limit() -> Value {
    Value::Number(DEFAULT_PLATFORM_RPM_LIMIT.into())
}

fn default_platform_tpm_limit() -> Value {
    Value::Number(DEFAULT_PLATFORM_TPM_LIMIT.into())
}

fn default_empty_text() -> Value {
    Value::String(String::new())
}

pub fn definition(key: &str) -> Option<SettingDefinition> {
    DEFINITIONS.iter().copied().find(|item| item.key == key)
}

pub fn default_value(key: &str) -> Option<Value> {
    definition(key).map(|item| (item.default_value)())
}

/// PATCH 请求体：`{"values": {"<key>": <json>}}`，只传需要修改的键；未知键/类型错/空串与越界均 400。
#[derive(Debug, Deserialize)]
pub struct UpdateSettingsRequest {
    pub values: Map<String, Value>,
}

#[derive(Debug, PartialEq)]
pub enum SettingValue {
    Text(String),
    Bool(bool),
    Int(i64),
    Json(Value),
}

impl SettingValue {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Text(value) => Value::String(value.clone()),
            Self::Bool(value) => Value::Bool(*value),
            Self::Int(value) => Value::Number((*value).into()),
            Self::Json(value) => value.clone(),
        }
    }
}

fn currency_key_is_valid(value: &str) -> bool {
    value.len() == 3 && value.chars().all(|ch| ch.is_ascii_uppercase())
}

fn fx_markup_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if object.is_empty()
        || object
            .keys()
            .any(|key| !matches!(key.as_str(), "default_bp" | "by_currency"))
    {
        return false;
    }
    if let Some(default_bp) = object.get("default_bp") {
        if !default_bp
            .as_i64()
            .is_some_and(|bp| (0..=MAX_FX_MARKUP_BP).contains(&bp))
        {
            return false;
        }
    }
    if let Some(by_currency) = object.get("by_currency") {
        let Some(by_currency) = by_currency.as_object() else {
            return false;
        };
        for (currency, bp) in by_currency {
            if !currency_key_is_valid(currency)
                || !bp
                    .as_i64()
                    .is_some_and(|value| (0..=MAX_FX_MARKUP_BP).contains(&value))
            {
                return false;
            }
        }
    }
    true
}

fn fx_manual_rates_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    object.iter().all(|(currency, rate)| {
        currency_key_is_valid(currency)
            && rate
                .as_f64()
                .is_some_and(|number| number.is_finite() && number > 0.0)
    })
}

fn provider_url_is_valid(raw: &str) -> bool {
    if raw.is_empty() {
        return true;
    }
    if raw.chars().count() > MAX_URL_CHARS || raw.chars().any(char::is_whitespace) {
        return false;
    }
    raw.starts_with("http://") || raw.starts_with("https://")
}

fn recharge_text_max_chars(key: &str) -> Option<usize> {
    match key {
        KEY_RECHARGE_ACCOUNT_NAME => Some(MAX_RECHARGE_ACCOUNT_NAME_CHARS),
        KEY_RECHARGE_BANK_NAME => Some(MAX_RECHARGE_BANK_NAME_CHARS),
        KEY_RECHARGE_ACCOUNT_NUMBER => Some(MAX_RECHARGE_ACCOUNT_NUMBER_CHARS),
        KEY_RECHARGE_INSTRUCTIONS => Some(MAX_RECHARGE_INSTRUCTIONS_CHARS),
        _ => None,
    }
}

fn validate_value(key: &str, kind: SettingKind, value: &Value) -> Option<SettingValue> {
    match kind {
        SettingKind::Text if key == KEY_FX_PROVIDER_URL => {
            let raw = value.as_str()?.trim();
            if !provider_url_is_valid(raw) {
                return None;
            }
            Some(SettingValue::Text(raw.to_owned()))
        }
        SettingKind::Text if recharge_text_max_chars(key).is_some() => {
            let max = recharge_text_max_chars(key)?;
            let raw = value.as_str()?.trim();
            if raw.chars().count() > max {
                return None;
            }
            Some(SettingValue::Text(raw.to_owned()))
        }
        SettingKind::Text => {
            let raw = value.as_str()?.trim();
            let length = raw.chars().count();
            if length == 0 || length > MAX_PLATFORM_NAME_CHARS {
                return None;
            }
            Some(SettingValue::Text(raw.to_owned()))
        }
        SettingKind::Bool => Some(SettingValue::Bool(value.as_bool()?)),
        SettingKind::Int => {
            let number = value.as_i64()?;
            match key {
                KEY_FX_REFRESH_SECONDS if number < MIN_FX_REFRESH_SECONDS => None,
                KEY_FX_STALE_SECONDS if number < MIN_FX_REFRESH_SECONDS => None,
                KEY_PLATFORM_DEFAULT_RPM_LIMIT
                    if !(1..=MAX_PLATFORM_RPM_LIMIT).contains(&number) =>
                {
                    None
                }
                KEY_PLATFORM_DEFAULT_TPM_LIMIT
                    if !(1..=MAX_PLATFORM_TPM_LIMIT).contains(&number) =>
                {
                    None
                }
                _ => Some(SettingValue::Int(number)),
            }
        }
        SettingKind::Json => match key {
            KEY_FX_MARKUP if fx_markup_is_valid(value) => {
                let object = value.as_object()?;
                let default_bp = object
                    .get("default_bp")
                    .cloned()
                    .unwrap_or_else(|| json!(200));
                let by_currency = object
                    .get("by_currency")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                Some(SettingValue::Json(
                    json!({"default_bp": default_bp, "by_currency": by_currency}),
                ))
            }
            KEY_FX_MANUAL_RATES if fx_manual_rates_is_valid(value) => {
                Some(SettingValue::Json(value.clone()))
            }
            _ => None,
        },
    }
}

/// 校验并归一化 PATCH 值（按白名单顺序返回）；任一非法（未知键、类型错、空/越界）返回 `None`。
pub fn validate_patch(values: &Map<String, Value>) -> Option<Vec<(&'static str, SettingValue)>> {
    if values.is_empty() || values.keys().any(|key| definition(key).is_none()) {
        return None;
    }
    let mut validated = Vec::with_capacity(values.len());
    for item in DEFINITIONS {
        let Some(value) = values.get(item.key) else {
            continue;
        };
        let value = validate_value(item.key, item.kind, value)?;
        validated.push((item.key, value));
    }
    Some(validated)
}

#[derive(Debug, FromRow)]
pub struct SettingRow {
    pub key: String,
    pub value: Value,
    pub updated_by: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct SettingItem {
    pub key: &'static str,
    pub value: Value,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub description: &'static str,
    pub default_value: Value,
    pub updated_by: Option<Uuid>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct SettingsResponse {
    pub items: Vec<SettingItem>,
}

/// 合并数据库行与默认值：未落库的键返回默认值与 `updated_at: null`。
pub fn build_response(rows: &[SettingRow]) -> SettingsResponse {
    let items = DEFINITIONS
        .iter()
        .map(|item| {
            let row = rows.iter().find(|row| row.key == item.key);
            SettingItem {
                key: item.key,
                value: row
                    .map(|row| row.value.clone())
                    .unwrap_or_else(|| (item.default_value)()),
                kind: item.kind.label(),
                description: item.description,
                default_value: (item.default_value)(),
                updated_by: row.and_then(|row| row.updated_by),
                updated_at: row.map(|row| row.updated_at),
            }
        })
        .collect();
    SettingsResponse { items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn definitions_cover_whitelist_in_order() {
        let keys: Vec<&str> = DEFINITIONS.iter().map(|item| item.key).collect();
        assert_eq!(
            keys,
            vec![
                KEY_PLATFORM_NAME,
                KEY_PORTAL_REGISTRATION_ENABLED,
                KEY_PORTAL_INVITE_ENABLED,
                KEY_FX_MARKUP,
                KEY_FX_PROVIDER_URL,
                KEY_FX_REFRESH_SECONDS,
                KEY_FX_STALE_SECONDS,
                KEY_FX_MANUAL_RATES,
                KEY_PLATFORM_RATE_LIMIT_ENABLED,
                KEY_PLATFORM_DEFAULT_RPM_LIMIT,
                KEY_PLATFORM_DEFAULT_TPM_LIMIT,
                KEY_RECHARGE_ACCOUNT_NAME,
                KEY_RECHARGE_BANK_NAME,
                KEY_RECHARGE_ACCOUNT_NUMBER,
                KEY_RECHARGE_INSTRUCTIONS,
            ]
        );
        assert_eq!(
            default_value(KEY_PLATFORM_NAME),
            Some(Value::String("模渡".to_owned()))
        );
        assert_eq!(
            default_value(KEY_PORTAL_REGISTRATION_ENABLED),
            Some(Value::Bool(true))
        );
        assert_eq!(
            default_value(KEY_PORTAL_INVITE_ENABLED),
            Some(Value::Bool(true))
        );
        assert_eq!(
            default_value(KEY_FX_MARKUP),
            Some(json!({"default_bp": 200, "by_currency": {}}))
        );
        assert_eq!(
            default_value(KEY_FX_PROVIDER_URL),
            Some(Value::String(
                "https://open.er-api.com/v6/latest/USD".to_owned()
            ))
        );
        assert_eq!(default_value(KEY_FX_REFRESH_SECONDS), Some(json!(600)));
        assert_eq!(default_value(KEY_FX_STALE_SECONDS), Some(json!(3600)));
        assert_eq!(default_value(KEY_FX_MANUAL_RATES), Some(json!({})));
        assert_eq!(
            default_value(KEY_PLATFORM_RATE_LIMIT_ENABLED),
            Some(Value::Bool(true))
        );
        assert_eq!(
            default_value(KEY_PLATFORM_DEFAULT_RPM_LIMIT),
            Some(json!(100))
        );
        assert_eq!(
            default_value(KEY_PLATFORM_DEFAULT_TPM_LIMIT),
            Some(json!(1_000_000))
        );
        assert_eq!(
            default_value(KEY_RECHARGE_ACCOUNT_NAME),
            Some(Value::String(String::new()))
        );
        assert_eq!(
            default_value(KEY_RECHARGE_BANK_NAME),
            Some(Value::String(String::new()))
        );
        assert_eq!(
            default_value(KEY_RECHARGE_ACCOUNT_NUMBER),
            Some(Value::String(String::new()))
        );
        assert_eq!(
            default_value(KEY_RECHARGE_INSTRUCTIONS),
            Some(Value::String(String::new()))
        );
        assert_eq!(
            definition(KEY_PLATFORM_NAME).unwrap().kind.label(),
            "string"
        );
        assert_eq!(
            definition(KEY_PORTAL_INVITE_ENABLED).unwrap().kind.label(),
            "boolean"
        );
        assert_eq!(
            definition(KEY_FX_REFRESH_SECONDS).unwrap().kind.label(),
            "int"
        );
        assert_eq!(definition(KEY_FX_MARKUP).unwrap().kind.label(), "json");
        assert!(definition("unknown_key").is_none());
    }

    #[test]
    fn validate_patch_rejects_unknown_types_and_ranges() {
        assert!(validate_patch(&Map::new()).is_none());
        assert!(validate_patch(&patch(json!({"unknown_key": 1}))).is_none());
        assert!(validate_patch(&patch(json!({"platform_name": "   "}))).is_none());
        assert!(validate_patch(&patch(json!({"platform_name": "x".repeat(65)}))).is_none());
        assert!(validate_patch(&patch(json!({"portal_registration_enabled": "yes"}))).is_none());

        // fx_markup
        assert!(validate_patch(&patch(json!({"fx_markup": {}}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_markup": {"default_bp": -1}}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_markup": {"default_bp": 100001}}))).is_none());
        assert!(
            validate_patch(&patch(json!({"fx_markup": {"by_currency": {"usd": 1}}}))).is_none()
        );
        assert!(
            validate_patch(&patch(json!({"fx_markup": {"by_currency": {"USD": -1}}}))).is_none()
        );
        assert!(validate_patch(&patch(json!({"fx_markup": {"extra": 1}}))).is_none());
        let markup = validate_patch(&patch(json!({
            "fx_markup": {"default_bp": 200, "by_currency": {"USD": 300}}
        })))
        .unwrap();
        assert_eq!(
            markup,
            vec![(
                KEY_FX_MARKUP,
                SettingValue::Json(json!({"default_bp": 200, "by_currency": {"USD": 300}}))
            )]
        );
        let partial_markup = validate_patch(&patch(json!({
            "fx_markup": {"by_currency": {"USD": 300}}
        })))
        .unwrap();
        assert_eq!(
            partial_markup,
            vec![(
                KEY_FX_MARKUP,
                SettingValue::Json(json!({"default_bp": 200, "by_currency": {"USD": 300}}))
            )]
        );

        // fx_provider_url
        assert!(validate_patch(&patch(json!({"fx_provider_url": "ftp://x"}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_provider_url": "https://a b"}))).is_none());
        assert!(validate_patch(&patch(
            json!({"fx_provider_url": format!("https://{}", "a".repeat(260))})
        ))
        .is_none());
        let url = validate_patch(&patch(
            json!({"fx_provider_url": "  https://fx.example.com/api  "}),
        ))
        .unwrap();
        assert_eq!(
            url,
            vec![(
                KEY_FX_PROVIDER_URL,
                SettingValue::Text("https://fx.example.com/api".to_owned())
            )]
        );
        let empty_url = validate_patch(&patch(json!({"fx_provider_url": ""}))).unwrap();
        assert_eq!(
            empty_url,
            vec![(KEY_FX_PROVIDER_URL, SettingValue::Text(String::new()))]
        );

        // ints
        assert!(validate_patch(&patch(json!({"fx_refresh_seconds": 59}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_refresh_seconds": "600"}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_stale_seconds": 59}))).is_none());
        assert!(validate_patch(&patch(json!({"platform_default_rpm_limit": 0}))).is_none());
        assert!(validate_patch(&patch(json!({"platform_default_rpm_limit": 1_000_001}))).is_none());
        assert!(validate_patch(&patch(json!({"platform_default_tpm_limit": 0}))).is_none());
        assert!(
            validate_patch(&patch(json!({"platform_default_tpm_limit": 1_000_000_001}))).is_none()
        );
        assert!(validate_patch(&patch(json!({"platform_rate_limit_enabled": "on"}))).is_none());
        assert!(validate_patch(&patch(json!({
            "platform_rate_limit_enabled": false,
            "platform_default_rpm_limit": 200,
            "platform_default_tpm_limit": 2_000_000
        })))
        .is_some());
        let ints = validate_patch(&patch(json!({
            "fx_refresh_seconds": 120,
            "fx_stale_seconds": 3600
        })))
        .unwrap();
        assert_eq!(
            ints,
            vec![
                (KEY_FX_REFRESH_SECONDS, SettingValue::Int(120)),
                (KEY_FX_STALE_SECONDS, SettingValue::Int(3600)),
            ]
        );

        // fx_manual_rates
        assert!(validate_patch(&patch(json!({"fx_manual_rates": {"usd": 7.1}}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_manual_rates": {"USD": 0}}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_manual_rates": {"USD": -1}}))).is_none());
        assert!(validate_patch(&patch(json!({"fx_manual_rates": []}))).is_none());
        let manual = validate_patch(&patch(json!({"fx_manual_rates": {"USD": 7.1}}))).unwrap();
        assert_eq!(
            manual,
            vec![(KEY_FX_MANUAL_RATES, SettingValue::Json(json!({"USD": 7.1})))]
        );
        let manual_empty = validate_patch(&patch(json!({"fx_manual_rates": {}}))).unwrap();
        assert_eq!(
            manual_empty,
            vec![(KEY_FX_MANUAL_RATES, SettingValue::Json(json!({})))]
        );

        // 充值收款信息：允许空串、按字段上限校验、两端去空白。
        let empty_recharge = validate_patch(&patch(json!({
            "recharge_account_name": "",
            "recharge_bank_name": "   ",
            "recharge_account_number": "",
            "recharge_instructions": ""
        })))
        .unwrap();
        assert_eq!(
            empty_recharge,
            vec![
                (KEY_RECHARGE_ACCOUNT_NAME, SettingValue::Text(String::new())),
                (KEY_RECHARGE_BANK_NAME, SettingValue::Text(String::new())),
                (
                    KEY_RECHARGE_ACCOUNT_NUMBER,
                    SettingValue::Text(String::new())
                ),
                (KEY_RECHARGE_INSTRUCTIONS, SettingValue::Text(String::new())),
            ]
        );
        assert!(
            validate_patch(&patch(json!({"recharge_account_name": "名".repeat(65)}))).is_none()
        );
        assert!(validate_patch(&patch(json!({"recharge_bank_name": "行".repeat(129)}))).is_none());
        assert!(
            validate_patch(&patch(json!({"recharge_account_number": "1".repeat(65)}))).is_none()
        );
        assert!(
            validate_patch(&patch(json!({"recharge_instructions": "说".repeat(501)}))).is_none()
        );
        assert!(validate_patch(&patch(json!({
            "recharge_account_name": "  模渡科技  ",
            "recharge_bank_name": " 招商银行  ",
            "recharge_account_number": "6225 0000 0000 0000",
            "recharge_instructions": "请转账后上传凭证"
        })))
        .is_some());
        assert_eq!(
            validate_patch(&patch(json!({
                "recharge_bank_name": "招商银行".to_owned() + &"行".repeat(124)
            })))
            .unwrap(),
            vec![(
                KEY_RECHARGE_BANK_NAME,
                SettingValue::Text(format!("招商银行{}", "行".repeat(124)))
            )]
        );
        assert!(validate_patch(&patch(json!({
            "recharge_bank_name": "招商银行".to_owned() + &"行".repeat(125)
        })))
        .is_none());
        let recharge = validate_patch(&patch(json!({
            "recharge_account_name": "  模渡科技  ",
            "recharge_bank_name": "招商银行",
            "recharge_account_number": "6225 0000 0000 0000",
            "recharge_instructions": "请转账后上传凭证"
        })))
        .unwrap();
        assert_eq!(
            recharge,
            vec![
                (
                    KEY_RECHARGE_ACCOUNT_NAME,
                    SettingValue::Text("模渡科技".to_owned())
                ),
                (
                    KEY_RECHARGE_BANK_NAME,
                    SettingValue::Text("招商银行".to_owned())
                ),
                (
                    KEY_RECHARGE_ACCOUNT_NUMBER,
                    SettingValue::Text("6225 0000 0000 0000".to_owned())
                ),
                (
                    KEY_RECHARGE_INSTRUCTIONS,
                    SettingValue::Text("请转账后上传凭证".to_owned())
                ),
            ]
        );

        let valid = patch(json!({
            "platform_name": "  模渡测试  ",
            "portal_invite_enabled": false,
        }));
        assert_eq!(
            validate_patch(&valid).unwrap(),
            vec![
                (KEY_PLATFORM_NAME, SettingValue::Text("模渡测试".to_owned())),
                (KEY_PORTAL_INVITE_ENABLED, SettingValue::Bool(false)),
            ]
        );
    }

    #[test]
    fn build_response_falls_back_to_defaults() {
        let response = build_response(&[]);
        assert_eq!(response.items.len(), 15);
        assert_eq!(response.items[0].key, KEY_PLATFORM_NAME);
        assert_eq!(
            response.items[0].value,
            Value::String(DEFAULT_PLATFORM_NAME.to_owned())
        );
        assert_eq!(response.items[0].updated_at, None);
        assert_eq!(response.items[3].key, KEY_FX_MARKUP);
        assert_eq!(
            response.items[3].value,
            json!({"default_bp": 200, "by_currency": {}})
        );
        assert_eq!(
            response.items[4].value,
            json!("https://open.er-api.com/v6/latest/USD")
        );
        assert_eq!(response.items[5].value, json!(600));
        assert_eq!(response.items[6].value, json!(3600));
        assert_eq!(response.items[8].key, KEY_PLATFORM_RATE_LIMIT_ENABLED);
        assert_eq!(response.items[8].value, json!(true));
        assert_eq!(response.items[9].value, json!(100));
        assert_eq!(response.items[10].value, json!(1_000_000));
        assert_eq!(response.items[11].key, KEY_RECHARGE_ACCOUNT_NAME);
        assert_eq!(response.items[11].value, "");
        assert_eq!(response.items[12].key, KEY_RECHARGE_BANK_NAME);
        assert_eq!(response.items[12].value, "");
        assert_eq!(response.items[13].key, KEY_RECHARGE_ACCOUNT_NUMBER);
        assert_eq!(response.items[13].value, "");
        assert_eq!(response.items[14].key, KEY_RECHARGE_INSTRUCTIONS);
        assert_eq!(response.items[14].value, "");
        assert!(response
            .items
            .iter()
            .all(|item| item.default_value == item.value));
    }
}
