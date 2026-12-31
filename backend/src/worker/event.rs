//! 网关计费事件（schema v1）解析与规范化：payload JSON → `UsageEvent`。

use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

const ERROR_CLASSES: [&str; 13] = [
    "auth",
    "permission",
    "rate_limited",
    "quota_exhausted",
    "invalid_request",
    "context_length",
    "content_filtered",
    "overloaded",
    "upstream_unavailable",
    "timeout_phase",
    "stream_broken",
    "client_canceled",
    "internal",
];

const MAX_ERROR_MESSAGE_CHARS: usize = 1000;

#[derive(Debug, thiserror::Error)]
pub enum EventError {
    #[error("invalid event JSON: {0}")]
    Json(String),
    #[error("invalid usage event: {0}")]
    Invalid(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenCounts {
    pub prompt: i64,
    pub completion: i64,
    pub cached_input: i64,
    pub cache_write: i64,
    pub reasoning: i64,
    pub total: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttemptEvent {
    pub attempt_index: i32,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub upstream_model: String,
    pub status: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub error_message: String,
    pub ttft_ms: Option<i32>,
    pub upstream_ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub queue_ms: i32,
    pub perf: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChargeLineEvent {
    pub item_code: String,
    pub alias_name: String,
    pub upstream_model: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub provider_name: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub channel_key_id: Option<Uuid>,
    pub channel_key_label: String,
    pub trace_id: String,
    pub upstream_request_id: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub upstream_error: Value,
    pub stream: bool,
    pub attempt_count: i32,
    pub queue_ms: i32,
    pub ttft_ms: Option<i32>,
    pub upstream_ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub upstream_duration_ms: i32,
    pub output_tps: Option<f64>,
    pub gateway_node: String,
    pub inflight_at_start: Option<i32>,
    pub perf: Value,
    pub qty_micro: i64,
    pub unit: String,
    pub level_key: String,
    pub unit_price_micro: i64,
    pub per_units: i64,
    pub time_rule_key: Option<String>,
    pub time_multiplier_bp: i32,
    pub group_multiplier_bp: i32,
    pub channel_discount_bp: i32,
    pub sale_discount_source: String,
    pub pricing_currency: String,
    pub amount_pricing_micro: i64,
    pub fx_rate_id: Option<Uuid>,
    pub fx_market_rate: String,
    pub fx_effective_rate: String,
    pub fx_markup_bp: i32,
    pub fx_source: String,
    pub fx_fetched_at: Option<DateTime<Utc>>,
    pub amount_market_cny_micro: i64,
    pub amount_cny_micro: i64,
    pub fx_cost_cny_micro: i64,
    pub cost_amount_pricing_micro: i64,
    pub cost_fx_rate: String,
    pub cost_amount_cny_micro: i64,
    pub mapping_miss: bool,
    pub snapshot: Value,
}

/// 事件中单个计费行之外的所有顶层字段（已校验/规范化）。
#[derive(Clone, Debug)]
pub struct UsageEvent {
    pub schema_version: i64,
    pub request_id: String,
    pub tenant_id: Uuid,
    pub key_id: Option<Uuid>,
    pub key_prefix: String,
    pub key_name: String,
    pub client_ip: String,
    pub user_agent: String,
    pub user_id: Option<Uuid>,
    /// 对外模型别名快照（usage_requests.model）。
    pub model: String,
    pub upstream_model: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub provider_name: String,
    pub channel_id: Option<Uuid>,
    pub channel_name: String,
    pub trace_id: String,
    pub upstream_request_id: String,
    pub status: String,
    pub outcome: String,
    pub error_class: Option<String>,
    pub http_status: Option<i32>,
    pub upstream_error: Value,
    pub error_message: String,
    pub requested_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub stream: bool,
    pub attempt_count: i32,
    pub queue_ms: i32,
    pub ttft_ms: Option<i32>,
    pub upstream_ttft_ms: Option<i32>,
    pub duration_ms: i32,
    pub upstream_duration_ms: i32,
    pub output_tps: Option<f64>,
    pub gateway_node: String,
    pub inflight_at_start: Option<i32>,
    pub perf: Value,
    pub raw_usage: Value,
    pub usage: Value,
    pub charge: Option<Value>,
    pub charge_cny_micro: i64,
    pub cost_cny_micro: i64,
    pub reserve_amount_micro: i64,
    /// 仅 `strict` 或 `soft`。
    pub reserve_mode: String,
    pub config_revision: Option<i64>,
    pub estimated: bool,
    pub pricing_currency: Option<String>,
    pub fx_market_rate: Option<String>,
    pub fx_effective_rate: Option<String>,
    pub fx_markup_bp: Option<i32>,
    pub fx_source: Option<String>,
    pub fx_fetched_at: Option<DateTime<Utc>>,
    pub entry_protocol: String,
    pub protocol: String,
    pub model_version: String,
    pub version_id: Option<Uuid>,
    pub tokens: TokenCounts,
    pub attempts: Vec<AttemptEvent>,
    pub lines: Vec<ChargeLineEvent>,
    /// 解析阶段发现的可告警问题（非空字段缺失、非法枚举被忽略等）。
    pub warnings: Vec<String>,
}

impl UsageEvent {
    pub fn parse(payload: &str) -> Result<Self, EventError> {
        let root: Value =
            serde_json::from_str(payload).map_err(|err| EventError::Json(err.to_string()))?;
        let Some(object) = root.as_object() else {
            return Err(EventError::Invalid(
                "payload must be a JSON object".to_owned(),
            ));
        };
        let schema_version = object
            .get("schema_version")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        if schema_version != 1 {
            return Err(EventError::Invalid(format!(
                "unsupported schema_version {schema_version}"
            )));
        }
        let request_id = str_field(&root, "request_id").unwrap_or_default();
        if request_id.trim().is_empty() {
            return Err(EventError::Invalid("missing request_id".to_owned()));
        }
        let tenant_id = parse_uuid_value(root.get("tenant_id"))
            .ok_or_else(|| EventError::Invalid("missing or invalid tenant_id".to_owned()))?;

        let context = root.get("context").cloned().unwrap_or(Value::Null);
        let top_str = |key: &str| -> Option<String> {
            root.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let ctx_str = |key: &str| -> Option<String> {
            context
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let pick =
            |key: &str| -> String { top_str(key).or_else(|| ctx_str(key)).unwrap_or_default() };

        let mut warnings: Vec<String> = Vec::new();

        let raw_status = top_str("status")
            .or_else(|| top_str("outcome"))
            .unwrap_or_default();
        let status = normalize_status(&raw_status)
            .ok_or_else(|| EventError::Invalid(format!("invalid status/outcome '{raw_status}'")))?;

        let raw_error_class = top_str("error_class").or_else(|| ctx_str("error_class"));
        let error_class = normalize_error_class(raw_error_class.as_deref());
        if let Some(raw) = raw_error_class.as_deref() {
            if !raw.is_empty() && error_class.is_none() {
                warnings.push(format!("unknown error_class '{raw}' ignored"));
            }
        }

        let model_alias = top_str("alias")
            .or_else(|| ctx_str("alias"))
            .or_else(|| top_str("model"))
            .or_else(|| ctx_str("model"))
            .unwrap_or_default();
        let upstream_model = pick("upstream_model");
        let provider_id = parse_uuid_value(root.get("provider_id"))
            .or_else(|| parse_uuid_value(context.get("provider_id")));
        let channel_id = parse_uuid_value(root.get("channel_id"))
            .or_else(|| parse_uuid_value(context.get("channel_id")));

        let stream = root.get("stream").and_then(Value::as_bool).unwrap_or(false);
        let raw_usage = json_object_or_empty(root.get("raw_usage"));
        let usage = json_object_or_empty(root.get("usage"));
        let tokens = extract_tokens(&usage, &raw_usage);
        let upstream_error = upstream_error_value(root.get("upstream_error"))
            .or_else(|| upstream_error_value(context.get("upstream_error")))
            .unwrap_or_else(|| json!({}));

        let charge = root
            .get("charge")
            .filter(|value| value.is_object())
            .cloned();

        let mut event = UsageEvent {
            schema_version,
            request_id,
            tenant_id,
            key_id: parse_uuid_value(root.get("key_id")),
            key_prefix: top_str("key_prefix").unwrap_or_default(),
            key_name: top_str("key_name").unwrap_or_default(),
            client_ip: bounded_meta_text(top_str("client_ip").or_else(|| ctx_str("client_ip")), 64),
            user_agent: bounded_meta_text(
                top_str("user_agent").or_else(|| ctx_str("user_agent")),
                512,
            ),
            user_id: parse_uuid_value(root.get("user_id")),
            model: model_alias,
            upstream_model,
            provider_id,
            provider_code: pick("provider_code"),
            provider_name: pick("provider_name"),
            channel_id,
            channel_name: pick("channel_name"),
            trace_id: pick("trace_id"),
            upstream_request_id: pick("upstream_request_id"),
            status: status.clone(),
            outcome: status,
            error_class,
            http_status: opt_i32(root.get("http_status"))
                .or_else(|| opt_i32(context.get("http_status"))),
            upstream_error,
            error_message: extract_error_message(&root),
            requested_at: parse_datetime(root.get("requested_at")),
            completed_at: parse_datetime(root.get("completed_at")),
            stream,
            attempt_count: nonneg_i32(root.get("attempt_count"), 0),
            queue_ms: nonneg_i32(root.get("queue_ms"), 0),
            ttft_ms: opt_nonneg_i32(root.get("ttft_ms")),
            upstream_ttft_ms: opt_nonneg_i32(root.get("upstream_ttft_ms")),
            duration_ms: nonneg_i32(root.get("duration_ms"), 0),
            upstream_duration_ms: nonneg_i32(root.get("upstream_duration_ms"), 0),
            output_tps: opt_nonneg_f64(root.get("output_tps")),
            gateway_node: top_str("gateway_node").unwrap_or_default(),
            inflight_at_start: opt_nonneg_i32(root.get("inflight_at_start")),
            perf: json_object_or_empty(root.get("perf")),
            raw_usage,
            usage,
            charge: charge.clone(),
            charge_cny_micro: 0,
            cost_cny_micro: 0,
            reserve_amount_micro: root
                .get("reserve_amount_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            reserve_mode: normalize_reserve_mode(root.get("reserve_mode"))?,
            config_revision: root
                .get("config_revision")
                .and_then(Value::as_i64)
                .or_else(|| {
                    charge
                        .as_ref()
                        .and_then(|value| value.get("config_revision"))
                        .and_then(Value::as_i64)
                }),
            estimated: root
                .get("estimated")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pricing_currency: None,
            fx_market_rate: None,
            fx_effective_rate: None,
            fx_markup_bp: None,
            fx_source: None,
            fx_fetched_at: None,
            entry_protocol: top_str("entry_protocol").unwrap_or_default(),
            protocol: top_str("protocol").unwrap_or_default(),
            model_version: top_str("model_version").unwrap_or_default(),
            version_id: parse_uuid_value(root.get("version_id")),
            tokens,
            attempts: Vec::new(),
            lines: Vec::new(),
            warnings: Vec::new(),
        };

        if let Some(charge_value) = charge.as_ref() {
            event.charge_cny_micro = charge_value
                .get("charge_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            event.cost_cny_micro = charge_value
                .get("cost_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            event.pricing_currency = normalize_currency(charge_value.get("pricing_currency"));
            if let Some(flags) = charge_value.get("flags") {
                if let Some(estimated) = flags.get("estimated").and_then(Value::as_bool) {
                    event.estimated = estimated;
                }
            }
            if let Some(fx) = charge_value.get("fx").filter(|value| value.is_object()) {
                event.fx_market_rate = rate_string(fx.get("market_rate"));
                event.fx_effective_rate = rate_string(fx.get("effective_rate"));
                event.fx_markup_bp = fx
                    .get("markup_bp")
                    .and_then(Value::as_i64)
                    .and_then(|value| i32::try_from(value).ok());
                event.fx_source = str_field(fx, "source");
                event.fx_fetched_at = parse_datetime(fx.get("fetched_at"));
            }
            event.lines = parse_charge_lines(charge_value, &event, &mut warnings);
        }

        event.attempts = parse_attempts(&event.perf, &event, &mut warnings);
        if event.model.trim().is_empty() {
            // 事件缺失 alias/model 时仍可落库，但记录告警。
            warnings.push("missing alias/model in event".to_owned());
        }
        event.warnings = warnings;
        Ok(event)
    }
}

fn parse_charge_lines(
    charge: &Value,
    event: &UsageEvent,
    warnings: &mut Vec<String>,
) -> Vec<ChargeLineEvent> {
    let Some(raw_lines) = charge.get("lines").and_then(Value::as_array) else {
        return Vec::new();
    };
    let charge_alias = str_field(charge, "alias_name").unwrap_or_default();
    let charge_pricing_currency = normalize_currency(charge.get("pricing_currency"));
    let mut lines = Vec::with_capacity(raw_lines.len());
    for (idx, raw) in raw_lines.iter().enumerate() {
        let Some(line) = raw.as_object() else {
            warnings.push(format!("charge line #{idx} is not an object; skipped"));
            continue;
        };
        let item_code = line
            .get("item_code")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_default()
            .to_owned();
        if item_code.is_empty() {
            warnings.push(format!("charge line #{idx} missing item_code; skipped"));
            continue;
        }
        let context = line.get("context").cloned().unwrap_or(Value::Null);
        let ctx_str = |key: &str| -> Option<String> {
            context
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };

        let alias_name = ctx_str("model")
            .or_else(|| ctx_str("alias"))
            .filter(|value| !value.is_empty())
            .or_else(|| (!charge_alias.is_empty()).then(|| charge_alias.clone()))
            .or_else(|| (!event.model.is_empty()).then(|| event.model.clone()))
            .unwrap_or_default();
        if alias_name.is_empty() {
            warnings.push(format!(
                "charge line {} ({item_code}) missing alias_name; using empty string",
                idx + 1
            ));
        }
        let provider_code = ctx_str("provider_code")
            .or_else(|| (!event.provider_code.is_empty()).then(|| event.provider_code.clone()))
            .unwrap_or_default();
        if provider_code.is_empty() {
            warnings.push(format!(
                "charge line {} ({item_code}) missing provider_code; using empty string",
                idx + 1
            ));
        }
        let channel_name = ctx_str("channel_name")
            .or_else(|| (!event.channel_name.is_empty()).then(|| event.channel_name.clone()))
            .unwrap_or_default();
        if channel_name.is_empty() {
            warnings.push(format!(
                "charge line {} ({item_code}) missing channel_name; using empty string",
                idx + 1
            ));
        }
        let trace_id = ctx_str("trace_id")
            .or_else(|| (!event.trace_id.is_empty()).then(|| event.trace_id.clone()))
            .unwrap_or_default();
        if trace_id.is_empty() {
            warnings.push(format!(
                "charge line {} ({item_code}) missing trace_id; using empty string",
                idx + 1
            ));
        }

        let upstream_model = ctx_str("upstream_model")
            .or_else(|| (!event.upstream_model.is_empty()).then(|| event.upstream_model.clone()))
            .unwrap_or_default();
        let provider_name = ctx_str("provider_name")
            .or_else(|| (!event.provider_name.is_empty()).then(|| event.provider_name.clone()))
            .unwrap_or_default();
        let upstream_request_id = ctx_str("upstream_request_id")
            .or_else(|| {
                (!event.upstream_request_id.is_empty()).then(|| event.upstream_request_id.clone())
            })
            .unwrap_or_default();
        let provider_id = parse_uuid_value(context.get("provider_id")).or(event.provider_id);
        let channel_id = parse_uuid_value(context.get("channel_id")).or(event.channel_id);
        let channel_key_id = parse_uuid_value(context.get("channel_key_id"));
        let channel_key_label = ctx_str("channel_key_label").unwrap_or_default();

        let raw_error_class = ctx_str("error_class").or_else(|| event.error_class.clone());
        let error_class = normalize_error_class(raw_error_class.as_deref());
        if let Some(raw_class) = raw_error_class.as_deref() {
            if !raw_class.is_empty() && error_class.is_none() {
                warnings.push(format!(
                    "charge line {} ({item_code}) unknown error_class '{raw_class}' ignored",
                    idx + 1
                ));
            }
        }
        let http_status = opt_i32(context.get("http_status")).or(event.http_status);
        let upstream_error = upstream_error_value(context.get("upstream_error"))
            .or_else(|| (!event.upstream_error.is_null()).then(|| event.upstream_error.clone()))
            .unwrap_or_else(|| json!({}));

        let pricing_currency = normalize_currency(line.get("pricing_currency"))
            .or(charge_pricing_currency.clone())
            .or_else(|| event.pricing_currency.clone())
            .unwrap_or_else(|| "CNY".to_owned());
        let level_key = line
            .get("level_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("default")
            .to_owned();
        let per_units = line
            .get("per_units")
            .and_then(Value::as_i64)
            .filter(|value| *value > 0)
            .unwrap_or(1);
        let qty_micro = line
            .get("qty_micro")
            .or_else(|| line.get("quantity_micro"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        let time_rule_key = line
            .get("time_rule_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);

        lines.push(ChargeLineEvent {
            item_code,
            alias_name,
            upstream_model,
            provider_id,
            provider_code,
            provider_name,
            channel_id,
            channel_name,
            channel_key_id,
            channel_key_label,
            trace_id,
            upstream_request_id,
            error_class,
            http_status,
            upstream_error,
            stream: event.stream,
            attempt_count: event.attempt_count,
            queue_ms: event.queue_ms,
            ttft_ms: event.ttft_ms,
            upstream_ttft_ms: event.upstream_ttft_ms,
            duration_ms: event.duration_ms,
            upstream_duration_ms: event.upstream_duration_ms,
            output_tps: event.output_tps,
            gateway_node: event.gateway_node.clone(),
            inflight_at_start: event.inflight_at_start,
            perf: event.perf.clone(),
            qty_micro,
            unit: line
                .get("unit")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            level_key,
            unit_price_micro: line
                .get("unit_price_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            per_units,
            time_rule_key,
            time_multiplier_bp: nonneg_i32(line.get("time_multiplier_bp"), 10_000),
            group_multiplier_bp: nonneg_i32(line.get("group_multiplier_bp"), 10_000),
            channel_discount_bp: nonneg_i32(line.get("channel_discount_bp"), 10_000),
            sale_discount_source: line
                .get("sale_discount_source")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("none")
                .to_owned(),
            pricing_currency,
            amount_pricing_micro: line
                .get("amount_pricing_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            fx_rate_id: parse_uuid_value(line.get("fx_rate_id")),
            fx_market_rate: rate_string(line.get("fx_market_rate"))
                .unwrap_or_else(|| "1.0000000000".to_owned()),
            fx_effective_rate: rate_string(line.get("fx_effective_rate"))
                .unwrap_or_else(|| "1.0000000000".to_owned()),
            fx_markup_bp: line
                .get("fx_markup_bp")
                .and_then(Value::as_i64)
                .map(|value| i32::try_from(value.clamp(0, i32::MAX as i64)).unwrap_or(0))
                .unwrap_or(0),
            fx_source: line
                .get("fx_source")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            fx_fetched_at: parse_datetime(line.get("fx_fetched_at")),
            amount_market_cny_micro: line
                .get("amount_market_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            amount_cny_micro: line
                .get("amount_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            fx_cost_cny_micro: line
                .get("fx_cost_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            cost_amount_pricing_micro: line
                .get("cost_amount_pricing_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            cost_fx_rate: rate_string(line.get("cost_fx_rate"))
                .unwrap_or_else(|| "1.0000000000".to_owned()),
            cost_amount_cny_micro: line
                .get("cost_amount_cny_micro")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0),
            mapping_miss: line
                .get("mapping_miss")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            snapshot: line
                .get("snapshot")
                .filter(|value| value.is_object())
                .cloned()
                .unwrap_or_else(|| json!({})),
        });
    }
    lines
}

fn parse_attempts(
    perf: &Value,
    event: &UsageEvent,
    warnings: &mut Vec<String>,
) -> Vec<AttemptEvent> {
    let Some(raw_attempts) = perf.get("attempts").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut attempts = Vec::with_capacity(raw_attempts.len());
    for (idx, raw) in raw_attempts.iter().enumerate() {
        let Some(attempt) = raw.as_object() else {
            warnings.push(format!("perf.attempts[{idx}] is not an object; skipped"));
            continue;
        };
        let attempt_index = attempt
            .get("attempt_index")
            .and_then(Value::as_i64)
            .filter(|value| *value >= 1)
            .map(|value| i32::try_from(value).unwrap_or(i32::MAX))
            .unwrap_or_else(|| i32::try_from(idx + 1).unwrap_or(1));
        let status = match attempt.get("status").and_then(Value::as_str) {
            Some("success") => "success",
            _ => "error",
        }
        .to_owned();
        let raw_error_class = attempt
            .get("error_class")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let error_class = normalize_error_class(raw_error_class);
        if let Some(raw_class) = raw_error_class {
            if error_class.is_none() {
                warnings.push(format!(
                    "perf.attempts[{idx}] unknown error_class '{raw_class}' ignored"
                ));
            }
        }
        let upstream_model = attempt
            .get("upstream_model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| event.upstream_model.clone());
        let error_message = attempt
            .get("error_message")
            .and_then(Value::as_str)
            .map(|value| value.chars().take(MAX_ERROR_MESSAGE_CHARS).collect())
            .unwrap_or_default();
        attempts.push(AttemptEvent {
            attempt_index,
            channel_id: parse_uuid_value(attempt.get("channel_id")),
            channel_name: attempt
                .get("channel_name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            upstream_model,
            status,
            error_class,
            http_status: opt_i32(attempt.get("http_status")),
            error_message,
            ttft_ms: opt_nonneg_i32(attempt.get("ttft_ms")),
            upstream_ttft_ms: opt_nonneg_i32(attempt.get("upstream_ttft_ms")),
            duration_ms: nonneg_i32(attempt.get("duration_ms"), 0),
            queue_ms: nonneg_i32(attempt.get("queue_ms"), 0),
            perf: attempt
                .get("perf")
                .filter(|value| value.is_object())
                .cloned()
                .unwrap_or_else(|| json!({})),
        });
    }
    attempts
}

fn extract_tokens(usage: &Value, raw: &Value) -> TokenCounts {
    let gemini_completion = |value: &Value| -> i64 {
        number_at(value, &[&["candidatesTokenCount"]])
            .max(0)
            .saturating_add(number_at(value, &[&["thoughtsTokenCount"]]).max(0))
    };
    let prompt = nonzero_or(
        number_at(
            usage,
            &[&["prompt_tokens"], &["input_tokens"], &["promptTokenCount"]],
        )
        .max(0),
        number_at(
            raw,
            &[&["prompt_tokens"], &["input_tokens"], &["promptTokenCount"]],
        )
        .max(0),
    );
    let completion = nonzero_or(
        number_at(usage, &[&["completion_tokens"], &["output_tokens"]]).max(0),
        nonzero_or(
            number_at(raw, &[&["completion_tokens"], &["output_tokens"]]).max(0),
            nonzero_or(gemini_completion(usage), gemini_completion(raw)),
        ),
    );
    let cached_paths: [&[&str]; 5] = [
        &["prompt_tokens_details", "cached_tokens"],
        &["input_tokens_details", "cached_tokens"],
        &["cache_read_input_tokens"],
        &["cached_input_tokens"],
        &["cachedContentTokenCount"],
    ];
    let cache_write_paths: [&[&str]; 6] = [
        &["prompt_tokens_details", "cache_write_tokens"],
        &["input_tokens_details", "cache_write_tokens"],
        &["prompt_tokens_details", "cache_creation_tokens"],
        &["input_tokens_details", "cache_creation_tokens"],
        &["cache_creation_input_tokens"],
        &["cache_write_tokens"],
    ];
    let reasoning_paths: [&[&str]; 5] = [
        &["completion_tokens_details", "reasoning_tokens"],
        &["output_tokens_details", "reasoning_tokens"],
        &["output_tokens_details", "thinking_tokens"],
        &["reasoning_tokens"],
        &["thoughtsTokenCount"],
    ];
    let cached_input = nonzero_or(
        number_at(raw, &cached_paths).max(0),
        number_at(usage, &cached_paths).max(0),
    );
    let cache_write = nonzero_or(
        number_at(raw, &cache_write_paths).max(0),
        number_at(usage, &cache_write_paths).max(0),
    );
    let reasoning = nonzero_or(
        number_at(raw, &reasoning_paths).max(0),
        number_at(usage, &reasoning_paths).max(0),
    );
    let total = nonzero_or(
        number_at(usage, &[&["total_tokens"], &["totalTokenCount"]]).max(0),
        nonzero_or(
            number_at(raw, &[&["total_tokens"], &["totalTokenCount"]]).max(0),
            prompt.saturating_add(completion),
        ),
    );
    TokenCounts {
        prompt,
        completion,
        cached_input,
        cache_write,
        reasoning,
        total,
    }
}

fn nonzero_or(primary: i64, fallback: i64) -> i64 {
    if primary > 0 {
        primary
    } else {
        fallback
    }
}

fn number_at(value: &Value, paths: &[&[&str]]) -> i64 {
    for path in paths {
        let mut current = value;
        let mut found = true;
        for key in *path {
            match current.get(*key) {
                Some(next) => current = next,
                None => {
                    found = false;
                    break;
                }
            }
        }
        if !found {
            continue;
        }
        if let Some(number) = current.as_i64() {
            return number;
        }
        if let Some(number) = current.as_f64() {
            if number.is_finite() {
                return number as i64;
            }
        }
    }
    0
}

fn normalize_status(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "success" => Some("success".to_owned()),
        "error" => Some("error".to_owned()),
        "canceled" | "cancelled" => Some("canceled".to_owned()),
        _ => None,
    }
}

fn normalize_reserve_mode(value: Option<&Value>) -> Result<String, EventError> {
    match value.and_then(Value::as_str).map(str::trim) {
        Some("strict") => Ok("strict".to_owned()),
        Some("soft") | Some("") | None => Ok("soft".to_owned()),
        Some(other) => Err(EventError::Invalid(format!(
            "invalid reserve_mode '{other}'"
        ))),
    }
}

fn normalize_error_class(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    ERROR_CLASSES.contains(&raw).then(|| raw.to_owned())
}

fn normalize_currency(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?.trim();
    if raw.len() == 3 && raw.chars().all(|ch| ch.is_ascii_alphabetic()) {
        Some(raw.to_ascii_uppercase())
    } else {
        None
    }
}

fn rate_string(value: Option<&Value>) -> Option<String> {
    let raw = match value? {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if raw.is_empty() {
        return None;
    }
    let rate = mf_billing::Rate::parse_decimal(&raw).ok()?;
    Some(rate.format_decimal())
}

fn bounded_meta_text(value: Option<String>, max_chars: usize) -> String {
    let Some(value) = value else {
        return String::new();
    };
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn parse_uuid_value(value: Option<&Value>) -> Option<Uuid> {
    let raw = value?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    Uuid::parse_str(raw).ok()
}

fn str_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn opt_i32(value: Option<&Value>) -> Option<i32> {
    let number = value?.as_i64()?;
    i32::try_from(number).ok()
}

fn nonneg_i32(value: Option<&Value>, default: i32) -> i32 {
    match value.and_then(Value::as_i64) {
        Some(number) => i32::try_from(number.max(0)).unwrap_or(i32::MAX),
        None => default,
    }
}

fn opt_nonneg_i32(value: Option<&Value>) -> Option<i32> {
    let number = value?.as_i64()?;
    Some(i32::try_from(number.max(0)).unwrap_or(i32::MAX))
}

fn opt_nonneg_f64(value: Option<&Value>) -> Option<f64> {
    let number = value?.as_f64()?;
    (number.is_finite() && number >= 0.0).then_some(number)
}

fn json_object_or_empty(value: Option<&Value>) -> Value {
    value
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}))
}

fn upstream_error_value(value: Option<&Value>) -> Option<Value> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    if let Some(object) = value.as_object() {
        return (!object.is_empty()).then(|| Value::Object(object.clone()));
    }
    Some(value.clone())
}

fn extract_error_message(root: &Value) -> String {
    if let Some(text) = root.get("error_message").and_then(Value::as_str) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(MAX_ERROR_MESSAGE_CHARS).collect();
        }
    }
    if let Some(err) = root.get("error") {
        match err {
            Value::String(text) if !text.trim().is_empty() => {
                return text.trim().chars().take(MAX_ERROR_MESSAGE_CHARS).collect();
            }
            Value::Object(map) => {
                if let Some(text) = map.get("message").and_then(Value::as_str) {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        return trimmed.chars().take(MAX_ERROR_MESSAGE_CHARS).collect();
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(text) = root
        .get("upstream_error")
        .and_then(|value| value.get("message"))
        .and_then(Value::as_str)
    {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(MAX_ERROR_MESSAGE_CHARS).collect();
        }
    }
    String::new()
}

fn parse_datetime(value: Option<&Value>) -> Option<DateTime<Utc>> {
    match value? {
        Value::String(text) => {
            let trimmed = text.trim();
            if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
                return Some(parsed.with_timezone(&Utc));
            }
            chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|naive| naive.and_utc())
        }
        Value::Number(number) => {
            let raw = number.as_i64()?;
            if raw.abs() >= 100_000_000_000 {
                DateTime::from_timestamp_millis(raw)
            } else {
                DateTime::from_timestamp(raw, 0)
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_event() -> Value {
        json!({
            "schema_version": 1,
            "request_id": "req-unit",
            "tenant_id": Uuid::new_v4().to_string(),
            "alias": "test-model",
            "status": "success",
            "reserve_mode": "strict",
            "reserve_amount_micro": 100,
            "raw_usage": {
                "prompt_tokens": 10,
                "completion_tokens": 5,
                "prompt_tokens_details": {"cached_tokens": 2, "cache_creation_tokens": 1},
                "completion_tokens_details": {"reasoning_tokens": 3},
                "total_tokens": 15
            },
            "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
            "charge": {
                "alias_name": "test-model",
                "pricing_currency": "USD",
                "charge_cny_micro": 50,
                "cost_cny_micro": 40,
                "flags": {"estimated": true},
                "fx": {
                    "market_rate": "7.0",
                    "effective_rate": "7.14",
                    "markup_bp": 200,
                    "source": "provider",
                    "fetched_at": "2026-12-27T00:00:00Z"
                },
                "lines": []
            }
        })
    }

    #[test]
    fn parses_tokens_fx_charge_and_estimated() {
        let mut raw = base_event();
        raw["client_ip"] = json!(" 203.0.113.9 ");
        raw["user_agent"] = json!("codex_cli_rs/0.1\n");
        let event = UsageEvent::parse(&raw.to_string()).expect("parse");
        assert_eq!(event.client_ip, "203.0.113.9");
        assert_eq!(event.user_agent, "codex_cli_rs/0.1");
        assert_eq!(event.tenant_id.to_string().len(), 36);
        assert_eq!(event.model, "test-model");
        assert_eq!(event.tokens.prompt, 10);
        assert_eq!(event.tokens.completion, 5);
        assert_eq!(event.tokens.cached_input, 2);
        assert_eq!(event.tokens.cache_write, 1);
        assert_eq!(event.tokens.reasoning, 3);
        assert_eq!(event.tokens.total, 15);
        assert_eq!(event.charge_cny_micro, 50);
        assert_eq!(event.cost_cny_micro, 40);
        assert_eq!(event.reserve_mode, "strict");
        assert_eq!(event.reserve_amount_micro, 100);
        assert!(event.estimated);
        assert_eq!(event.pricing_currency.as_deref(), Some("USD"));
        assert_eq!(event.fx_market_rate.as_deref(), Some("7.0000000000"));
        assert_eq!(event.fx_effective_rate.as_deref(), Some("7.1400000000"));
        assert_eq!(event.fx_markup_bp, Some(200));
        assert_eq!(event.fx_source.as_deref(), Some("provider"));
        assert!(event.fx_fetched_at.is_some());
    }

    #[test]
    fn parses_input_tokens_details_cache_write_tokens() {
        let mut value = base_event();
        value["raw_usage"] = json!({
            "input_tokens": 7431,
            "input_tokens_details": {
                "cached_tokens": 0,
                "cache_write_tokens": 7428
            },
            "output_tokens": 153,
            "output_tokens_details": {"reasoning_tokens": 0},
            "total_tokens": 7584
        });
        value["usage"] = json!({});
        let event = UsageEvent::parse(&value.to_string()).expect("parse");
        assert_eq!(event.tokens.prompt, 7431);
        assert_eq!(event.tokens.completion, 153);
        assert_eq!(event.tokens.cached_input, 0);
        assert_eq!(event.tokens.cache_write, 7428);
        assert_eq!(event.tokens.reasoning, 0);
        assert_eq!(event.tokens.total, 7584);
    }

    #[test]
    fn parses_gemini_usage_metadata_tokens() {
        let mut value = base_event();
        let gemini_usage = json!({
            "trafficType": "ON_DEMAND",
            "promptTokenCount": 7524,
            "candidatesTokenCount": 679,
            "thoughtsTokenCount": 556,
            "cachedContentTokenCount": 120,
            "totalTokenCount": 8759,
            "promptTokensDetails": [{"modality": "TEXT", "tokenCount": 7524}],
            "candidatesTokensDetails": [{"modality": "TEXT", "tokenCount": 679}]
        });
        value["raw_usage"] = gemini_usage.clone();
        value["usage"] = gemini_usage;
        let event = UsageEvent::parse(&value.to_string()).expect("parse");
        assert_eq!(event.tokens.prompt, 7524);
        assert_eq!(event.tokens.completion, 1235);
        assert_eq!(event.tokens.cached_input, 120);
        assert_eq!(event.tokens.cache_write, 0);
        assert_eq!(event.tokens.reasoning, 556);
        assert_eq!(event.tokens.total, 8759);
    }

    #[test]
    fn parses_anthropic_thinking_tokens_as_reasoning() {
        let mut value = base_event();
        value["raw_usage"] = json!({
            "input_tokens": 21652,
            "output_tokens": 65,
            "output_tokens_details": {"thinking_tokens": 26},
            "cache_read_input_tokens": 0,
            "cache_creation_input_tokens": 0
        });
        value["usage"] = json!({});
        let event = UsageEvent::parse(&value.to_string()).expect("parse");
        assert_eq!(event.tokens.prompt, 21652);
        assert_eq!(event.tokens.completion, 65);
        assert_eq!(event.tokens.reasoning, 26);
        assert_eq!(event.tokens.total, 21717);
    }

    #[test]
    fn missing_line_fields_warn_and_fall_back_to_empty_strings() {
        let mut value = base_event();
        value["alias"] = json!("");
        value["provider_code"] = json!("");
        value["channel_name"] = json!("");
        value["trace_id"] = json!("");
        value["charge"]["alias_name"] = json!("");
        value["charge"]["lines"] = json!([{
            "item_code": "text_input",
            "unit": "token",
            "per_units": 1,
            "pricing_currency": "CNY",
            "context": {}
        }]);
        let event = UsageEvent::parse(&value.to_string()).expect("parse");
        assert_eq!(event.lines.len(), 1);
        let line = &event.lines[0];
        assert_eq!(line.alias_name, "");
        assert_eq!(line.provider_code, "");
        assert_eq!(line.channel_name, "");
        assert_eq!(line.trace_id, "");
        assert!(event.warnings.iter().any(|w| w.contains("alias_name")));
        assert!(event.warnings.iter().any(|w| w.contains("provider_code")));
        assert!(event.warnings.iter().any(|w| w.contains("channel_name")));
        assert!(event.warnings.iter().any(|w| w.contains("trace_id")));
        assert_eq!(line.pricing_currency, "CNY");
        assert_eq!(line.fx_market_rate, "1.0000000000");
        assert_eq!(line.per_units, 1);
    }

    #[test]
    fn rejects_invalid_status_tenant_schema_and_reserve_mode() {
        let mut value = base_event();
        value["status"] = json!("weird");
        assert!(UsageEvent::parse(&value.to_string()).is_err());

        let mut value = base_event();
        value["tenant_id"] = json!("not-a-uuid");
        assert!(UsageEvent::parse(&value.to_string()).is_err());

        let mut value = base_event();
        value["schema_version"] = json!(2);
        assert!(UsageEvent::parse(&value.to_string()).is_err());

        let mut value = base_event();
        value["reserve_mode"] = json!("reserved");
        assert!(UsageEvent::parse(&value.to_string()).is_err());

        assert!(UsageEvent::parse("not-json").is_err());
    }

    #[test]
    fn unknown_error_class_is_ignored_with_warning_and_cancelled_normalizes() {
        let mut value = base_event();
        value["status"] = json!("cancelled");
        value["error_class"] = json!("not_a_class");
        let event = UsageEvent::parse(&value.to_string()).expect("parse");
        assert_eq!(event.outcome, "canceled");
        assert_eq!(event.error_class, None);
        assert!(event
            .warnings
            .iter()
            .any(|w| w.contains("unknown error_class")));
    }
}
