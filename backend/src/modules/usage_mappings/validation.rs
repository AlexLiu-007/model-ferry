use serde_json::{Map, Value};

const ALLOWED_TOP_KEYS: [&str; 7] = [
    "sources",
    "array",
    "scale_num",
    "scale_den",
    "clamp_min",
    "constant",
    "optional",
];
const ALLOWED_SOURCE_KEYS: [&str; 7] = [
    "path",
    "paths",
    "sign",
    "scale_num",
    "scale_den",
    "array",
    "optional",
];
const ALLOWED_ARRAY_KEYS: [&str; 4] = ["path", "where", "value_field", "agg"];
const ALLOWED_AGGS: [&str; 4] = ["sum", "first", "last", "count"];

pub fn path_is_valid(path: &str) -> bool {
    if path.is_empty() || path.len() > 256 || path.trim() != path {
        return false;
    }
    let (scope, rest) = match path.split_once('.') {
        Some((scope, rest)) => (scope, Some(rest)),
        None => (path, None),
    };
    if !matches!(scope, "usage" | "request" | "response" | "meta") {
        return false;
    }
    let Some(rest) = rest else {
        return true;
    };
    rest.split('.').all(|segment| {
        if segment.is_empty() {
            return false;
        }
        let bracket = segment.find('[').unwrap_or(segment.len());
        let key = &segment[..bracket];
        if !key
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '_' || value == '-')
        {
            return false;
        }
        let mut tail = &segment[bracket..];
        while !tail.is_empty() {
            let Some(inner) = tail.strip_prefix('[') else {
                return false;
            };
            let Some(end) = inner.find(']') else {
                return false;
            };
            if inner[..end].parse::<usize>().is_err() {
                return false;
            }
            tail = &inner[end + 1..];
        }
        true
    })
}

fn is_positive_int(value: &Value) -> bool {
    value.as_i64().is_some_and(|number| number > 0)
}

fn is_non_negative_int(value: &Value) -> bool {
    value.as_i64().is_some_and(|number| number >= 0)
}

fn object_has_only_keys(object: &Map<String, Value>, allowed: &[&str]) -> bool {
    object.keys().all(|key| allowed.contains(&key.as_str()))
}

fn array_spec_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !object_has_only_keys(object, &ALLOWED_ARRAY_KEYS) {
        return false;
    }
    let Some(path) = object.get("path").and_then(Value::as_str) else {
        return false;
    };
    if !path_is_valid(path) {
        return false;
    }
    if let Some(where_value) = object.get("where") {
        let Some(where_object) = where_value.as_object() else {
            return false;
        };
        if !where_object
            .values()
            .all(|value| value.is_string() || value.is_number() || value.is_boolean())
        {
            return false;
        }
    }
    if let Some(value_field) = object.get("value_field") {
        let Some(field) = value_field.as_str() else {
            return false;
        };
        if field.is_empty() || field.len() > 128 {
            return false;
        }
    }
    if let Some(agg) = object.get("agg") {
        let Some(agg) = agg.as_str() else {
            return false;
        };
        if !ALLOWED_AGGS.contains(&agg) {
            return false;
        }
    }
    true
}

fn has_path_or_paths(object: &Map<String, Value>) -> bool {
    if let Some(path) = object.get("path") {
        return path.as_str().is_some_and(path_is_valid);
    }
    if let Some(paths) = object.get("paths") {
        return paths.as_array().is_some_and(|paths| {
            !paths.is_empty()
                && paths
                    .iter()
                    .all(|path| path.as_str().is_some_and(path_is_valid))
        });
    }
    false
}

fn source_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !object_has_only_keys(object, &ALLOWED_SOURCE_KEYS) {
        return false;
    }
    let has_path = has_path_or_paths(object);
    let has_array = match object.get("array") {
        Some(array) => {
            if !array_spec_is_valid(array) {
                return false;
            }
            true
        }
        None => false,
    };
    if !has_path && !has_array {
        return false;
    }
    if let Some(sign) = object.get("sign") {
        if !matches!(sign.as_i64(), Some(1) | Some(-1)) {
            return false;
        }
    }
    if let Some(scale) = object.get("scale_num") {
        if !is_positive_int(scale) {
            return false;
        }
    }
    if let Some(scale) = object.get("scale_den") {
        if !is_positive_int(scale) {
            return false;
        }
    }
    if let Some(optional) = object.get("optional") {
        if !optional.is_boolean() {
            return false;
        }
    }
    true
}

fn constant_is_valid(value: &Value) -> bool {
    value
        .as_f64()
        .is_some_and(|number| number.is_finite() && number >= 0.0)
}

/// 校验用量映射 config：简写字符串路径或完整对象；只做结构/路径语法校验，不做求值。
pub fn config_is_valid(config: &Value) -> bool {
    match config {
        Value::String(path) => path_is_valid(path),
        Value::Object(object) => {
            if !object_has_only_keys(object, &ALLOWED_TOP_KEYS) {
                return false;
            }
            if object.is_empty() {
                return false;
            }
            let mut has_value_source = false;
            if let Some(sources) = object.get("sources") {
                let Some(sources) = sources.as_array() else {
                    return false;
                };
                if sources.is_empty() || !sources.iter().all(source_is_valid) {
                    return false;
                }
                has_value_source = true;
            }
            if let Some(array) = object.get("array") {
                if !array_spec_is_valid(array) {
                    return false;
                }
                has_value_source = true;
            }
            if let Some(constant) = object.get("constant") {
                if !constant_is_valid(constant) {
                    return false;
                }
                has_value_source = true;
            }
            if !has_value_source {
                return false;
            }
            if let Some(scale) = object.get("scale_num") {
                if !is_positive_int(scale) {
                    return false;
                }
            }
            if let Some(scale) = object.get("scale_den") {
                if !is_positive_int(scale) {
                    return false;
                }
            }
            if let Some(clamp) = object.get("clamp_min") {
                if !is_non_negative_int(clamp) {
                    return false;
                }
            }
            if let Some(optional) = object.get("optional") {
                if !optional.is_boolean() {
                    return false;
                }
            }
            true
        }
        _ => false,
    }
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "active" | "disabled")
}

