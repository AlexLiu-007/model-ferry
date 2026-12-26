use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize)]
pub struct TemplateItem {
    pub item_code: &'static str,
    pub config: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderTemplate {
    pub provider_code: &'static str,
    pub provider_name: &'static str,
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

pub fn builtin_templates() -> Vec<ProviderTemplate> {
    vec![
        ProviderTemplate {
            provider_code: "openai",
            provider_name: "OpenAI",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "anthropic",
            provider_name: "Anthropic",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "gemini",
            provider_name: "Gemini",
            items: vec![
                item(
                    "text_input",
                    linear(vec![
                        array_source(
                            1,
                            json!({"path": "usage.promptTokensDetails", "where": {"modality": "TEXT"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                        array_source(
                            -1,
                            json!({"path": "usage.cacheTokensDetails", "where": {"modality": "TEXT"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                    ]),
                ),
                item(
                    "image_input_tokens",
                    linear(vec![
                        array_source(
                            1,
                            json!({"path": "usage.promptTokensDetails", "where": {"modality": "IMAGE"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                        array_source(
                            -1,
                            json!({"path": "usage.cacheTokensDetails", "where": {"modality": "IMAGE"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                    ]),
                ),
                item(
                    "audio_input_tokens",
                    linear(vec![
                        array_source(
                            1,
                            json!({"path": "usage.promptTokensDetails", "where": {"modality": "AUDIO"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                        array_source(
                            -1,
                            json!({"path": "usage.cacheTokensDetails", "where": {"modality": "AUDIO"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                    ]),
                ),
                item(
                    "video_input_tokens",
                    linear(vec![
                        array_source(
                            1,
                            json!({"path": "usage.promptTokensDetails", "where": {"modality": "VIDEO"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
                        array_source(
                            -1,
                            json!({"path": "usage.cacheTokensDetails", "where": {"modality": "VIDEO"}, "value_field": "tokenCount", "agg": "sum"}),
                        ),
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
                        json!({"path": "usage.candidatesTokensDetails", "where": {"modality": "TEXT"}, "value_field": "tokenCount", "agg": "sum"}),
                    )]),
                ),
                item(
                    "image_output_tokens",
                    linear(vec![array_source(
                        1,
                        json!({"path": "usage.candidatesTokensDetails", "where": {"modality": "IMAGE"}, "value_field": "tokenCount", "agg": "sum"}),
                    )]),
                ),
                item("reasoning_output", path("usage.thoughtsTokenCount")),
            ],
        },
        ProviderTemplate {
            provider_code: "bedrock",
            provider_name: "Bedrock Converse",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "deepseek",
            provider_name: "DeepSeek",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "moonshot",
            provider_name: "Moonshot / Kimi",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "qwen",
            provider_name: "Qwen / DashScope",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "ark",
            provider_name: "Ark / Volcengine",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "zhipu",
            provider_name: "Zhipu",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "minimax",
            provider_name: "MiniMax",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "openrouter",
            provider_name: "OpenRouter",
            items: vec![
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
        },
        ProviderTemplate {
            provider_code: "xai",
            provider_name: "xAI",
            items: vec![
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
        },
    ]
}

/// 解析 provider_code 别名（大小写不敏感；kimi→moonshot、dashscope→qwen、volcengine→ark）。
pub fn resolve_provider_code(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai" => Some("openai"),
        "anthropic" => Some("anthropic"),
        "gemini" => Some("gemini"),
        "bedrock" => Some("bedrock"),
        "deepseek" => Some("deepseek"),
        "moonshot" | "kimi" => Some("moonshot"),
        "qwen" | "dashscope" => Some("qwen"),
        "ark" | "volcengine" => Some("ark"),
        "zhipu" => Some("zhipu"),
        "minimax" => Some("minimax"),
        "openrouter" => Some("openrouter"),
        "xai" => Some("xai"),
        _ => None,
    }
}

pub fn find_template(provider_code: &str) -> Option<ProviderTemplate> {
    let canonical = resolve_provider_code(provider_code)?;
    builtin_templates()
        .into_iter()
        .find(|template| template.provider_code == canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::usage_mappings::validation::config_is_valid;

    #[test]
    fn every_template_item_passes_config_validation_and_codes_resolve() {
        use std::collections::HashSet;

        let templates = builtin_templates();
        let mut codes = Vec::new();
        for template in &templates {
            codes.push(template.provider_code);
            assert!(!template.items.is_empty());
            let mut seen = HashSet::new();
            for item in &template.items {
                assert!(
                    config_is_valid(&item.config),
                    "invalid template config {}/{}: {}",
                    template.provider_code,
                    item.item_code,
                    item.config
                );
                assert!(
                    seen.insert(item.item_code),
                    "duplicate item in {}",
                    template.provider_code
                );
            }
        }
        assert_eq!(codes.len(), 12);
        assert_eq!(resolve_provider_code("Kimi"), Some("moonshot"));
        assert_eq!(resolve_provider_code("dashscope"), Some("qwen"));
        assert_eq!(resolve_provider_code("VolcEngine"), Some("ark"));
        assert!(find_template("kimi").is_some());
        assert!(find_template("unknown").is_none());
    }
}
