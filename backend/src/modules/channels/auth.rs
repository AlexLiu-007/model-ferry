use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const AUTH_TYPE_NONE: &str = "none";
pub const AUTH_TYPE_BEARER: &str = "bearer";
pub const AUTH_TYPE_API_KEY_HEADER: &str = "api_key_header";
pub const DEFAULT_BEARER_HEADER: &str = "Authorization";
pub const DEFAULT_BEARER_PREFIX: &str = "Bearer ";

pub const MAX_HEADER_NAME_CHARS: usize = 100;
pub const MAX_PREFIX_CHARS: usize = 64;
pub const MAX_EXTRA_ITEMS: usize = 20;
pub const MAX_EXTRA_NAME_CHARS: usize = 100;
pub const MAX_EXTRA_VALUE_CHARS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthPair {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AuthConfig {
    pub auth_type: String,
    pub auth_header_name: String,
    pub auth_value_prefix: String,
    pub extra_headers: Vec<AuthPair>,
}

impl AuthConfig {
    pub fn none() -> Self {
        Self {
            auth_type: AUTH_TYPE_NONE.to_owned(),
            auth_header_name: String::new(),
            auth_value_prefix: String::new(),
            extra_headers: Vec::new(),
        }
    }

    pub fn from_parts(
        auth_type: String,
        auth_header_name: Option<String>,
        auth_value_prefix: Option<String>,
        extra_headers: Value,
    ) -> Self {
        Self {
            auth_type,
            auth_header_name: auth_header_name.unwrap_or_default(),
            auth_value_prefix: auth_value_prefix.unwrap_or_default(),
            extra_headers: pairs_from_value(extra_headers),
        }
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            auth_type: AUTH_TYPE_BEARER.to_owned(),
            auth_header_name: DEFAULT_BEARER_HEADER.to_owned(),
            auth_value_prefix: DEFAULT_BEARER_PREFIX.to_owned(),
            extra_headers: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthConfigInput {
    #[serde(default)]
    pub auth_type: Option<String>,
    #[serde(default)]
    pub auth_header_name: Option<String>,
    #[serde(default)]
    pub auth_value_prefix: Option<String>,
    #[serde(default)]
    pub extra_headers: Vec<AuthPair>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthConfigError;

pub fn validate(input: &AuthConfigInput) -> Result<AuthConfig, AuthConfigError> {
    let auth_type = input.auth_type.as_deref().unwrap_or(AUTH_TYPE_BEARER);
    if !auth_type_is_valid(auth_type) {
        return Err(AuthConfigError);
    }
    let header = input
        .auth_header_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    if !header.is_empty() && !header_name_is_valid(header) {
        return Err(AuthConfigError);
    }
    if let Some(prefix) = input.auth_value_prefix.as_deref() {
        if !prefix_is_valid(prefix) {
            return Err(AuthConfigError);
        }
    }
    if !pairs_are_valid(&input.extra_headers) {
        return Err(AuthConfigError);
    }
    let (header_name, value_prefix) = match auth_type {
        AUTH_TYPE_NONE => (String::new(), String::new()),
        AUTH_TYPE_BEARER => (
            if header.is_empty() {
                DEFAULT_BEARER_HEADER.to_owned()
            } else {
                header.to_owned()
            },
            input
                .auth_value_prefix
                .as_deref()
                .unwrap_or(DEFAULT_BEARER_PREFIX)
                .to_owned(),
        ),
        _ => {
            if header.is_empty() {
                return Err(AuthConfigError);
            }
            (
                header.to_owned(),
                input.auth_value_prefix.clone().unwrap_or_default(),
            )
        }
    };
    Ok(AuthConfig {
        auth_type: auth_type.to_owned(),
        auth_header_name: header_name,
        auth_value_prefix: value_prefix,
        extra_headers: input.extra_headers.clone(),
    })
}

pub fn auth_type_is_valid(auth_type: &str) -> bool {
    matches!(
        auth_type,
        AUTH_TYPE_NONE | AUTH_TYPE_BEARER | AUTH_TYPE_API_KEY_HEADER
    )
}

pub fn header_name_is_valid(name: &str) -> bool {
    let length = name.chars().count();
    (1..=MAX_HEADER_NAME_CHARS).contains(&length) && name.chars().all(is_http_token_char)
}

pub fn prefix_is_valid(prefix: &str) -> bool {
    prefix.chars().count() <= MAX_PREFIX_CHARS && !prefix.chars().any(char::is_control)
}

pub fn extra_name_is_valid(name: &str) -> bool {
    let length = name.chars().count();
    (1..=MAX_EXTRA_NAME_CHARS).contains(&length) && !name.chars().any(char::is_control)
}

pub fn extra_value_is_valid(value: &str) -> bool {
    let length = value.chars().count();
    (1..=MAX_EXTRA_VALUE_CHARS).contains(&length) && !value.chars().any(char::is_control)
}

pub fn pairs_are_valid(pairs: &[AuthPair]) -> bool {
    if pairs.len() > MAX_EXTRA_ITEMS {
        return false;
    }
    let mut seen = std::collections::HashSet::with_capacity(pairs.len());
    pairs.iter().all(|pair| {
        extra_name_is_valid(&pair.name)
            && extra_value_is_valid(&pair.value)
            && seen.insert(pair.name.to_lowercase())
    })
}

pub fn non_empty(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn is_http_token_char(value: char) -> bool {
    value.is_ascii_alphanumeric()
        || matches!(
            value,
            '!' | '#'
                | '$'
                | '%'
                | '&'
                | '\''
                | '*'
                | '+'
                | '-'
                | '.'
                | '^'
                | '_'
                | '`'
                | '|'
                | '~'
        )
}

fn pairs_from_value(value: Value) -> Vec<AuthPair> {
    serde_json::from_value(value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input(value: Value) -> AuthConfigInput {
        serde_json::from_value(value).expect("auth config input")
    }

    #[test]
    fn defaults_to_bearer_authorization_and_normalizes_bearer() {
        assert_eq!(
            AuthConfig::default(),
            AuthConfig {
                auth_type: AUTH_TYPE_BEARER.to_owned(),
                auth_header_name: DEFAULT_BEARER_HEADER.to_owned(),
                auth_value_prefix: DEFAULT_BEARER_PREFIX.to_owned(),
                extra_headers: Vec::new(),
            }
        );
        assert_eq!(
            validate(&AuthConfigInput::default()),
            Ok(AuthConfig::default())
        );

        let blank_header = validate(&input(
            json!({"auth_type": "bearer", "auth_header_name": "  "}),
        ))
        .expect("blank header normalizes");
        assert_eq!(blank_header.auth_header_name, DEFAULT_BEARER_HEADER);
        assert_eq!(blank_header.auth_value_prefix, DEFAULT_BEARER_PREFIX);

        let explicit_empty_prefix = validate(&input(json!({
            "auth_type": "bearer",
            "auth_header_name": "X-Api-Key",
            "auth_value_prefix": ""
        })))
        .expect("explicit empty prefix is preserved");
        assert_eq!(explicit_empty_prefix.auth_header_name, "X-Api-Key");
        assert_eq!(explicit_empty_prefix.auth_value_prefix, "");

        let custom_prefix = validate(&input(json!({
            "auth_type": "bearer",
            "auth_value_prefix": "Token "
        })))
        .expect("custom prefix");
        assert_eq!(custom_prefix.auth_value_prefix, "Token ");

        let none = validate(&input(json!({
            "auth_type": "none",
            "auth_header_name": "Authorization",
            "auth_value_prefix": "Bearer "
        })))
        .expect("none clears header and prefix");
        assert_eq!(none, AuthConfig::none());
    }

    #[test]
    fn auth_type_specific_requirements_are_enforced() {
        let api_key = validate(&input(json!({
            "auth_type": "api_key_header",
            "auth_header_name": "x-api-key",
            "extra_headers": [{"name": "anthropic-version", "value": "2023-06-01"}]
        })))
        .expect("api key header");
        assert!(api_key.auth_value_prefix.is_empty());
        assert_eq!(api_key.extra_headers.len(), 1);

        let none_with_extras = validate(&input(json!({
            "auth_type": "none",
            "extra_headers": [{"name": "anthropic-version", "value": "2023-06-01"}]
        })))
        .expect("none keeps extras");
        assert_eq!(none_with_extras.extra_headers.len(), 1);

        assert!(validate(&input(json!({"auth_type": "basic"}))).is_err());
        assert!(validate(&input(json!({"auth_type": "query"}))).is_err());
        assert!(validate(&input(json!({"auth_type": "api_key_header"}))).is_err());
        assert!(validate(&input(json!({
            "auth_type": "api_key_header",
            "auth_header_name": "   "
        })))
        .is_err());
        assert!(validate(&input(json!({
            "auth_type": "bearer",
            "auth_header_name": "Bad Header"
        })))
        .is_err());
        assert!(validate(&input(json!({
            "auth_type": "bearer",
            "auth_header_name": "header:name"
        })))
        .is_err());
        assert!(validate(&input(json!({
            "auth_type": "bearer",
            "auth_header_name": "a".repeat(MAX_HEADER_NAME_CHARS + 1)
        })))
        .is_err());
    }

    #[test]
    fn value_prefix_boundaries_apply() {
        assert!(prefix_is_valid(""));
        assert!(prefix_is_valid("Bearer "));
        assert!(prefix_is_valid(&"a".repeat(MAX_PREFIX_CHARS)));
        assert!(!prefix_is_valid(&"a".repeat(MAX_PREFIX_CHARS + 1)));
        assert!(!prefix_is_valid("Bearer\r\nInjected: 1"));
        assert!(!prefix_is_valid("Bearer\n"));
        assert!(!prefix_is_valid("Bearer\0"));
        assert!(validate(&input(json!({
            "auth_type": "bearer",
            "auth_header_name": "Authorization",
            "auth_value_prefix": "a".repeat(MAX_PREFIX_CHARS + 1)
        })))
        .is_err());
    }

    #[test]
    fn extra_pairs_are_bounded_and_case_insensitively_unique() {
        let pairs: Vec<Value> = (0..MAX_EXTRA_ITEMS)
            .map(|index| json!({"name": format!("x-header-{index}"), "value": "v"}))
            .collect();
        assert!(pairs_are_valid(
            &serde_json::from_value::<Vec<AuthPair>>(Value::Array(pairs)).expect("pairs")
        ));
        let too_many: Vec<Value> = (0..=MAX_EXTRA_ITEMS)
            .map(|index| json!({"name": format!("x-header-{index}"), "value": "v"}))
            .collect();
        assert!(!pairs_are_valid(
            &serde_json::from_value::<Vec<AuthPair>>(Value::Array(too_many)).expect("pairs")
        ));

        let pair = |name: &str, value: &str| AuthPair {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        assert!(!pairs_are_valid(&[pair("", "v")]));
        assert!(!pairs_are_valid(&[pair(
            &"a".repeat(MAX_EXTRA_NAME_CHARS + 1),
            "v"
        )]));
        assert!(!pairs_are_valid(&[pair("x", "")]));
        assert!(!pairs_are_valid(&[pair(
            "x",
            &"v".repeat(MAX_EXTRA_VALUE_CHARS + 1)
        )]));
        assert!(!pairs_are_valid(&[pair("x", "a\r\nb")]));
        assert!(!pairs_are_valid(&[pair("x\r\ny", "v")]));
        assert!(!pairs_are_valid(&[pair("X-Key", "1"), pair("x-key", "2")]));
        assert!(!pairs_are_valid(&[pair("X-Key", "1"), pair("X-Key", "1")]));
        assert!(pairs_are_valid(&[pair("X-Key", "1"), pair("Y-Key", "2")]));
        assert!(pairs_are_valid(&[pair("x-key", "1")]));
    }

    #[test]
    fn input_rejects_unknown_fields_and_response_shape_is_stable() {
        assert!(serde_json::from_value::<AuthConfigInput>(json!({"unknown": true})).is_err());
        assert!(
            serde_json::from_value::<AuthConfigInput>(json!({"auth_query_name": "key"})).is_err()
        );
        assert!(serde_json::from_value::<AuthConfigInput>(
            json!({"extra_query": [{"name": "api-version", "value": "2024-02-01"}]})
        )
        .is_err());
        assert!(serde_json::from_value::<AuthConfigInput>(json!({
            "auth_type": "none",
            "extra_headers": [{"name": "x", "value": "v", "extra": true}]
        }))
        .is_err());

        let config = validate(&input(json!({
            "auth_type": "api_key_header",
            "auth_header_name": "x-api-key",
            "extra_headers": [{"name": "anthropic-version", "value": "2023-06-01"}]
        })))
        .expect("config");
        assert_eq!(
            serde_json::to_value(&config).expect("serialize"),
            json!({
                "auth_type": "api_key_header",
                "auth_header_name": "x-api-key",
                "auth_value_prefix": "",
                "extra_headers": [{"name": "anthropic-version", "value": "2023-06-01"}]
            })
        );
    }
}
