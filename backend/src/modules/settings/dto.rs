use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::FromRow;
use uuid::Uuid;

pub const KEY_PLATFORM_NAME: &str = "platform_name";
pub const KEY_PORTAL_REGISTRATION_ENABLED: &str = "portal_registration_enabled";
pub const KEY_PORTAL_INVITE_ENABLED: &str = "portal_invite_enabled";

pub const DEFAULT_PLATFORM_NAME: &str = "模渡";
pub const MAX_PLATFORM_NAME_CHARS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Text,
    Bool,
}

impl SettingKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "string",
            Self::Bool => "boolean",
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
pub const DEFINITIONS: [SettingDefinition; 3] = [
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
];

fn default_platform_name() -> Value {
    Value::String(DEFAULT_PLATFORM_NAME.to_owned())
}

fn default_true() -> Value {
    Value::Bool(true)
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
}

impl SettingValue {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Text(value) => Value::String(value.clone()),
            Self::Bool(value) => Value::Bool(*value),
        }
    }
}

/// 校验并归一化 PATCH 值（按白名单顺序返回）；任一非法（未知键、类型错、空/超长字符串）返回 `None`。
pub fn validate_patch(values: &Map<String, Value>) -> Option<Vec<(&'static str, SettingValue)>> {
    if values.is_empty() || values.keys().any(|key| definition(key).is_none()) {
        return None;
    }
    let mut validated = Vec::with_capacity(values.len());
    for item in DEFINITIONS {
        let Some(value) = values.get(item.key) else {
            continue;
        };
        let value = match item.kind {
            SettingKind::Text => {
                let raw = value.as_str()?.trim();
                let length = raw.chars().count();
                if length == 0 || length > MAX_PLATFORM_NAME_CHARS {
                    return None;
                }
                SettingValue::Text(raw.to_owned())
            }
            SettingKind::Bool => SettingValue::Bool(value.as_bool()?),
        };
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

    #[test]
    fn definitions_cover_whitelist_in_order() {
        let keys: Vec<&str> = DEFINITIONS.iter().map(|item| item.key).collect();
        assert_eq!(
            keys,
            vec![
                KEY_PLATFORM_NAME,
                KEY_PORTAL_REGISTRATION_ENABLED,
                KEY_PORTAL_INVITE_ENABLED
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
            definition(KEY_PLATFORM_NAME).unwrap().kind.label(),
            "string"
        );
        assert_eq!(
            definition(KEY_PORTAL_INVITE_ENABLED).unwrap().kind.label(),
            "boolean"
        );
        assert!(definition("unknown_key").is_none());
    }

    #[test]
    fn validate_patch_rejects_unknown_types_and_ranges() {
        let empty = Map::new();
        assert!(validate_patch(&empty).is_none());

        let unknown = json!({"unknown_key": 1}).as_object().unwrap().clone();
        assert!(validate_patch(&unknown).is_none());

        let blank = json!({"platform_name": "   "}).as_object().unwrap().clone();
        assert!(validate_patch(&blank).is_none());

        let too_long = json!({"platform_name": "x".repeat(65)})
            .as_object()
            .unwrap()
            .clone();
        assert!(validate_patch(&too_long).is_none());

        let wrong_bool = json!({"portal_registration_enabled": "yes"})
            .as_object()
            .unwrap()
            .clone();
        assert!(validate_patch(&wrong_bool).is_none());

        let valid = json!({
            "platform_name": "  模渡测试  ",
            "portal_invite_enabled": false,
        })
        .as_object()
        .unwrap()
        .clone();
        let validated = validate_patch(&valid).unwrap();
        assert_eq!(
            validated,
            vec![
                (KEY_PLATFORM_NAME, SettingValue::Text("模渡测试".to_owned())),
                (KEY_PORTAL_INVITE_ENABLED, SettingValue::Bool(false)),
            ]
        );
    }

    #[test]
    fn build_response_falls_back_to_defaults() {
        let response = build_response(&[]);
        assert_eq!(response.items.len(), 3);
        assert_eq!(response.items[0].key, KEY_PLATFORM_NAME);
        assert_eq!(
            response.items[0].value,
            Value::String(DEFAULT_PLATFORM_NAME.to_owned())
        );
        assert_eq!(response.items[0].updated_at, None);
        assert_eq!(response.items[1].value, Value::Bool(true));
        assert_eq!(response.items[2].value, Value::Bool(true));
        assert!(response
            .items
            .iter()
            .all(|item| item.default_value == item.value));
    }
}
