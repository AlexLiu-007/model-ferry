use crate::modules::protocols::protocol_label;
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
                        source(
                            1,
                            &[
                                "usage.prompt_tokens_details.text_tokens",
                                "usage.prompt_tokens",
                            ],
                        ),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.image_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.audio_tokens"]),
                    ]),
                ),
                item(
                    "text_output",
                    linear(vec![
                        source(
                            1,
                            &[
                                "usage.completion_tokens_details.text_tokens",
                                "usage.completion_tokens",
                            ],
                        ),
                        source(-1, &["usage.completion_tokens_details.reasoning_tokens"]),
                        source(-1, &["usage.completion_tokens_details.audio_tokens"]),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    path("usage.prompt_tokens_details.image_tokens"),
                ),
                item(
                    "audio_input_tokens",
                    path("usage.prompt_tokens_details.audio_tokens"),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item("cache_write_m", path("usage.cache_write_tokens")),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
                item(
                    "audio_output_tokens",
                    path("usage.completion_tokens_details.audio_tokens"),
                ),
            ],
        ),
        template(
            "openai_responses",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.input_tokens"]),
                        source(-1, &["usage.input_tokens_details.cached_tokens"]),
                        source(-1, &["usage.cache_write_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.input_tokens_details.cached_tokens"),
                ),
                item(
                    "cache_write_m",
                    linear(vec![source(
                        1,
                        &[
                            "usage.cache_write_tokens_details.ttl_30m_tokens",
                            "usage.cache_write_tokens",
                        ],
                    )]),
                ),
                item(
                    "cache_write_h",
                    path("usage.cache_write_tokens_details.ttl_12h_tokens"),
                ),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.output_tokens"]),
                        source(-1, &["usage.output_tokens_details.reasoning_tokens"]),
                    ]),
                ),
                item(
                    "reasoning_output",
                    path("usage.output_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
        template(
            "openai_realtime",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.input_token_details.text_tokens"]),
                        source(
                            -1,
                            &["usage.input_token_details.cached_tokens_details.text"],
                        ),
                    ]),
                ),
                item(
                    "audio_input_tokens",
                    linear(vec![
                        source(1, &["usage.input_token_details.audio_tokens"]),
                        source(
                            -1,
                            &["usage.input_token_details.cached_tokens_details.audio"],
                        ),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    linear(vec![
                        source(1, &["usage.input_token_details.image_tokens"]),
                        source(
                            -1,
                            &["usage.input_token_details.cached_tokens_details.image"],
                        ),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.input_token_details.cached_tokens"),
                ),
                item(
                    "text_output",
                    path("usage.output_token_details.text_tokens"),
                ),
                item(
                    "audio_output_tokens",
                    path("usage.output_token_details.audio_tokens"),
                ),
            ],
        ),
        template(
            "openai_images",
            vec![
                item("text_input", path("usage.input_tokens_details.text_tokens")),
                item(
                    "image_input_tokens",
                    path("usage.input_tokens_details.image_tokens"),
                ),
                item("image_output_tokens", path("usage.output_tokens")),
            ],
        ),
        template(
            "openai_audio",
            vec![
                item(
                    "text_input",
                    linear(vec![source(1, &["usage.input_token_details.text_tokens"])]),
                ),
                item(
                    "audio_input_tokens",
                    path("usage.input_token_details.audio_tokens"),
                ),
                item("audio_input_seconds", path("usage.seconds")),
                item("text_output", path("usage.output_tokens")),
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
                        source(-1, &["usage.output_tokens_details.thinking_tokens"]),
                    ]),
                ),
                item(
                    "reasoning_output",
                    path("usage.output_tokens_details.thinking_tokens"),
                ),
                item("cache_read", path("usage.cache_read_input_tokens")),
                item(
                    "cache_write_m",
                    linear(vec![source(
                        1,
                        &[
                            "usage.cache_creation.ephemeral_5m_input_tokens",
                            "usage.cache_creation_input_tokens",
                        ],
                    )]),
                ),
                item(
                    "cache_write_h",
                    path("usage.cache_creation.ephemeral_1h_input_tokens"),
                ),
                item(
                    "web_search",
                    path("usage.server_tool_use.web_search_requests"),
                ),
            ],
        ),
        template(
            "gemini_generate_content",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "TEXT")),
                        array_source(-1, modality_array("usage.cacheTokensDetails", "TEXT")),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "IMAGE")),
                        array_source(-1, modality_array("usage.cacheTokensDetails", "IMAGE")),
                    ]),
                ),
                item(
                    "audio_input_tokens",
                    linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "AUDIO")),
                        array_source(-1, modality_array("usage.cacheTokensDetails", "AUDIO")),
                    ]),
                ),
                item(
                    "video_input_tokens",
                    linear(vec![
                        array_source(1, modality_array("usage.promptTokensDetails", "VIDEO")),
                        array_source(-1, modality_array("usage.cacheTokensDetails", "VIDEO")),
                    ]),
                ),
                item(
                    "cache_read",
                    linear(vec![array_source(
                        1,
                        json!({"path": "usage.cacheTokensDetails", "value_field": "tokenCount", "agg": "sum"}),
                    )]),
                ),
                item(
                    "text_output",
                    linear(vec![array_source(
                        1,
                        modality_array("usage.candidatesTokensDetails", "TEXT"),
                    )]),
                ),
                item(
                    "image_output_tokens",
                    linear(vec![array_source(
                        1,
                        modality_array("usage.candidatesTokensDetails", "IMAGE"),
                    )]),
                ),
                item("reasoning_output", path("usage.thoughtsTokenCount")),
            ],
        ),
        template(
            "bedrock_converse",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.inputTokens"]),
                        source(-1, &["usage.cacheReadInputTokens"]),
                        array_source(
                            -1,
                            json!({"path": "usage.cacheDetails", "value_field": "inputTokens", "agg": "sum"}),
                        ),
                    ]),
                ),
                item("text_output", path("usage.outputTokens")),
                item("cache_read", path("usage.cacheReadInputTokens")),
                item(
                    "cache_write_m",
                    linear(vec![array_source(
                        1,
                        json!({"path": "usage.cacheDetails", "where": {"ttl": "5m"}, "value_field": "inputTokens", "agg": "sum"}),
                    )]),
                ),
                item(
                    "cache_write_h",
                    linear(vec![array_source(
                        1,
                        json!({"path": "usage.cacheDetails", "where": {"ttl": "1h"}, "value_field": "inputTokens", "agg": "sum"}),
                    )]),
                ),
            ],
        ),
        template(
            "deepseek_chat",
            vec![
                item(
                    "cache_read",
                    linear(vec![source(
                        1,
                        &[
                            "usage.prompt_cache_hit_tokens",
                            "usage.prompt_tokens_details.cached_tokens",
                        ],
                    )]),
                ),
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens"]),
                        source(
                            -1,
                            &[
                                "usage.prompt_cache_hit_tokens",
                                "usage.prompt_tokens_details.cached_tokens",
                            ],
                        ),
                    ]),
                ),
                item("text_output", path("usage.completion_tokens")),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
        template(
            "moonshot_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens", "usage.input_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cache_write_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item(
                    "cache_write_m",
                    path("usage.prompt_tokens_details.cache_write_tokens"),
                ),
                item("text_output", path("usage.completion_tokens")),
            ],
        ),
        template(
            "moonshot_messages",
            vec![
                item("text_input", path("usage.input_tokens")),
                item(
                    "text_output",
                    linear(vec![
                        source(1, &["usage.output_tokens"]),
                        source(-1, &["usage.output_tokens_details.thinking_tokens"]),
                    ]),
                ),
                item(
                    "reasoning_output",
                    path("usage.output_tokens_details.thinking_tokens"),
                ),
                item("cache_read", path("usage.cache_read_input_tokens")),
                item(
                    "cache_write_m",
                    linear(vec![source(
                        1,
                        &[
                            "usage.cache_creation.ephemeral_5m_input_tokens",
                            "usage.cache_creation_input_tokens",
                        ],
                    )]),
                ),
                item(
                    "cache_write_h",
                    path("usage.cache_creation.ephemeral_1h_input_tokens"),
                ),
            ],
        ),
        template(
            "dashscope_chat",
            vec![
                item("text_input", path("usage.input_tokens_details.text_tokens")),
                item(
                    "image_input_tokens",
                    path("usage.input_tokens_details.image_tokens"),
                ),
                item(
                    "video_input_tokens",
                    path("usage.input_tokens_details.video_tokens"),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item(
                    "text_output",
                    path("usage.output_tokens_details.text_tokens"),
                ),
                item(
                    "reasoning_output",
                    path("usage.output_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
        template(
            "ark_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item("text_output", path("usage.completion_tokens")),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
                item("image_output_count", path("usage.generated_images")),
                item("image_input_count", path("usage.input_images")),
            ],
        ),
        template(
            "ark_images",
            vec![
                item("image_output_count", path("usage.generated_images")),
                item("image_input_count", path("usage.input_images")),
            ],
        ),
        template(
            "ark_video",
            vec![
                item(
                    "video_output_seconds",
                    linear(vec![source(1, &["response.duration", "request.duration"])]),
                ),
                item("video_input_seconds", path("request.video_duration")),
            ],
        ),
        template(
            "zhipu_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item("text_output", path("usage.completion_tokens")),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
        template(
            "minimax_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens", "usage.input_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item("text_output", path("usage.completion_tokens")),
            ],
        ),
        template(
            "minimax_messages",
            vec![
                item("text_input", path("usage.input_tokens")),
                item("cache_read", path("usage.cache_read_input_tokens")),
                item("cache_write_m", path("usage.cache_creation_input_tokens")),
                item("text_output", path("usage.output_tokens")),
            ],
        ),
        template(
            "openrouter_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(1, &["usage.prompt_tokens"]),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    ]),
                ),
                item("text_output", path("usage.completion_tokens")),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
        template(
            "xai_chat",
            vec![
                item(
                    "text_input",
                    linear(vec![
                        source(
                            1,
                            &[
                                "usage.prompt_tokens_details.text_tokens",
                                "usage.prompt_tokens",
                            ],
                        ),
                        source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    ]),
                ),
                item(
                    "cache_read",
                    path("usage.prompt_tokens_details.cached_tokens"),
                ),
                item("text_output", path("usage.completion_tokens")),
                item(
                    "reasoning_output",
                    path("usage.completion_tokens_details.reasoning_tokens"),
                ),
            ],
        ),
    ]
}

pub fn find_template(protocol_code: &str) -> Option<ProtocolTemplate> {
    builtin_templates()
        .into_iter()
        .find(|template| template.protocol_code == protocol_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::protocols::{protocol_is_valid, PROTOCOL_CODES};
    use crate::modules::usage_mappings::validation::config_is_valid;
    use std::collections::HashSet;

    #[test]
    fn every_protocol_has_template_with_valid_configs() {
        let templates = builtin_templates();
        assert_eq!(templates.len(), PROTOCOL_CODES.len());
        let mut seen_protocols = HashSet::new();
        for template in &templates {
            assert!(
                protocol_is_valid(template.protocol_code),
                "unknown protocol {}",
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
        }
        for code in PROTOCOL_CODES {
            assert!(seen_protocols.contains(code), "missing template {code}");
            assert!(find_template(code).is_some());
        }
        assert!(find_template("unknown").is_none());
    }
}
