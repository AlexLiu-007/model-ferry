use crate::modules::protocols::{mapping_protocol_code, protocol_label};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize)]
pub struct TemplateItem {
    pub item_code: &'static str,
    pub config: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProtocolTemplate {
    pub protocol_code: &'static str,
    pub label: &'static str,
    pub items: Vec<TemplateItem>,
}

fn item(item_code: &'static str, config: Value) -> TemplateItem {
    TemplateItem { item_code, config }
}

fn path(path: &str) -> Value {
    Value::String(path.to_owned())
}

fn paths(values: &[&str]) -> Value {
    Value::Array(values.iter().map(|value| path(value)).collect())
}

fn linear(sources: Vec<Value>) -> Value {
    json!({ "sources": sources })
}

fn source(sign: i64, source_paths: &[&str]) -> Value {
    json!({ "paths": paths(source_paths), "sign": sign })
}

fn array_source(sign: i64, array: Value) -> Value {
    json!({ "sign": sign, "array": array })
}

fn modality_array(path: &str, modality: &str) -> Value {
    json!({
        "path": path,
        "where": {"modality": modality},
        "value_field": "tokenCount",
        "agg": "sum"
    })
}

fn constant_request() -> Value {
    json!({ "constant": 1 })
}

fn optional_source(sign: i64, source_paths: &[&str]) -> Value {
    json!({ "paths": paths(source_paths), "sign": sign, "optional": true })
}

fn optional_array_source(sign: i64, array: Value) -> Value {
    json!({ "sign": sign, "array": array, "optional": true })
}

fn with_optional(mut config: Value) -> Value {
    if let Some(object) = config.as_object_mut() {
        object.insert("optional".to_owned(), Value::Bool(true));
    }
    config
}

fn optional_path(source_path: &str) -> Value {
    with_optional(linear(vec![source(1, &[source_path])]))
}

fn template(protocol_code: &'static str, items: Vec<TemplateItem>) -> ProtocolTemplate {
    ProtocolTemplate {
        protocol_code,
        label: protocol_label(protocol_code),
        items,
    }
}

pub fn builtin_templates() -> Vec<ProtocolTemplate> {
    vec![
        template(
            "openai_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens"]),
                        optional_source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                        optional_source(-1, &["usage.prompt_tokens_details.image_tokens"]),
                        optional_source(-1, &["usage.prompt_tokens_details.audio_tokens"]),
                        optional_source(-1, &["usage.prompt_tokens_details.cache_write_tokens"]),
                    ]),
                ),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.completion_tokens"]),
                        optional_source(-1, &["usage.completion_tokens_details.reasoning_tokens"]),
                        optional_source(-1, &["usage.completion_tokens_details.audio_tokens"]),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    optional_path("usage.prompt_tokens_details.image_tokens"),
                ),
                item(
                    "audio_input_tokens",
                    optional_path("usage.prompt_tokens_details.audio_tokens"),
                ),
                item(
                    "cache_read",
                    optional_path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item(
                    "cache_write_m",
                    optional_path("usage.prompt_tokens_details.cache_write_tokens"),
                ),
                item(
                    "cache_write_h",
                    optional_path(
                        "usage.prompt_tokens_details.cache_write_tokens_details.ttl_12h_tokens",
                    ),
                ),
                item(
                    "reasoning_output",
                    optional_path("usage.completion_tokens_details.reasoning_tokens"),
                ),
                item(
                    "audio_output_tokens",
                    optional_path("usage.completion_tokens_details.audio_tokens"),
                ),
                item(
                    "web_search",
                    with_optional(linear(vec![source(
                        1,
                        &[
                            "usage.server_tool_use.web_search_requests",
                            "response.tool_usage.web_search.num_requests",
                        ],
                    )])),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "openai_responses",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.input_tokens"]),
                        optional_source(-1, &["usage.input_tokens_details.cached_tokens"]),
                        optional_source(-1, &["usage.input_tokens_details.cache_write_tokens"]),
                        optional_source(
                            1,
                            &["response.tool_usage.image_gen.input_tokens_details.text_tokens"],
                        ),
                    ]),
                ),
                item(
                    "cache_read",
                    optional_path("usage.input_tokens_details.cached_tokens"),
                ),
                item(
                    "cache_write_m",
                    with_optional(linear(vec![source(
                        1,
                        &[
                            "usage.input_tokens_details.cache_write_tokens_details.ttl_30m_tokens",
                            "usage.input_tokens_details.cache_write_tokens",
                        ],
                    )])),
                ),
                item(
                    "cache_write_h",
                    optional_path(
                        "usage.input_tokens_details.cache_write_tokens_details.ttl_12h_tokens",
                    ),
                ),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.output_tokens"]),
                        optional_source(-1, &["usage.output_tokens_details.reasoning_tokens"]),
                        optional_source(
                            1,
                            &["response.tool_usage.image_gen.output_tokens_details.text_tokens"],
                        ),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    optional_path(
                        "response.tool_usage.image_gen.input_tokens_details.image_tokens",
                    ),
                ),
                item(
                    "image_output_tokens",
                    optional_path(
                        "response.tool_usage.image_gen.output_tokens_details.image_tokens",
                    ),
                ),
                item(
                    "image_output_count",
                    with_optional(linear(vec![array_source(
                        1,
                        json!({"path": "response.output", "where": {"type": "image_generation_call"}, "agg": "count"}),
                    )])),
                ),
                item(
                    "reasoning_output",
                    optional_path("usage.output_tokens_details.reasoning_tokens"),
                ),
                item(
                    "web_search",
                    with_optional(linear(vec![source(
                        1,
                        &[
                            "response.tool_usage.web_search.num_requests",
                            "usage.server_tool_use.web_search_requests",
                        ],
                    )])),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "anthropic_messages",
            vec![
                item("text_input", path("usage.input_tokens")),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.output_tokens"]),
                        optional_source(-1, &["usage.output_tokens_details.thinking_tokens"]),
                    ]),
                ),
                item(
                    "reasoning_output",
                    optional_path("usage.output_tokens_details.thinking_tokens"),
                ),
                item("cache_read", optional_path("usage.cache_read_input_tokens")),
                item(
                    "cache_write_m",
                    with_optional(linear(vec![source(
                        1,
                        &[
                            "usage.cache_creation.ephemeral_5m_input_tokens",
                            "usage.cache_creation_input_tokens",
                        ],
                    )])),
                ),
                item(
                    "cache_write_h",
                    optional_path("usage.cache_creation.ephemeral_1h_input_tokens"),
                ),
                item(
                    "web_search",
                    optional_path("usage.server_tool_use.web_search_requests"),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "gemini_generate_content",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.promptTokenCount"]),
                        optional_source(-1, &["usage.cachedContentTokenCount"]),
                        optional_array_source(
                            -1,
                            modality_array("usage.promptTokensDetails", "IMAGE"),
                        ),
                        optional_array_source(
                            1,
                            modality_array("usage.cacheTokensDetails", "IMAGE"),
                        ),
                        optional_array_source(
                            -1,
                            modality_array("usage.promptTokensDetails", "AUDIO"),
                        ),
                        optional_array_source(
                            1,
                            modality_array("usage.cacheTokensDetails", "AUDIO"),
                        ),
                        optional_array_source(
                            -1,
                            modality_array("usage.promptTokensDetails", "VIDEO"),
                        ),
                        optional_array_source(
                            1,
                            modality_array("usage.cacheTokensDetails", "VIDEO"),
                        ),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    with_optional(linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "IMAGE")),
                        optional_array_source(
                            -1,
                            modality_array("usage.cacheTokensDetails", "IMAGE"),
                        ),
                    ])),
                ),
                item(
                    "audio_input_tokens",
                    with_optional(linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "AUDIO")),
                        optional_array_source(
                            -1,
                            modality_array("usage.cacheTokensDetails", "AUDIO"),
                        ),
                    ])),
                ),
                item(
                    "video_input_tokens",
                    with_optional(linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "VIDEO")),
                        optional_array_source(
                            -1,
                            modality_array("usage.cacheTokensDetails", "VIDEO"),
                        ),
                    ])),
                ),
                item("cache_read", optional_path("usage.cachedContentTokenCount")),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.candidatesTokenCount"]),
                        optional_source(-1, &["usage.thoughtsTokenCount"]),
                        optional_array_source(
                            -1,
                            modality_array("usage.candidatesTokensDetails", "IMAGE"),
                        ),
                        optional_array_source(
                            -1,
                            modality_array("usage.candidatesTokensDetails", "AUDIO"),
                        ),
                        optional_array_source(
                            -1,
                            modality_array("usage.candidatesTokensDetails", "VIDEO"),
                        ),
                    ]),
                ),
                item(
                    "image_output_tokens",
                    with_optional(linear(vec![array_source(
                        1,
                        modality_array("usage.candidatesTokensDetails", "IMAGE"),
                    )])),
                ),
                item(
                    "audio_output_tokens",
                    with_optional(linear(vec![array_source(
                        1,
                        modality_array("usage.candidatesTokensDetails", "AUDIO"),
                    )])),
                ),
                item(
                    "video_output_tokens",
                    with_optional(linear(vec![array_source(
                        1,
                        modality_array("usage.candidatesTokensDetails", "VIDEO"),
                    )])),
                ),
                item(
                    "reasoning_output",
                    optional_path("usage.thoughtsTokenCount"),
                ),
                item(
                    "web_search",
                    with_optional(linear(vec![array_source(
                        1,
                        json!({"path": "response.candidates[0].groundingMetadata.webSearchQueries", "agg": "count"}),
                    )])),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "bedrock_converse",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.inputTokens"]),
                        optional_source(-1, &["usage.cacheReadInputTokens"]),
                        optional_source(-1, &["usage.cacheWriteInputTokens"]),
                    ]),
                ),
                item("text_output", path("usage.outputTokens")),
                item("cache_read", optional_path("usage.cacheReadInputTokens")),
                item(
                    "cache_write_m",
                    with_optional(linear(vec![array_source(
                        1,
                        json!({"path": "usage.cacheDetails", "where": {"ttl": "5m"}, "value_field": "inputTokens", "agg": "sum"}),
                    )])),
                ),
                item(
                    "cache_write_h",
                    with_optional(linear(vec![array_source(
                        1,
                        json!({"path": "usage.cacheDetails", "where": {"ttl": "1h"}, "value_field": "inputTokens", "agg": "sum"}),
                    )])),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "openai_images",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.input_tokens"]),
                        optional_source(-1, &["usage.input_tokens_details.image_tokens"]),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    optional_path("usage.input_tokens_details.image_tokens"),
                ),
                item(
                    "image_output_tokens",
                    with_optional(linear(vec![source(
                        1,
                        &[
                            "usage.output_tokens_details.image_tokens",
                            "usage.output_tokens",
                        ],
                    )])),
                ),
                item(
                    "text_output",
                    optional_path("usage.output_tokens_details.text_tokens"),
                ),
                item(
                    "image_output_count",
                    with_optional(linear(vec![array_source(
                        1,
                        json!({"path": "response.data", "agg": "count"}),
                    )])),
                ),
                item("request", constant_request()),
            ],
        ),
        template(
            "openai_audio",
            vec![
                item(
                    "text_input",
                    json!({
                        "sources": [
                            {"paths": ["usage.input_token_details.text_tokens"], "sign": 1, "optional": true},
                            {"paths": ["usage.input_token_details.text_tokens", "usage.input_tokens"], "sign": 1, "optional": true},
                            {"paths": ["usage.input_token_details.text_tokens", "usage.input_token_details.audio_tokens"], "sign": -1, "optional": true}
                        ],
                        "optional": true,
                        "clamp_min": 0
                    }),
                ),
                item(
                    "audio_input_tokens",
                    optional_path("usage.input_token_details.audio_tokens"),
                ),
                item("audio_input_seconds", optional_path("usage.seconds")),
                item(
                    "text_output",
                    json!({
                        "sources": [
                            {"paths": ["usage.output_token_details.text_tokens"], "sign": 1, "optional": true},
                            {"paths": ["usage.output_token_details.text_tokens", "usage.output_tokens"], "sign": 1, "optional": true},
                            {"paths": ["usage.output_token_details.text_tokens", "usage.output_token_details.audio_tokens"], "sign": -1, "optional": true}
                        ],
                        "optional": true,
                        "clamp_min": 0
                    }),
                ),
                item(
                    "audio_output_tokens",
                    optional_path("usage.output_token_details.audio_tokens"),
                ),
                item("request", constant_request()),
            ],
        ),
    ]
}

