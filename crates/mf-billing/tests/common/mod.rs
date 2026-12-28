#![allow(dead_code)]

use chrono::{DateTime, FixedOffset, NaiveDate};
use mf_billing::{
    compile_price_book, price, Charge, FxRate, FxSnapshot, HolidaySet, PriceBookConfig, PriceError,
    PriceInput, PriceItemConfig, Rate, UsageDoc,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn path(value: &str) -> Value {
    Value::String(value.to_owned())
}

pub fn linear(sources: Vec<Value>) -> Value {
    json!({ "sources": sources })
}

pub fn source(sign: i64, paths: &[&str]) -> Value {
    json!({
        "paths": paths.iter().map(|p| Value::String((*p).to_owned())).collect::<Vec<_>>(),
        "sign": sign
    })
}

pub fn array_source(sign: i64, array: Value) -> Value {
    json!({ "sign": sign, "array": array })
}

fn arr(path: &str, modality: &str) -> Value {
    json!({"path": path, "where": {"modality": modality}, "value_field": "tokenCount", "agg": "sum"})
}

/// 内置 provider 映射模板（与 ADR-007 §5.3 / REQ-035 种子模板一致，并补充扩展协议）。
pub fn template(provider: &str) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    match provider {
        "openai" => {
            map.insert(
                "text_input".into(),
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
            );
            map.insert(
                "text_output".into(),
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
            );
            map.insert(
                "image_input_tokens".into(),
                path("usage.prompt_tokens_details.image_tokens"),
            );
            map.insert(
                "audio_input_tokens".into(),
                path("usage.prompt_tokens_details.audio_tokens"),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert("cache_write_m".into(), path("usage.cache_write_tokens"));
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
            map.insert(
                "audio_output_tokens".into(),
                path("usage.completion_tokens_details.audio_tokens"),
            );
        }
        "openai_responses" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.input_tokens"]),
                    source(-1, &["usage.input_tokens_details.cached_tokens"]),
                    source(-1, &["usage.cache_write_tokens"]),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.input_tokens_details.cached_tokens"),
            );
            map.insert(
                "cache_write_m".into(),
                linear(vec![source(
                    1,
                    &[
                        "usage.cache_write_tokens_details.ttl_30m_tokens",
                        "usage.cache_write_tokens",
                    ],
                )]),
            );
            map.insert(
                "cache_write_h".into(),
                path("usage.cache_write_tokens_details.ttl_12h_tokens"),
            );
            map.insert(
                "text_output".into(),
                linear(vec![
                    source(1, &["usage.output_tokens"]),
                    source(-1, &["usage.output_tokens_details.reasoning_tokens"]),
                ]),
            );
            map.insert(
                "reasoning_output".into(),
                path("usage.output_tokens_details.reasoning_tokens"),
            );
        }
        "openai_realtime" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.input_token_details.text_tokens"]),
                    source(
                        -1,
                        &["usage.input_token_details.cached_tokens_details.text"],
                    ),
                ]),
            );
            map.insert(
                "audio_input_tokens".into(),
                linear(vec![
                    source(1, &["usage.input_token_details.audio_tokens"]),
                    source(
                        -1,
                        &["usage.input_token_details.cached_tokens_details.audio"],
                    ),
                ]),
            );
            map.insert(
                "image_input_tokens".into(),
                linear(vec![
                    source(1, &["usage.input_token_details.image_tokens"]),
                    source(
                        -1,
                        &["usage.input_token_details.cached_tokens_details.image"],
                    ),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.input_token_details.cached_tokens"),
            );
            map.insert(
                "text_output".into(),
                path("usage.output_token_details.text_tokens"),
            );
            map.insert(
                "audio_output_tokens".into(),
                path("usage.output_token_details.audio_tokens"),
            );
        }
        "openai_images" => {
            map.insert(
                "text_input".into(),
                path("usage.input_tokens_details.text_tokens"),
            );
            map.insert(
                "image_input_tokens".into(),
                path("usage.input_tokens_details.image_tokens"),
            );
            map.insert("image_output_tokens".into(), path("usage.output_tokens"));
        }
        "openai_audio_tokens" => {
            map.insert(
                "text_input".into(),
                linear(vec![source(1, &["usage.input_token_details.text_tokens"])]),
            );
            map.insert(
                "audio_input_tokens".into(),
                path("usage.input_token_details.audio_tokens"),
            );
            map.insert("text_output".into(), path("usage.output_tokens"));
        }
        "openai_audio_duration" => {
            map.insert("audio_input_seconds".into(), path("usage.seconds"));
        }
        "anthropic" => {
            map.insert("text_input".into(), path("usage.input_tokens"));
            map.insert(
                "text_output".into(),
                linear(vec![
                    source(1, &["usage.output_tokens"]),
                    source(-1, &["usage.output_tokens_details.thinking_tokens"]),
                ]),
            );
            map.insert(
                "reasoning_output".into(),
                path("usage.output_tokens_details.thinking_tokens"),
            );
            map.insert("cache_read".into(), path("usage.cache_read_input_tokens"));
            map.insert(
                "cache_write_m".into(),
                linear(vec![source(
                    1,
                    &[
                        "usage.cache_creation.ephemeral_5m_input_tokens",
                        "usage.cache_creation_input_tokens",
                    ],
                )]),
            );
            map.insert(
                "cache_write_h".into(),
                path("usage.cache_creation.ephemeral_1h_input_tokens"),
            );
            map.insert(
                "web_search".into(),
                path("usage.server_tool_use.web_search_requests"),
            );
        }
        "gemini" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    array_source(1, arr("usage.promptTokensDetails", "TEXT")),
                    array_source(-1, arr("usage.cacheTokensDetails", "TEXT")),
                ]),
            );
            map.insert(
                "image_input_tokens".into(),
                linear(vec![
                    array_source(1, arr("usage.promptTokensDetails", "IMAGE")),
                    array_source(-1, arr("usage.cacheTokensDetails", "IMAGE")),
                ]),
            );
            map.insert(
                "audio_input_tokens".into(),
                linear(vec![
                    array_source(1, arr("usage.promptTokensDetails", "AUDIO")),
                    array_source(-1, arr("usage.cacheTokensDetails", "AUDIO")),
                ]),
            );
            map.insert(
                "video_input_tokens".into(),
                linear(vec![
                    array_source(1, arr("usage.promptTokensDetails", "VIDEO")),
                    array_source(-1, arr("usage.cacheTokensDetails", "VIDEO")),
                ]),
            );
            map.insert(
                "cache_read".into(),
                linear(vec![array_source(
                    1,
                    json!({"path": "usage.cacheTokensDetails", "value_field": "tokenCount", "agg": "sum"}),
                )]),
            );
            map.insert(
                "text_output".into(),
                linear(vec![array_source(
                    1,
                    arr("usage.candidatesTokensDetails", "TEXT"),
                )]),
            );
            map.insert(
                "image_output_tokens".into(),
                linear(vec![array_source(
                    1,
                    arr("usage.candidatesTokensDetails", "IMAGE"),
                )]),
            );
            map.insert("reasoning_output".into(), path("usage.thoughtsTokenCount"));
        }
        "bedrock" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.inputTokens"]),
                    source(-1, &["usage.cacheReadInputTokens"]),
                    array_source(
                        -1,
                        json!({"path": "usage.cacheDetails", "value_field": "inputTokens", "agg": "sum"}),
                    ),
                ]),
            );
            map.insert("text_output".into(), path("usage.outputTokens"));
            map.insert("cache_read".into(), path("usage.cacheReadInputTokens"));
            map.insert(
                "cache_write_m".into(),
                linear(vec![array_source(
                    1,
                    json!({"path": "usage.cacheDetails", "where": {"ttl": "5m"}, "value_field": "inputTokens", "agg": "sum"}),
                )]),
            );
            map.insert(
                "cache_write_h".into(),
                linear(vec![array_source(
                    1,
                    json!({"path": "usage.cacheDetails", "where": {"ttl": "1h"}, "value_field": "inputTokens", "agg": "sum"}),
                )]),
            );
        }
        "deepseek" => {
            map.insert(
                "cache_read".into(),
                linear(vec![source(
                    1,
                    &[
                        "usage.prompt_cache_hit_tokens",
                        "usage.prompt_tokens_details.cached_tokens",
                    ],
                )]),
            );
            map.insert(
                "text_input".into(),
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
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
        }
        "moonshot" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.prompt_tokens", "usage.input_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cache_write_tokens"]),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert(
                "cache_write_m".into(),
                path("usage.prompt_tokens_details.cache_write_tokens"),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
        }
        "qwen" => {
            map.insert(
                "text_input".into(),
                path("usage.input_tokens_details.text_tokens"),
            );
            map.insert(
                "image_input_tokens".into(),
                path("usage.input_tokens_details.image_tokens"),
            );
            map.insert(
                "video_input_tokens".into(),
                path("usage.input_tokens_details.video_tokens"),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert(
                "text_output".into(),
                path("usage.output_tokens_details.text_tokens"),
            );
            map.insert(
                "reasoning_output".into(),
                path("usage.output_tokens_details.reasoning_tokens"),
            );
        }
        "ark" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.prompt_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
            map.insert("image_output_count".into(), path("usage.generated_images"));
            map.insert("image_input_count".into(), path("usage.input_images"));
        }
        "wan" => {
            map.insert(
                "video_output_seconds".into(),
                linear(vec![source(1, &["response.duration", "request.duration"])]),
            );
            map.insert("video_input_seconds".into(), path("request.video_duration"));
        }
        "zhipu" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.prompt_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
        }
        "minimax" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.prompt_tokens", "usage.input_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                ]),
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
        }
        "openrouter" => {
            map.insert(
                "text_input".into(),
                linear(vec![
                    source(1, &["usage.prompt_tokens"]),
                    source(-1, &["usage.prompt_tokens_details.cached_tokens"]),
                ]),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
        }
        "xai" => {
            map.insert(
                "text_input".into(),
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
            );
            map.insert(
                "cache_read".into(),
                path("usage.prompt_tokens_details.cached_tokens"),
            );
            map.insert("text_output".into(), path("usage.completion_tokens"));
            map.insert(
                "reasoning_output".into(),
                path("usage.completion_tokens_details.reasoning_tokens"),
            );
        }
        "whisper" => {
            map.insert("audio_input_seconds".into(), path("usage.seconds"));
        }
        other => panic!("unknown provider template {other}"),
    }
    map
}