/// 成本映射（model_price_items.cost_mapping）：`{sources, currency}`。
pub fn cost_mapping_is_valid(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if !object
        .keys()
        .all(|key| matches!(key.as_str(), "sources" | "currency"))
    {
        return false;
    }
    let Some(currency) = object.get("currency").and_then(Value::as_str) else {
        return false;
    };
    if currency.len() != 3 || !currency.chars().all(|value| value.is_ascii_uppercase()) {
        return false;
    }
    let Some(sources) = object.get("sources").and_then(Value::as_array) else {
        return false;
    };
    !sources.is_empty() && sources.iter().all(source_is_valid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn path_syntax_boundaries() {
        assert!(path_is_valid("usage.generated_images"));
        assert!(path_is_valid("response.width"));
        assert!(path_is_valid(
            "usage.cache_creation.ephemeral_5m_input_tokens"
        ));
        assert!(!path_is_valid(""));
        assert!(!path_is_valid("usage..tokens"));
        assert!(!path_is_valid(".usage"));
        assert!(!path_is_valid("usage tokens"));
        assert!(!path_is_valid("usage[0]"));
        assert!(!path_is_valid(&"a".repeat(257)));
    }

    #[test]
    fn accepts_shorthand_and_full_configs() {
        assert!(config_is_valid(&json!("usage.generated_images")));
        assert!(!config_is_valid(&json!("usage generated")));
        assert!(!config_is_valid(&json!(1)));

        assert!(config_is_valid(&json!({"constant": 1})));
        assert!(config_is_valid(&json!({
            "sources": [
                {"paths": ["usage.prompt_tokens"], "sign": 1},
                {"paths": ["usage.prompt_tokens_details.cached_tokens"], "sign": -1},
                {"path": "usage.x", "scale_num": 1, "scale_den": 2}
            ],
            "scale_num": 1, "scale_den": 1, "clamp_min": 0
        })));
        assert!(config_is_valid(&json!({
            "array": {"path": "usage.promptTokensDetails", "where": {"modality": "TEXT"}, "value_field": "tokenCount", "agg": "sum"}
        })));
        assert!(config_is_valid(&json!({
            "sources": [{"array": {"path": "usage.cacheTokensDetails", "agg": "sum"}}]
        })));
        assert!(config_is_valid(&json!({
            "sources": [
                {"paths": ["usage.prompt_tokens"], "sign": 1},
                {"paths": ["usage.prompt_tokens_details.cached_tokens"], "sign": -1, "optional": true}
            ],
            "optional": false
        })));
        assert!(config_is_valid(&json!({
            "sources": [{"paths": ["usage.cached"], "optional": true}],
            "optional": true
        })));
    }

    #[test]
    fn rejects_invalid_config_shapes() {
        assert!(!config_is_valid(&json!({})));
        assert!(!config_is_valid(&json!({"unknown": 1})));
        assert!(!config_is_valid(&json!({"sources": []})));
        assert!(!config_is_valid(&json!({"sources": [{"sign": 1}]})));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"], "sign": 2}]})
        ));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["bad path"]}]})
        ));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"], "scale_num": 0}]})
        ));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"], "array": {"path": "usage.b", "agg": "avg"}}]})
        ));
        assert!(!config_is_valid(&json!({"constant": -1})));
        assert!(!config_is_valid(&json!({"constant": 1, "clamp_min": -1})));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"]}], "extra": true})
        ));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"], "optional": "yes"}]})
        ));
        assert!(!config_is_valid(
            &json!({"sources": [{"paths": ["usage.a"]}], "optional": 1})
        ));
    }

    #[test]
    fn path_validator_supports_array_indexes() {
        assert!(path_is_valid("usage.a"));
        assert!(path_is_valid(
            "response.candidates[0].groundingMetadata.webSearchQueries"
        ));
        assert!(path_is_valid("usage.items[0][1].value"));
        assert!(!path_is_valid("[0].value"));
        assert!(!path_is_valid("usage[0]"));
        assert!(!path_is_valid("usage.items[]"));
        assert!(!path_is_valid("usage.items[abc]"));
        assert!(!path_is_valid("usage.items[0"));
        assert!(!path_is_valid("usage.items[0]tail"));
        assert!(!path_is_valid("usage..items"));
        assert!(!path_is_valid("usage.items[-1]"));
    }

    #[test]
    fn validates_cost_mapping() {
        assert!(cost_mapping_is_valid(&json!({
            "sources": [{"paths": ["usage.cost"], "sign": 1}],
            "currency": "USD"
        })));
        assert!(!cost_mapping_is_valid(
            &json!({"sources": [], "currency": "USD"})
        ));
        assert!(!cost_mapping_is_valid(
            &json!({"sources": [{"paths": ["usage.cost"]}], "currency": "usd"})
        ));
        assert!(!cost_mapping_is_valid(
            &json!({"sources": [{"paths": ["usage.cost"]}]})
        ));
    }
}