/// 按协议查找内置模板：厂商协议通过 `mapping_protocol_code` 回退到 7 个标准协议模板。
pub fn find_template(protocol_code: &str) -> Option<ProtocolTemplate> {
    let standard_code = mapping_protocol_code(protocol_code)?;
    builtin_templates()
        .into_iter()
        .find(|template| template.protocol_code == standard_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::protocols::{
        standard_mapping_protocol_is_valid, STANDARD_MAPPING_PROTOCOLS,
    };
    use crate::modules::usage_mappings::validation::config_is_valid;
    use std::collections::HashSet;

    #[test]
    fn builtin_templates_only_cover_seven_standard_protocols_with_valid_configs() {
        let templates = builtin_templates();
        assert_eq!(templates.len(), STANDARD_MAPPING_PROTOCOLS.len());
        let mut seen_protocols = HashSet::new();
        for template in &templates {
            assert!(
                standard_mapping_protocol_is_valid(template.protocol_code),
                "non-standard protocol {}",
                template.protocol_code
            );
            assert!(
                seen_protocols.insert(template.protocol_code),
                "duplicate protocol {}",
                template.protocol_code
            );
            assert!(!template.label.is_empty());
            assert!(!template.items.is_empty());
            let mut seen_items = HashSet::new();
            for item in &template.items {
                assert!(
                    config_is_valid(&item.config),
                    "invalid template config {}/{}: {}",
                    template.protocol_code,
                    item.item_code,
                    item.config
                );
                assert!(
                    seen_items.insert(item.item_code),
                    "duplicate item in {}",
                    template.protocol_code
                );
            }
            assert!(
                seen_items.contains("request"),
                "missing request item in {}",
                template.protocol_code
            );
        }
        for code in STANDARD_MAPPING_PROTOCOLS {
            assert!(seen_protocols.contains(code), "missing template {code}");
            let found = find_template(code).expect("standard template");
            assert_eq!(found.protocol_code, code);
        }
    }

    #[test]
    fn vendor_protocols_resolve_to_standard_templates() {
        for (vendor, standard) in [
            ("deepseek_chat", "openai_chat"),
            ("moonshot_chat", "openai_chat"),
            ("dashscope_chat", "openai_chat"),
            ("ark_chat", "openai_chat"),
            ("zhipu_chat", "openai_chat"),
            ("minimax_chat", "openai_chat"),
            ("openrouter_chat", "openai_chat"),
            ("xai_chat", "openai_chat"),
            ("openai_realtime", "openai_responses"),
            ("moonshot_messages", "anthropic_messages"),
            ("minimax_messages", "anthropic_messages"),
            ("ark_images", "openai_images"),
            ("ark_video", "gemini_generate_content"),
        ] {
            let template = find_template(vendor).unwrap_or_else(|| panic!("missing {vendor}"));
            assert_eq!(template.protocol_code, standard, "{vendor}");
        }
        assert!(find_template("unknown").is_none());
        assert!(find_template("").is_none());
    }

    #[test]
    fn template_matrices_include_expected_items() {
        let codes = |protocol: &str| -> HashSet<&'static str> {
            find_template(protocol)
                .expect("template")
                .items
                .into_iter()
                .map(|item| item.item_code)
                .collect()
        };
        assert_eq!(
            codes("openai_chat"),
            HashSet::from([
                "text_input",
                "text_output",
                "image_input_tokens",
                "audio_input_tokens",
                "cache_read",
                "cache_write_m",
                "cache_write_h",
                "reasoning_output",
                "audio_output_tokens",
                "web_search",
                "request",
            ])
        );
        assert_eq!(
            codes("openai_responses"),
            HashSet::from([
                "text_input",
                "cache_read",
                "cache_write_m",
                "cache_write_h",
                "text_output",
                "image_input_tokens",
                "image_output_tokens",
                "image_output_count",
                "reasoning_output",
                "web_search",
                "request",
            ])
        );
        assert_eq!(
            codes("anthropic_messages"),
            HashSet::from([
                "text_input",
                "text_output",
                "reasoning_output",
                "cache_read",
                "cache_write_m",
                "cache_write_h",
                "web_search",
                "request",
            ])
        );
        assert_eq!(
            codes("gemini_generate_content"),
            HashSet::from([
                "text_input",
                "image_input_tokens",
                "audio_input_tokens",
                "video_input_tokens",
                "cache_read",
                "text_output",
                "image_output_tokens",
                "audio_output_tokens",
                "video_output_tokens",
                "reasoning_output",
                "web_search",
                "request",
            ])
        );
        assert_eq!(
            codes("bedrock_converse"),
            HashSet::from([
                "text_input",
                "text_output",
                "cache_read",
                "cache_write_m",
                "cache_write_h",
                "request",
            ])
        );
        assert_eq!(
            codes("openai_images"),
            HashSet::from([
                "text_input",
                "image_input_tokens",
                "image_output_tokens",
                "text_output",
                "image_output_count",
                "request",
            ])
        );
        assert_eq!(
            codes("openai_audio"),
            HashSet::from([
                "text_input",
                "audio_input_tokens",
                "audio_input_seconds",
                "text_output",
                "audio_output_tokens",
                "request",
            ])
        );
    }
}