#[derive(Debug, Deserialize)]
pub struct FixtureFile {
    pub cases: Vec<FixtureCase>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureFx {
    pub market_rate: Value,
    #[serde(default)]
    pub markup_bp: Option<i32>,
    #[serde(default)]
    pub rate_id: Option<String>,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Deserialize)]
pub struct FixtureItem {
    pub item_code: String,
    pub unit: String,
    pub category: String,
    #[serde(default = "default_per_units")]
    pub per_units: i64,
    pub prices: BTreeMap<String, i64>,
    #[serde(default)]
    pub cost_prices: BTreeMap<String, i64>,
    #[serde(default)]
    pub cost_mode: Option<String>,
    #[serde(default)]
    pub cost_mapping: Option<Value>,
    #[serde(default)]
    pub status: Option<String>,
}

fn default_per_units() -> i64 {
    1_000_000
}

#[derive(Debug, Deserialize)]
pub struct FixtureBook {
    #[serde(default)]
    pub tier_scheme: Option<Value>,
    #[serde(default)]
    pub schedule: Option<Value>,
    pub items: Vec<FixtureItem>,
    #[serde(default)]
    pub mappings: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize)]
pub struct ExpectLine {
    pub item_code: String,
    #[serde(default)]
    pub qty_micro: Option<i64>,
    #[serde(default)]
    pub unit_price_micro: Option<i64>,
    #[serde(default)]
    pub per_units: Option<i64>,
    #[serde(default)]
    pub amount_pricing_micro: Option<i64>,
    #[serde(default)]
    pub cost_amount_pricing_micro: Option<i64>,
    #[serde(default)]
    pub amount_market_cny_micro: Option<i64>,
    #[serde(default)]
    pub amount_cny_micro: Option<i64>,
    #[serde(default)]
    pub fx_cost_cny_micro: Option<i64>,
    #[serde(default)]
    pub cost_amount_cny_micro: Option<i64>,
    #[serde(default)]
    pub cost_fx_rate: Option<String>,
    #[serde(default)]
    pub fx_market_rate: Option<String>,
    #[serde(default)]
    pub fx_effective_rate: Option<String>,
    #[serde(default)]
    pub fx_markup_bp: Option<i32>,
    #[serde(default)]
    pub mapping_miss: Option<bool>,
    #[serde(default)]
    pub time_multiplier_bp: Option<i32>,
    #[serde(default)]
    pub group_multiplier_bp: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureExpect {
    #[serde(default)]
    pub pricing_currency: Option<String>,
    #[serde(default)]
    pub level_key: Option<String>,
    #[serde(default)]
    pub schedule_rule_key: Option<String>,
    #[serde(default)]
    pub lines: Vec<ExpectLine>,
    #[serde(default)]
    pub total_pricing_micro: Option<i64>,
    #[serde(default)]
    pub total_market_cny_micro: Option<i64>,
    #[serde(default)]
    pub charge_cny_micro: Option<i64>,
    #[serde(default)]
    pub fx_cost_cny_micro: Option<i64>,
    #[serde(default)]
    pub cost_cny_micro: Option<i64>,
    #[serde(default)]
    pub margin_cny_micro: Option<i64>,
    #[serde(default)]
    pub mapping_misses: Vec<String>,
    #[serde(default)]
    pub flags_mapping_miss: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureCase {
    pub name: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub group_bp: Option<i32>,
    #[serde(default)]
    pub fx: BTreeMap<String, FixtureFx>,
    #[serde(default)]
    pub requested_at: Option<String>,
    #[serde(default)]
    pub holidays: Vec<String>,
    pub book: FixtureBook,
    pub usage_doc: Value,
    pub expect: FixtureExpect,
}

pub fn run_case(case: &FixtureCase) -> Result<Charge, PriceError> {
    let mut mappings = if case.provider.is_empty() {
        BTreeMap::new()
    } else {
        template(&case.provider)
    };
    for (key, value) in &case.book.mappings {
        mappings.insert(key.clone(), value.clone());
    }
    let items = case
        .book
        .items
        .iter()
        .map(|item| PriceItemConfig {
            item_code: item.item_code.clone(),
            unit: item.unit.clone(),
            category: item.category.clone(),
            per_units: item.per_units,
            prices: item.prices.clone(),
            cost_prices: item.cost_prices.clone(),
            cost_mode: item.cost_mode.clone().unwrap_or_default(),
            cost_mapping: item.cost_mapping.clone(),
            status: item.status.clone().unwrap_or_default(),
        })
        .collect();
    let config = PriceBookConfig {
        alias_id: None,
        alias_name: case.name.clone(),
        currency: case.currency.clone().unwrap_or_else(|| "CNY".to_owned()),
        tier_scheme: case
            .book
            .tier_scheme
            .clone()
            .unwrap_or_else(|| json!({"levels": []})),
        schedule: case.book.schedule.clone().unwrap_or_else(|| json!({})),
        items,
        mappings,
        config_revision: Some(7),
    };
    let book = compile_price_book(&config)?;
    let mut fx = FxSnapshot::empty();
    for (currency, rate) in &case.fx {
        let market = Rate::parse_json(&rate.market_rate)?;
        let fx_rate = FxRate::new(market, rate.markup_bp.unwrap_or(0))?;
        fx.insert(
            currency.clone(),
            fx_rate.with_metadata(rate.rate_id.clone(), rate.source.clone(), None),
        );
    }
    let doc: UsageDoc = serde_json::from_value(case.usage_doc.clone())
        .expect("fixture usage_doc must deserialize to UsageDoc");
    let requested_at: DateTime<FixedOffset> = case
        .requested_at
        .as_deref()
        .map(|raw| DateTime::parse_from_rfc3339(raw).expect("fixture requested_at"))
        .unwrap_or_else(|| {
            DateTime::parse_from_rfc3339("2026-01-05T10:00:00+08:00").expect("default time")
        });
    let holidays = HolidaySet::from_dates(
        case.holidays
            .iter()
            .map(|raw| raw.parse::<NaiveDate>().expect("fixture holiday date")),
    );
    price(&PriceInput {
        doc: &doc,
        book: &book,
        fx: &fx,
        group_bp: case.group_bp.unwrap_or(10_000),
        channel_discount_bp: 10_000,
        sale_discount_source: "none",
        requested_at,
        holidays: &holidays,
    })
}

pub fn assert_case(case: &FixtureCase, charge: &Charge) {
    let expect = &case.expect;
    if let Some(currency) = &expect.pricing_currency {
        assert_eq!(&charge.pricing_currency, currency, "{}", case.name);
    }
    if let Some(level_key) = &expect.level_key {
        assert_eq!(&charge.level_key, level_key, "{}", case.name);
    }
    assert_eq!(
        charge.schedule_rule_key, expect.schedule_rule_key,
        "{} schedule_rule_key",
        case.name
    );
    assert_eq!(
        charge.mapping_misses, expect.mapping_misses,
        "{} mapping_misses",
        case.name
    );
    if let Some(flag) = expect.flags_mapping_miss {
        assert_eq!(charge.flags.mapping_miss, flag, "{}", case.name);
    }
    assert_eq!(
        charge.lines.len(),
        expect.lines.len(),
        "{} line count",
        case.name
    );
    for (line, expected) in charge.lines.iter().zip(expect.lines.iter()) {
        assert_eq!(
            line.item_code, expected.item_code,
            "{} line order",
            case.name
        );
        macro_rules! check {
            ($field:ident) => {
                if let Some(value) = expected.$field {
                    assert_eq!(
                        line.$field,
                        value,
                        "{} {} {}",
                        case.name,
                        expected.item_code,
                        stringify!($field)
                    );
                }
            };
        }
        check!(qty_micro);
        check!(unit_price_micro);
        check!(per_units);
        check!(amount_pricing_micro);
        check!(cost_amount_pricing_micro);
        check!(amount_market_cny_micro);
        check!(amount_cny_micro);
        check!(fx_cost_cny_micro);
        check!(cost_amount_cny_micro);
        check!(fx_markup_bp);
        check!(mapping_miss);
        check!(time_multiplier_bp);
        check!(group_multiplier_bp);
        if let Some(value) = &expected.cost_fx_rate {
            assert_eq!(
                line.cost_fx_rate.format_decimal(),
                *value,
                "{} cost_fx_rate",
                case.name
            );
        }
        if let Some(value) = &expected.fx_market_rate {
            assert_eq!(
                line.fx_market_rate.format_decimal(),
                *value,
                "{} fx_market_rate",
                case.name
            );
        }
        if let Some(value) = &expected.fx_effective_rate {
            assert_eq!(
                line.fx_effective_rate.format_decimal(),
                *value,
                "{} fx_effective_rate",
                case.name
            );
        }
    }
    if let Some(value) = expect.total_pricing_micro {
        assert_eq!(
            charge.total_pricing_micro, value,
            "{} total_pricing_micro",
            case.name
        );
    }
    if let Some(value) = expect.total_market_cny_micro {
        assert_eq!(
            charge.total_market_cny_micro, value,
            "{} total_market_cny_micro",
            case.name
        );
    }
    if let Some(value) = expect.charge_cny_micro {
        assert_eq!(
            charge.charge_cny_micro, value,
            "{} charge_cny_micro",
            case.name
        );
    }
    if let Some(value) = expect.fx_cost_cny_micro {
        assert_eq!(
            charge.fx_cost_cny_micro, value,
            "{} fx_cost_cny_micro",
            case.name
        );
    }
    if let Some(value) = expect.cost_cny_micro {
        assert_eq!(charge.cost_cny_micro, value, "{} cost_cny_micro", case.name);
    }
    if let Some(value) = expect.margin_cny_micro {
        assert_eq!(
            charge.margin_cny_micro, value,
            "{} margin_cny_micro",
            case.name
        );
    }
}

pub fn load_cases(file: &str) -> FixtureFile {
    let path = format!("{}/tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("parse {path}: {error}"))
}
