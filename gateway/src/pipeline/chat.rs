//! 请求管线主流程：解析 → 鉴权 → 限流 → 预检/预留 → 路由转发（透传/翻译）→ usage 采集 → 定价 → 结算 → 事件 → 响应。

use super::guards::{InFlightGuard, ReservationGuard};
use super::set_header;
use super::stream::StreamTask;
use super::telemetry::{
    attach_dropped_fields, build_perf_json, build_request_facts, build_response_facts,
    compute_output_tps, merge_dropped_fields, usage_token_counts, AttemptContext, AttemptRecord,
    EventFields,
};
use crate::api::error::ApiError;
use crate::api::meta::trace_id_from_headers;
use crate::api::meta::RequestMeta;
use crate::auth::{authenticate_key_for_protocol, check_model_allowed};
use crate::billing;
use crate::ledger::{self, LedgerContext};
use crate::observability::event::emit_usage_event;
use crate::routing::ratelimit::check_rate_limits;
use crate::routing::{
    build_candidates_with_binding, build_upstream_headers, ordered_channel_keys_with_binding,
    prefer_non_cooling_channels, tenant_route_binding, RouteTransform,
};
use crate::snapshot::{ChannelCfg, ChannelKeyCfg, CompiledAlias, CompiledSnapshot};
use crate::state::AppState;
use crate::upstream::{
    build_upstream_error, build_upstream_error_with_params, chat_response_output_with_tools,
    estimate_prompt_tokens, extract_non_stream_response, is_stream_request,
    parse_retry_after_header, redact_text, redact_text_with_params, resolve_usage_for_protocol,
    rewrite_passthrough_request, DEFAULT_MAX_TOKENS,
};
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use bytes::Bytes;
use chrono::{DateTime, FixedOffset, Utc};
use mf_billing::Meta;
use mf_proto::ir::{ChatRequest, ChatResponse, ContentBlock, FinishReason, ThinkingConfig};
use mf_proto::{ANTHROPIC_MESSAGES, GEMINI_GENERATE_CONTENT, OPENAI_CHAT, OPENAI_RESPONSES};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

pub(super) fn elapsed_ms(t0: Instant) -> i64 {
    i64::try_from(t0.elapsed().as_millis()).unwrap_or(i64::MAX)
}

pub(super) fn since_ms(t0: Instant, at: Instant) -> i64 {
    i64::try_from(at.saturating_duration_since(t0).as_millis()).unwrap_or(i64::MAX)
}

fn classify_upstream_status(status: StatusCode) -> &'static str {
    match status.as_u16() {
        429 => "rate_limited",
        401 | 403 => "upstream_unavailable",
        400..=499 => "invalid_request",
        500..=599 => "upstream_unavailable",
        _ => "upstream_unavailable",
    }
}

fn error_status_label(error: &ApiError) -> &'static str {
    match error.status.as_u16() {
        401 => "auth_error",
        403 => "forbidden",
        429 => "rate_limited",
        400..=499 => "client_error",
        _ => "error",
    }
}

pub fn extract_model_label(body: &[u8]) -> String {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("model")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "unknown".to_owned())
}

fn extract_trace_id(headers: &HeaderMap) -> String {
    trace_id_from_headers(headers)
}

fn extract_upstream_request_id(headers: &reqwest::header::HeaderMap) -> String {
    for name in ["x-request-id", "request-id"] {
        if let Some(value) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    String::new()
}

fn is_version_segment(segment: &str) -> bool {
    let Some(rest) = segment
        .strip_prefix('v')
        .or_else(|| segment.strip_prefix('V'))
    else {
        return false;
    };
    let digits_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits_end == 0 {
        return false;
    }
    let suffix = &rest[digits_end..];
    suffix.is_empty() || suffix.eq_ignore_ascii_case("alpha") || suffix.eq_ignore_ascii_case("beta")
}

fn base_url_has_version_segment(base: &str) -> bool {
    let path = base
        .split(['?', '#'])
        .next()
        .unwrap_or(base)
        .trim_end_matches('/');
    path.rsplit('/').next().is_some_and(is_version_segment)
}

fn strip_suffix_version(suffix: &str) -> &str {
    let Some((first, rest)) = suffix.split_once('/') else {
        return suffix;
    };
    if is_version_segment(first) {
        rest
    } else {
        suffix
    }
}

fn join_upstream_endpoint(base: &str, suffix: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    let suffix = if base_url_has_version_segment(base) {
        strip_suffix_version(suffix)
    } else {
        suffix
    };
    format!("{base}/{suffix}")
}

fn vertex_location_from_host(host: &str) -> Option<&str> {
    let host = host.trim_end_matches('.');
    if host.eq_ignore_ascii_case("aiplatform.googleapis.com") {
        return None;
    }
    let prefix = host.strip_suffix("-aiplatform.googleapis.com")?;
    if prefix.is_empty() || prefix.contains('.') {
        return None;
    }
    Some(prefix)
}

fn is_vertex_ai_base(base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(base) else {
        return false;
    };
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().trim_end_matches('/');
    host == "aiplatform.googleapis.com"
        || host.ends_with("-aiplatform.googleapis.com")
        || path.contains("/projects/")
        || path.ends_with("/publishers/google/models")
}

/// Gemini 上游端点：AI Studio 走 `v1beta/models/{model}:{action}`；Vertex AI 渠道按
/// `base_url` 中的 `projects/{project}/locations/{location}`（或 `publishers/google/models`）
/// 前缀拼装 `publishers/google/models/{model}:{action}`（区域由 `{location}-aiplatform.googleapis.com`
/// 主机名推导）。
fn build_gemini_endpoint(base: &str, model: &str, stream: bool) -> Result<String, String> {
    let action = if stream {
        "streamGenerateContent?alt=sse"
    } else {
        "generateContent"
    };
    let model = model.trim().trim_start_matches("models/");
    if !is_vertex_ai_base(base) {
        let suffix = mf_proto::upstream::endpoint_path(GEMINI_GENERATE_CONTENT, model, stream)
            .ok_or_else(|| "unsupported upstream protocol: gemini_generate_content".to_owned())?;
        return Ok(join_upstream_endpoint(base, &suffix));
    }
    let url = reqwest::Url::parse(base).map_err(|err| err.to_string())?;
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().trim_end_matches('/');
    if path.ends_with("/publishers/google/models") {
        return Ok(format!("{}/{model}:{action}", base.trim_end_matches('/')));
    }
    if path.contains("/locations/") {
        let suffix = format!("publishers/google/models/{model}:{action}");
        return Ok(join_upstream_endpoint(base, &suffix));
    }
    if path.contains("/projects/") {
        if let Some(location) = vertex_location_from_host(&host) {
            let suffix = format!("locations/{location}/publishers/google/models/{model}:{action}");
            return Ok(join_upstream_endpoint(base, &suffix));
        }
    }
    Err(
        "Vertex AI Gemini base_url must include /v1/projects/{project}/locations/{location} (or /publishers/google/models), e.g. https://us-central1-aiplatform.googleapis.com/v1/projects/{project}/locations/us-central1"
            .to_owned(),
    )
}

fn build_upstream_url(
    channel: &ChannelCfg,
    secret: Option<&str>,
    upstream_protocol: &str,
    upstream_model: &str,
    stream: bool,
) -> Result<String, String> {
    let base = channel.effective_base_url(upstream_protocol);
    if base.is_empty() {
        return Err("channel base_url is empty".to_owned());
    }
    let endpoint = if upstream_protocol == GEMINI_GENERATE_CONTENT {
        build_gemini_endpoint(&base, upstream_model, stream)?
    } else {
        let suffix =
            mf_proto::upstream::endpoint_path(upstream_protocol, upstream_model, stream)
                .ok_or_else(|| format!("unsupported upstream protocol: {upstream_protocol}"))?;
        join_upstream_endpoint(&base, &suffix)
    };
    let mut url = reqwest::Url::parse(&endpoint).map_err(|err| err.to_string())?;
    {
        let mut pairs = url.query_pairs_mut();
        for (name, value) in &channel.extra_query {
            pairs.append_pair(name, value);
        }
        if channel.auth_type == "query" && !channel.auth_query_name.is_empty() {
            if let Some(secret) = secret {
                pairs.append_pair(&channel.auth_query_name, secret);
            }
        }
    }
    Ok(url.to_string())
}

fn upstream_failure_error(
    status: Option<u16>,
    upstream_error: &Value,
    last_body: Option<(Bytes, Option<String>)>,
    retry_after: Option<u64>,
) -> ApiError {
    let status_code = status
        .and_then(|code| StatusCode::from_u16(code).ok())
        .filter(|code| code.is_client_error() || code.is_server_error())
        .unwrap_or(StatusCode::BAD_GATEWAY);
    let (code, message) = crate::upstream::upstream_error_summary(upstream_error);
    if let Some((body, content_type)) = last_body {
        if !body.is_empty() {
            if let Ok(parsed) = serde_json::from_slice::<Value>(&body) {
                if parsed.get("error").is_some() {
                    return ApiError {
                        status: status_code,
                        code,
                        message,
                        error_type: "upstream_error".to_owned(),
                        param: None,
                        retry_after: retry_after.or((status == Some(429)).then_some(60)),
                        extra_headers: Vec::new(),
                        passthrough_body: Some(body),
                        passthrough_content_type: content_type,
                    };
                }
            }
        }
    }
    let mut error = ApiError::new(status_code, &code, message).with_type("upstream_error");
    if let Some(seconds) = retry_after.or((status == Some(429)).then_some(60)) {
        if status == Some(429) || retry_after.is_some() {
            error = error.with_retry_after(seconds);
        }
    }
    error
}

fn api_error_from_protocol_error(error: mf_proto::ProtocolError) -> ApiError {
    let status = StatusCode::from_u16(error.http_status)
        .ok()
        .filter(|status| status.is_client_error() || status.is_server_error())
        .unwrap_or(StatusCode::BAD_REQUEST);
    ApiError {
        status,
        code: error.code,
        message: redact_text(&error.message),
        error_type: error.error_type,
        param: error.param,
        retry_after: (status.as_u16() == 429).then_some(60),
        extra_headers: Vec::new(),
        passthrough_body: None,
        passthrough_content_type: None,
    }
}

fn api_error_from_proto_error(error: mf_proto::ProtoError) -> ApiError {
    api_error_from_protocol_error(error.to_protocol_error())
}

async fn entry_response(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    body_bytes: Bytes,
    entry_protocol: &str,
) -> Response {
    let t0 = Instant::now();
    let trace_id = extract_trace_id(&headers);
    let model_label = extract_model_label(&body_bytes);
    match handle_entry(
        state.clone(),
        meta,
        headers,
        &body_bytes,
        entry_protocol,
        trace_id.clone(),
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            let error_class = error_status_label(&error);
            let safe_message =
                crate::upstream::truncate_utf8(&crate::upstream::redact_text(&error.message), 200);
            if matches!(error.status.as_u16(), 401 | 403) {
                tracing::info!(
                    trace_id = %trace_id,
                    entry_protocol = %entry_protocol,
                    model = %model_label,
                    outcome = %error_class,
                    http_status = error.status.as_u16(),
                    error_code = %error.code,
                    error_message = %safe_message,
                    duration_ms = elapsed_ms(t0),
                    "gateway request rejected"
                );
            } else {
                tracing::warn!(
                    trace_id = %trace_id,
                    entry_protocol = %entry_protocol,
                    model = %model_label,
                    outcome = %error_class,
                    http_status = error.status.as_u16(),
                    error_code = %error.code,
                    error_message = %safe_message,
                    duration_ms = elapsed_ms(t0),
                    "gateway request failed"
                );
            }
            // 错误路径不信任请求体 model（鉴权前/任意输入），只用有界标签，避免指标基数放大。
            state
                .metrics
                .record_request(error_class, "unknown", Some(error_class));
            error.into_protocol_response(entry_protocol)
        }
    }
}

/// `POST /v1/chat/completions`（OpenAI Chat 入口）。
pub async fn chat_completions(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Response {
    entry_response(state, meta, headers, body_bytes, OPENAI_CHAT).await
}

/// `POST /v1/responses`（OpenAI Responses 入口）。
pub async fn responses(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Response {
    entry_response(state, meta, headers, body_bytes, OPENAI_RESPONSES).await
}

/// `POST /v1/messages`（Anthropic Messages 入口）。
pub async fn messages(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Response {
    entry_response(state, meta, headers, body_bytes, ANTHROPIC_MESSAGES).await
}

/// `POST /v1beta/models/{model}:generateContent|streamGenerateContent`（Gemini 原生入口）。
/// 模型名来自 URL 路径、流式与否由 `:streamGenerateContent` 决定，统一注入请求体后走通用入口管线。
pub async fn gemini_generate_content(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    model: String,
    stream: bool,
    body_bytes: Bytes,
) -> Response {
    let mut body: Value = match serde_json::from_slice::<Value>(&body_bytes) {
        Ok(value) if value.is_object() => value,
        Ok(_) => {
            return ApiError::bad_request("Request body must be a JSON object.")
                .into_protocol_response(GEMINI_GENERATE_CONTENT)
        }
        Err(_) => {
            return ApiError::bad_request("Request body must be valid JSON.")
                .into_protocol_response(GEMINI_GENERATE_CONTENT)
        }
    };
    if let Some(object) = body.as_object_mut() {
        object.insert("model".to_owned(), Value::String(model));
        object.insert("stream".to_owned(), Value::Bool(stream));
    }
    let bytes = match serde_json::to_vec(&body) {
        Ok(bytes) => Bytes::from(bytes),
        Err(_) => {
            return ApiError::internal("Failed to serialize request.")
                .into_protocol_response(GEMINI_GENERATE_CONTENT)
        }
    };
    entry_response(state, meta, headers, bytes, GEMINI_GENERATE_CONTENT).await
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_and_commit_success(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    sale_discount_bp: i32,
    sale_discount_source: &str,
    channel_discount_bp: i32,
    upstream_protocol: &str,
    usage: Value,
    request_facts: Value,
    response_facts: Value,
    meta: Meta,
    requested_at: DateTime<FixedOffset>,
) -> Result<Value, ApiError> {
    match billing::compute_charge(
        alias,
        snapshot,
        sale_discount_bp,
        sale_discount_source,
        channel_discount_bp,
        upstream_protocol,
        usage,
        request_facts,
        response_facts,
        meta,
        requested_at,
    ) {
        Ok(charge) => serde_json::to_value(&charge).map_err(|err| {
            tracing::error!(error = %err, "failed to serialize charge");
            ApiError::internal("Failed to serialize charge.")
        }),
        Err(err) => {
            tracing::error!(error = %err, alias = %alias.name, protocol = upstream_protocol, "final pricing failed");
            Err(ApiError::internal("Failed to price the request."))
        }
    }
}

/// ADR-008 §2.2.2 模型支持的推理强度档位（升序）。
const REASONING_TIERS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

fn tier_rank(tier: &str) -> Option<usize> {
    REASONING_TIERS
        .iter()
        .position(|candidate| candidate.eq_ignore_ascii_case(tier.trim()))
}

/// 入口 effort → 目标档固定映射（ADR-008 §2.2.2）。
fn map_requested_effort(effort: &str) -> &'static str {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => "low",
        "medium" | "high" | "xhigh" => "high",
        "max" | "ultra" => "max",
        _ => "high",
    }
}

/// Anthropic thinking 预算 → 请求侧档位（1024/2048/4096/8192 分界），再走固定映射。
fn raw_tier_from_budget(budget_tokens: i64) -> &'static str {
    if budget_tokens <= 1024 {
        "low"
    } else if budget_tokens <= 2048 {
        "medium"
    } else if budget_tokens <= 4096 {
        "high"
    } else if budget_tokens <= 8192 {
        "xhigh"
    } else {
        "max"
    }
}

/// 模型所选 reasoning_efforts（升序、去重；空/全非法时默认全选）。
fn selected_reasoning_efforts(configured: &[String]) -> Vec<&'static str> {
    let mut selected: Vec<&'static str> = REASONING_TIERS
        .iter()
        .copied()
        .filter(|tier| {
            configured
                .iter()
                .any(|value| value.trim().eq_ignore_ascii_case(tier))
        })
        .collect();
    if selected.is_empty() {
        selected = REASONING_TIERS.to_vec();
    }
    selected
}

/// 目标档不在所选集合时：取 ≤ 目标档的最高所选档，无则取所选最低档。
fn clamp_to_selected(selected: &[&'static str], target: &'static str) -> &'static str {
    let target_rank = tier_rank(target).unwrap_or(2);
    selected
        .iter()
        .rev()
        .find(|tier| tier_rank(tier).is_some_and(|rank| rank <= target_rank))
        .copied()
        .or_else(|| selected.first().copied())
        .unwrap_or(target)
}

/// 缺省目标档 `high`；模型不含 `high` 时取所选最高档。
fn default_target_tier(selected: &[&'static str]) -> &'static str {
    if selected.contains(&"high") {
        "high"
    } else {
        selected.last().copied().unwrap_or("high")
    }
}

/// 将模型级思考配置（`thinking_enabled`/`reasoning_efforts`）与入口 effort 按 ADR-008 §2.2.2
/// 解析为最终目标档；`thinking_enabled=false` 或客户端显式禁用时返回 `None`（不下发思考参数）。
fn resolve_model_thinking(
    thinking_enabled: bool,
    reasoning_efforts: &[String],
    client_thinking: Option<&ThinkingConfig>,
) -> Option<ThinkingConfig> {
    let client_disabled = client_thinking.is_some_and(|thinking| !thinking.enabled);
    if !thinking_enabled || client_disabled {
        return None;
    }
    let requested = match client_thinking {
        Some(thinking) => {
            if let Some(effort) = thinking
                .effort
                .as_deref()
                .map(str::trim)
                .filter(|effort| !effort.is_empty())
            {
                Some(effort.to_owned())
            } else {
                thinking
                    .budget_tokens
                    .filter(|budget| *budget > 0)
                    .map(|budget| raw_tier_from_budget(budget).to_owned())
            }
        }
        None => None,
    };
    let selected = selected_reasoning_efforts(reasoning_efforts);
    let target = match requested.as_deref() {
        Some(raw) => clamp_to_selected(&selected, map_requested_effort(raw)),
        None => default_target_tier(&selected),
    };
    Some(ThinkingConfig {
        enabled: true,
        effort: Some(target.to_owned()),
        budget_tokens: None,
    })
}

fn raw_requested_max_tokens(body: &Value) -> Option<i64> {
    for field in ["max_completion_tokens", "max_output_tokens", "max_tokens"] {
        if let Some(value) = body.get(field).and_then(Value::as_i64) {
            if value > 0 {
                return Some(value);
            }
        }
    }
    body.pointer("/generationConfig/maxOutputTokens")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0)
}

/// 严格 IR 解析失败时的最小占位请求：仅用于识别同协议 passthrough 路由；
/// canonical 候选会被过滤，因此不会用占位 IR 做协议翻译。
fn minimal_passthrough_request(model: String, stream: bool) -> ChatRequest {
    ChatRequest {
        model,
        system: Vec::new(),
        messages: Vec::new(),
        tools: Vec::new(),
        tool_choice: None,
        temperature: None,
        top_p: None,
        top_k: None,
        max_tokens: None,
        stop: Vec::new(),
        stream,
        thinking: None,
        parallel_tool_calls: None,
        response_format: None,
        service_tier: None,
        prompt_cache_options: None,
        prompt_cache_key: None,
        stream_options: None,
        store: None,
        metadata: None,
        extra: Map::new(),
        unsupported_tools: Vec::new(),
    }
}

/// 对 canonical IR 应用模型级思考配置；透传路径仍按原始请求体转发。
fn apply_model_thinking_policy(alias: &CompiledAlias, ir: &mut ChatRequest) {
    ir.thinking = resolve_model_thinking(
        alias.thinking_enabled,
        &alias.reasoning_efforts,
        ir.thinking.as_ref(),
    );
}

/// 候选路由涉及的 distinct 上游协议集合（预留/默认 max_tokens 需覆盖所有可能命中的协议）。
fn distinct_upstream_protocols(
    candidates: &[crate::routing::RouteCandidate<'_>],
    entry_protocol: &str,
) -> BTreeSet<String> {
    let mut protocols = BTreeSet::new();
    for candidate in candidates {
        protocols.insert(
            candidate
                .transform
                .upstream_protocol(entry_protocol)
                .to_owned(),
        );
    }
    if protocols.is_empty() {
        protocols.insert(entry_protocol.to_owned());
    }
    protocols
}

/// 默认 max_tokens 取所有候选上游协议默认值的最大值（Anthropic 32000 > 其他 1024）。
fn max_default_max_tokens(protocols: &BTreeSet<String>) -> i64 {
    protocols
        .iter()
        .map(|protocol| mf_proto::upstream::default_max_tokens_for_protocol(protocol))
        .max()
        .unwrap_or(DEFAULT_MAX_TOKENS)
}

/// 预留金额 R：对每个候选上游协议分别定价后取最大值，避免只按首条路由估算导致预留不足。
#[allow(clippy::too_many_arguments)]
fn compute_reserve_micro_max(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    sale_discount_bp: i32,
    protocols: &BTreeSet<String>,
    prompt_tokens: i64,
    max_tokens: i64,
    meta: &Meta,
    requested_at: DateTime<FixedOffset>,
) -> Result<i64, ApiError> {
    let mut reserve = 0i64;
    for protocol in protocols {
        let amount = billing::compute_reserve_micro(
            alias,
            snapshot,
            sale_discount_bp,
            protocol,
            prompt_tokens,
            max_tokens,
            meta,
            requested_at,
        )?;
        reserve = reserve.max(amount);
    }
    Ok(reserve)
}

/// 渠道 query 认证/额外 query 参数名（用于错误文本脱敏，值不得进入日志/事件）。
pub(super) fn sensitive_query_params(channel: &ChannelCfg) -> Vec<String> {
    let mut names = Vec::new();
    if !channel.auth_query_name.trim().is_empty() {
        names.push(channel.auth_query_name.trim().to_owned());
    }
    for (name, _) in &channel.extra_query {
        if !name.trim().is_empty() {
            names.push(name.trim().to_owned());
        }
    }
    names
}

/// 计费 flags/warnings/overdraft 可观测：WARN 日志 + 有界 Prometheus 指标。
pub(super) fn observe_charge_flags(
    metrics: &crate::observability::metrics::Metrics,
    alias: &str,
    protocol: &str,
    charge: &Value,
    overdraft: bool,
) {
    let mapping_miss = charge
        .pointer("/flags/mapping_miss")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if mapping_miss {
        tracing::warn!(alias, protocol, "charge mapping_miss flag raised");
        metrics.record_charge_flag("mapping_miss", alias, protocol);
    }
    let warnings = charge
        .get("warnings")
        .and_then(Value::as_array)
        .map(|items| items.len())
        .unwrap_or(0);
    if warnings > 0 {
        tracing::warn!(alias, protocol, warnings, "charge warnings raised");
        metrics.record_charge_flag("warnings", alias, protocol);
    }
    if overdraft {
        tracing::warn!(alias, protocol, "ledger commit produced overdraft");
        metrics.record_charge_flag("overdraft", alias, protocol);
    }
}

/// 错误响应携带上游 request id（存在时）。
pub(super) fn attach_upstream_request_id(mut error: ApiError, request_id: &str) -> ApiError {
    if !request_id.is_empty() {
        error = error.with_header("x-request-id", request_id);
    }
    error
}

#[allow(clippy::too_many_arguments)]
async fn handle_entry(
    state: Arc<AppState>,
    meta: RequestMeta,
    headers: HeaderMap,
    body_bytes: &[u8],
    entry_protocol: &str,
    trace_id: String,
) -> Result<Response, ApiError> {
    let t0 = Instant::now();
    let client_ip = meta.client_ip.map(|ip| ip.to_string()).unwrap_or_default();
    let user_agent = meta.user_agent;
    let requested_at = Utc::now().fixed_offset();
    let snapshot = state.snapshot().ok_or_else(|| {
        ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
    })?;
    let (key, _tenant) =
        authenticate_key_for_protocol(&snapshot, &headers, requested_at, entry_protocol)?;
    let key = key.clone();

    let body: Value = serde_json::from_slice(body_bytes)
        .map_err(|_| ApiError::bad_request("Request body must be valid JSON."))?;
    if !body.is_object() {
        return Err(ApiError::bad_request("Request body must be a JSON object."));
    }
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ApiError::bad_request("Missing required parameter: model.").with_param("model")
        })?
        .to_owned();
    check_model_allowed(&key, &model)?;

    // 入口协议 → IR（字段校验/能力声明；估算 prompt/max_tokens/stream）。
    // 严格解析失败不应阻断同协议透传：先保留解析错误，路由阶段若存在 passthrough 候选则继续，
    // 仅 canonical-only 路由才返回严格解析错误。
    let (mut ir, parse_error) = match mf_proto::entry::parse_request(entry_protocol, &body) {
        Ok(ir) => (ir, None),
        Err(error) => (
            minimal_passthrough_request(model.clone(), is_stream_request(&body)),
            Some(api_error_from_proto_error(error)),
        ),
    };
    let raw_max_tokens = raw_requested_max_tokens(&body);
    let stream = ir.stream;
    let prompt_estimate = estimate_prompt_tokens(&body);
    let request_id = state.generate_request_id().await;
    let load_test = headers.contains_key("x-load-test");
    let ledger_ctx = LedgerContext::from_config(&state.config);

    let inflight_at_start = state.metrics.inflight_start();
    let inflight_guard = InFlightGuard {
        metrics: Arc::clone(&state.metrics),
    };

    // 模型别名（已上架 = active + 有生效路由目标）
    let alias = snapshot
        .aliases
        .get(&model.to_ascii_lowercase())
        .filter(|alias| alias.is_listed())
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "model_not_found",
                "The model does not exist.",
            )
        })?;
    if !alias.supports_entry_protocol(entry_protocol) {
        return Err(ApiError::forbidden(
            "protocol_not_enabled",
            "The model does not support the requested entry protocol.",
        ));
    }
    // 模型级思考配置（ADR-008 §2.2.2）：仅影响 canonical 翻译路径（透传仍按原始请求体）。
    if parse_error.is_none() {
        apply_model_thinking_policy(alias, &mut ir);
    }
    let tenant_binding = tenant_route_binding(&snapshot, &key.tenant_id, &alias.alias_id);
    let candidates = {
        let mut rng = rand::thread_rng();
        build_candidates_with_binding(
            &snapshot,
            alias,
            entry_protocol,
            &ir,
            requested_at,
            &mut rng,
            &tenant_binding,
        )?
    };
    let candidates = if let Some(error) = parse_error {
        let passthrough: Vec<_> = candidates
            .into_iter()
            .filter(|candidate| matches!(candidate.transform, RouteTransform::Passthrough))
            .collect();
        if passthrough.is_empty() {
            return Err(error);
        }
        passthrough
    } else {
        candidates
    };
    // 冷却中的渠道仅在全部候选都冷却时才兜底使用。
    let candidates = prefer_non_cooling_channels(candidates, &state.cooldown, Instant::now());

    // 候选路由涉及的上游协议：TPM 与预留默认 max_tokens 统一取候选协议最大值（Anthropic 32000）。
    let candidate_protocols = distinct_upstream_protocols(&candidates, entry_protocol);
    let max_tokens = ir
        .max_tokens
        .or(raw_max_tokens)
        .unwrap_or_else(|| max_default_max_tokens(&candidate_protocols));
    let tpm_tokens = prompt_estimate.saturating_add(max_tokens).max(0);

    // 并发准入/背压：permit 持有到普通请求结束或流式任务结束。
    let admission_permit = state.acquire_admission().await?;

    // 限流（租户级 + Key 级 RPM/TPM 单次原子检查）；放在模型/协议校验之后，
    // 无效模型与协议错误不消耗额度，且拒绝路径不产生上游调用或计费事件。
    let tenant_rules = snapshot.tenant_rate_limits.get(&key.tenant_id);
    check_rate_limits(
        &state.redis,
        &state.config,
        &key,
        &alias.alias_id,
        tenant_rules,
        &snapshot.platform_rate_limit,
        tpm_tokens,
    )
    .await?;

    let reserve_sale_discount_bp =
        billing::reserve_sale_discount_bp(&snapshot, &key.tenant_id, alias);

    // 定价预留估算 R：对候选路由涉及的 distinct 上游协议分别计算后取最大值。
    let meta_base = billing::base_meta(&request_id, alias, &trace_id, requested_at);
    let reserve_micro = compute_reserve_micro_max(
        alias,
        &snapshot,
        reserve_sale_discount_bp,
        &candidate_protocols,
        prompt_estimate,
        max_tokens,
        &meta_base,
        requested_at,
    )?;

    // 预留（strict 冻结并返回代际；soft 仅预检，amount=0 / gen=""）
    let reservation = ledger::reserve(
        &state.redis,
        state.db.as_ref(),
        &ledger_ctx,
        &key.tenant_id,
        &request_id,
        reserve_micro,
    )
    .await?;
    let mut reservation_guard = ReservationGuard {
        state: Arc::clone(&state),
        ledger: ledger_ctx.clone(),
        tenant_id: key.tenant_id.clone(),
        request_id: request_id.clone(),
        reservation: reservation.clone(),
        active: true,
    };

    let t1 = Instant::now();
    let queue_ms = since_ms(t0, t1);

    let user_id = key
        .assigned_user_id
        .clone()
        .or_else(|| Some(key.created_by.clone()));
    let request_facts = build_request_facts(&body, &alias.name, stream);

    let provider_id = alias.provider_id.clone();
    let provider_code = alias.provider_code.clone();
    let provider_name = alias.provider_name.clone();

    let mut attempts: Vec<AttemptRecord> = Vec::new();
    let mut attempt_count: usize = 0;
    let mut last_error = Value::Null;
    let mut last_status: Option<u16> = None;
    let mut last_body: Option<(Bytes, Option<String>)> = None;
    let mut last_error_class = "upstream_unavailable".to_owned();
    let mut last_context: Option<AttemptContext> = None;
    let mut last_upstream_request_id = String::new();
    let mut last_upstream_protocol = entry_protocol.to_owned();
    let mut last_api_error: Option<ApiError> = None;
    let mut capability_error: Option<mf_proto::ProtocolError> = None;
    let mut dropped_fields: Vec<String> = Vec::new();
    let mut last_retry_after: Option<u64> = None;

    // 展开尝试计划：每个候选渠道内优先轮换该渠道其他可用 Key（同渠道失败后先换 Key，
    // 仍失败再进入下一个候选渠道），总数仍受 GATEWAY_MAX_ATTEMPTS 限制。
    let attempt_at = Instant::now();
    let mut attempt_plan: Vec<(&crate::routing::RouteCandidate<'_>, &ChannelKeyCfg)> = Vec::new();
    for candidate in &candidates {
        let allowed_key_ids = tenant_binding.channel_key_ids(&candidate.channel.id);
        let mut rng = rand::thread_rng();
        for key in ordered_channel_keys_with_binding(
            candidate.channel,
            allowed_key_ids,
            requested_at,
            &mut rng,
            &state.cooldown,
            attempt_at,
        ) {
            attempt_plan.push((candidate, key));
        }
    }

    for (candidate, channel_key) in &attempt_plan {
        if attempt_count >= state.config.max_attempts {
            break;
        }
        let candidate = *candidate;
        let channel_key = *channel_key;
        let channel = candidate.channel;
        let transform = candidate.transform;
        let upstream_protocol = transform.upstream_protocol(entry_protocol).to_owned();
        let passthrough = matches!(transform, RouteTransform::Passthrough);
        last_upstream_protocol = upstream_protocol.clone();
        let query_params = sensitive_query_params(channel);
        let channel_cooldown_id = format!("channel:{}", channel.id);
        let key_cooldown_id = format!("key:{}", channel_key.id);
        let sale_discount = billing::resolve_sale_discount(
            &snapshot,
            &key.tenant_id,
            alias,
            Some(channel.id.as_str()),
            Some(channel_key.id.as_str()),
        );
        let channel_cost_discount_bp = channel.cost_discount_bp;
        attempt_count += 1;
        let attempt_index = attempt_count;
        let context = AttemptContext::from_candidate(candidate);
        last_context = Some(context.clone());
        last_upstream_request_id.clear();
        last_api_error = None;
        let attempt_start = Instant::now();

        let push_attempt_error = |attempts: &mut Vec<AttemptRecord>,
                                  context: &AttemptContext,
                                  error_class: &str,
                                  http_status: Option<u16>,
                                  message: Option<String>,
                                  upstream_ttft_ms: Option<i64>,
                                  duration_ms: i64| {
            attempts.push(AttemptRecord {
                attempt_index,
                channel_id: context.channel_id.clone(),
                channel_name: context.channel_name.clone(),
                upstream_model: context.upstream_model.clone(),
                status: "error".to_owned(),
                error_class: Some(error_class.to_owned()),
                http_status,
                error_message: message.map(|m| {
                    crate::upstream::truncate_utf8(&redact_text_with_params(&m, &query_params), 512)
                }),
                ttft_ms: upstream_ttft_ms,
                upstream_ttft_ms,
                duration_ms,
                queue_ms,
                perf: json!({}),
            });
        };

        let secret = match state
            .secret_cache
            .decrypt(channel_key, &state.config.channel_secret_key)
        {
            Ok(secret) => secret,
            Err(err) => {
                tracing::warn!(error = %err, channel_key_id = %channel_key.id, "channel key decrypt failed");
                let message = "channel key decryption failed";
                let duration_ms = since_ms(attempt_start, Instant::now());
                push_attempt_error(
                    &mut attempts,
                    &context,
                    "internal",
                    None,
                    Some(message.to_owned()),
                    None,
                    duration_ms,
                );
                last_error = build_upstream_error(None, "", Some(message));
                last_status = None;
                last_body = None;
                last_error_class = "internal".to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
        };
        let service_account_token = if channel.auth_type == "service_account" {
            match state
                .service_account_cache
                .resolve(&state.http, channel, channel_key, &secret)
                .await
            {
                Ok(token) => Some(token),
                Err(err) => {
                    let duration_ms = since_ms(attempt_start, Instant::now());
                    push_attempt_error(
                        &mut attempts,
                        &context,
                        "internal",
                        None,
                        Some(err.clone()),
                        None,
                        duration_ms,
                    );
                    last_error =
                        build_upstream_error_with_params(None, "", Some(&err), &query_params);
                    last_status = None;
                    last_body = None;
                    last_error_class = "internal".to_owned();
                    state
                        .cooldown
                        .record_failure(&channel_cooldown_id, Instant::now(), None);
                    state
                        .cooldown
                        .record_failure(&key_cooldown_id, Instant::now(), None);
                    continue;
                }
            }
        } else {
            None
        };
        let url = match build_upstream_url(
            channel,
            Some(&secret),
            &upstream_protocol,
            &context.upstream_model,
            stream,
        ) {
            Ok(url) => url,
            Err(err) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                push_attempt_error(
                    &mut attempts,
                    &context,
                    "internal",
                    None,
                    Some(err.clone()),
                    None,
                    duration_ms,
                );
                last_error = build_upstream_error_with_params(None, "", Some(&err), &query_params);
                last_status = None;
                last_body = None;
                last_error_class = "internal".to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
        };
        let rewritten = if passthrough {
            rewrite_passthrough_request(&upstream_protocol, &body, &context.upstream_model)?
        } else {
            let built = match mf_proto::upstream::build_request_with_report(
                &upstream_protocol,
                &ir,
                &context.upstream_model,
                stream,
            ) {
                Ok(built) => built,
                Err(error) => {
                    capability_error = Some(error.to_protocol_error());
                    break;
                }
            };
            if !built.dropped_fields.is_empty() {
                tracing::warn!(
                    request_id = %request_id,
                    entry_protocol = %entry_protocol,
                    upstream_protocol = %upstream_protocol,
                    dropped_fields = ?built.dropped_fields,
                    "protocol conversion dropped unsupported fields"
                );
                merge_dropped_fields(&mut dropped_fields, &built.dropped_fields);
            }
            built.body
        };
        let rewritten_bytes = serde_json::to_vec(&rewritten)
            .map_err(|_| ApiError::bad_request("Request body must be valid JSON."))?;

        let mut upstream_headers =
            build_upstream_headers(channel, Some(&secret), service_account_token.as_deref());
        if upstream_protocol == ANTHROPIC_MESSAGES
            && !upstream_headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("anthropic-version"))
        {
            upstream_headers.push(("anthropic-version".to_owned(), "2023-06-01".to_owned()));
        }
        let mut builder = state
            .http
            .post(&url)
            .header(header::CONTENT_TYPE, "application/json")
            .header(
                header::ACCEPT,
                if stream {
                    "text/event-stream"
                } else {
                    "application/json"
                },
            )
            .header("X-Trace-Id", &trace_id)
            .body(rewritten_bytes);
        for (name, value) in upstream_headers {
            builder = builder.header(&name, &value);
        }
        let t2 = Instant::now();
        let send_result = tokio::time::timeout(state.config.upstream_timeout, builder.send()).await;
        let response = match send_result {
            Err(_) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                let message = "upstream request timed out";
                push_attempt_error(
                    &mut attempts,
                    &context,
                    "timeout_phase",
                    None,
                    Some(message.to_owned()),
                    None,
                    duration_ms,
                );
                last_error =
                    build_upstream_error_with_params(None, "", Some(message), &query_params);
                last_status = None;
                last_body = None;
                last_error_class = "timeout_phase".to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
            Ok(Err(err)) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                let class = if err.is_timeout() {
                    "timeout_phase"
                } else {
                    "upstream_unavailable"
                };
                let message = redact_text_with_params(&err.to_string(), &query_params);
                push_attempt_error(
                    &mut attempts,
                    &context,
                    class,
                    None,
                    Some(message.clone()),
                    None,
                    duration_ms,
                );
                last_error =
                    build_upstream_error_with_params(None, "", Some(&message), &query_params);
                last_status = None;
                last_body = None;
                last_error_class = class.to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
            Ok(Ok(response)) => response,
        };

        let status = response.status();
        let upstream_request_id = extract_upstream_request_id(response.headers());
        let retry_after_secs = parse_retry_after_header(response.headers());
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let t3 = Instant::now();

        if !status.is_success() {
            let body_result = tokio::time::timeout(Duration::from_secs(10), response.bytes()).await;
            let body_bytes = match body_result {
                Ok(Ok(bytes)) => bytes,
                _ => Bytes::new(),
            };
            let body_text = String::from_utf8_lossy(&body_bytes).into_owned();
            let upstream_error = build_upstream_error_with_params(
                Some(status.as_u16()),
                &body_text,
                None,
                &query_params,
            );
            let class = classify_upstream_status(status);
            let duration_ms = since_ms(attempt_start, Instant::now());
            let (_, message) = crate::upstream::upstream_error_summary(&upstream_error);
            push_attempt_error(
                &mut attempts,
                &context,
                class,
                Some(status.as_u16()),
                Some(message),
                None,
                duration_ms,
            );
            last_error = upstream_error;
            last_status = Some(status.as_u16());
            last_body = Some((body_bytes.clone(), content_type.clone()));
            last_error_class = class.to_owned();
            last_upstream_request_id = upstream_request_id.clone();
            last_retry_after = retry_after_secs;
            last_api_error = Some(if passthrough {
                upstream_failure_error(
                    Some(status.as_u16()),
                    &last_error,
                    Some((body_bytes, content_type.clone())),
                    retry_after_secs,
                )
            } else {
                let mapped =
                    mf_proto::upstream::map_error(&upstream_protocol, status.as_u16(), &body_text);
                let mut error = api_error_from_protocol_error(mapped);
                error.status = status;
                error.message = redact_text_with_params(&error.message, &query_params);
                error.retry_after = retry_after_secs.or((status.as_u16() == 429).then_some(60));
                error
            });
            if status.as_u16() == 429 || status.is_server_error() {
                let retry_after = retry_after_secs.map(Duration::from_secs);
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), retry_after);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), retry_after);
                continue;
            }
            // 4xx 参数类错误：不 fallback
            break;
        }
        let is_sse = stream
            && content_type
                .as_deref()
                .map(|ct| ct.to_ascii_lowercase().contains("text/event-stream"))
                .unwrap_or(false);

        if is_sse {
            let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(16);
            let mut meta = meta_base.clone();
            meta.model = alias.name.clone();
            meta.alias = alias.name.clone();
            meta.upstream_model = context.upstream_model.clone();
            meta.provider_id = provider_id.clone();
            meta.provider_code = provider_code.clone();
            meta.provider_name = provider_name.clone();
            meta.channel_id = Some(context.channel_id.clone());
            meta.channel_name = context.channel_name.clone();
            meta.channel_key_id = Some(channel_key.id.clone());
            meta.channel_key_label = channel_key.label.clone();
            meta.upstream_request_id = upstream_request_id.clone();
            meta.http_status = Some(status.as_u16());

            let task = StreamTask {
                state: Arc::clone(&state),
                snapshot: Arc::clone(&snapshot),
                alias_name: alias.name.clone(),
                entry_protocol: entry_protocol.to_owned(),
                upstream_protocol: upstream_protocol.clone(),
                passthrough,
                tools: ir.tools.clone(),
                dropped_fields: dropped_fields.clone(),
                client_ip: client_ip.clone(),
                user_agent: user_agent.clone(),
                sale_discount_bp: sale_discount.bp,
                sale_discount_source: sale_discount.source.to_owned(),
                channel_discount_bp: channel_cost_discount_bp,
                meta_base: meta,
                tenant_id: key.tenant_id.clone(),
                key_id: key.id.clone(),
                key_prefix: key.key_prefix.clone(),
                key_name: key.name.clone(),
                user_id: user_id.clone(),
                request_facts: request_facts.clone(),
                prompt_estimate,
                requested_at,
                request_id: request_id.clone(),
                trace_id: trace_id.clone(),
                t0,
                t2,
                t3,
                queue_ms,
                inflight_at_start,
                attempts,
                attempt_count,
                reserved_micro: reserve_micro,
                ledger_reservation: reservation.clone(),
                reserve_mode: ledger_ctx.mode().to_owned(),
                ledger: ledger_ctx.clone(),
                upstream_request_id: upstream_request_id.clone(),
                upstream_status: status.as_u16(),
                upstream_model: context.upstream_model.clone(),
                channel_id: context.channel_id.clone(),
                channel_name: context.channel_name.clone(),
                channel_key_id: channel_key.id.clone(),
                sensitive_query_params: query_params.clone(),
                admission_permit,
                provider_id,
                provider_code,
                provider_name,
                config_revision: snapshot.config_revision,
                fx_revision: snapshot.fx_revision,
                snapshot_hash: snapshot.snapshot_hash.clone(),
                model_version: alias.active_version.clone(),
                version_id: alias.active_version_id.clone(),
                load_test,
                response,
                tx,
                inflight_guard,
                reservation_guard,
            };
            tokio::spawn(task.run());

            let stream = ReceiverStream::new(rx);
            let mut response_headers = axum::http::HeaderMap::new();
            response_headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream; charset=utf-8"),
            );
            response_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            response_headers.insert(
                header::HeaderName::from_static("x-accel-buffering"),
                HeaderValue::from_static("no"),
            );
            if let Ok(value) = HeaderValue::from_str(&trace_id) {
                response_headers.insert(header::HeaderName::from_static("x-trace-id"), value);
            }
            if !upstream_request_id.is_empty() {
                if let Ok(value) = HeaderValue::from_str(&upstream_request_id) {
                    response_headers.insert(header::HeaderName::from_static("x-request-id"), value);
                }
            }
            let mut response = Response::new(Body::from_stream(stream));
            *response.status_mut() = StatusCode::OK;
            *response.headers_mut() = response_headers;
            return Ok(response);
        }

        // 非流式（或上游未返回 SSE）
        let body_result =
            tokio::time::timeout(state.config.upstream_timeout, response.bytes()).await;
        let upstream_body = match body_result {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(_)) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                let class = "stream_broken";
                let message = "failed to read upstream response body";
                push_attempt_error(
                    &mut attempts,
                    &context,
                    class,
                    Some(status.as_u16()),
                    Some(message.to_owned()),
                    None,
                    duration_ms,
                );
                last_error = build_upstream_error_with_params(
                    Some(status.as_u16()),
                    "",
                    Some(message),
                    &query_params,
                );
                last_status = Some(status.as_u16());
                last_body = None;
                last_error_class = class.to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
            Err(_) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                let class = "timeout_phase";
                let message = "upstream response body timed out";
                push_attempt_error(
                    &mut attempts,
                    &context,
                    class,
                    Some(status.as_u16()),
                    Some(message.to_owned()),
                    None,
                    duration_ms,
                );
                last_error = build_upstream_error_with_params(
                    Some(status.as_u16()),
                    "",
                    Some(message),
                    &query_params,
                );
                last_status = Some(status.as_u16());
                last_body = None;
                last_error_class = class.to_owned();
                state
                    .cooldown
                    .record_failure(&channel_cooldown_id, Instant::now(), None);
                state
                    .cooldown
                    .record_failure(&key_cooldown_id, Instant::now(), None);
                continue;
            }
        };
        let now = Instant::now();
        let duration_ms = since_ms(t0, now);
        let upstream_duration_ms = since_ms(t2, now);
        let ttft_ms = duration_ms;
        let upstream_ttft_ms = since_ms(t2, t3);
        let bytes_in = upstream_body.len() as u64;
        let parsed: Option<Value> = serde_json::from_slice(&upstream_body).ok();
        let parsed_response = parsed
            .as_ref()
            .and_then(|value| mf_proto::upstream::parse_response(&upstream_protocol, value).ok());
        let raw_usage = parsed_response
            .as_ref()
            .map(|response| response.usage_raw.clone())
            .filter(|usage| !mf_proto::ir::raw_usage_is_empty(usage))
            .or_else(|| {
                parsed
                    .as_ref()
                    .and_then(|value| value.get("usage"))
                    .filter(|usage| !mf_proto::ir::raw_usage_is_empty(usage))
                    .cloned()
            })
            .unwrap_or_else(|| Value::Object(Map::new()));
        let output_text = parsed_response
            .as_ref()
            .map(chat_response_output_with_tools)
            .unwrap_or_else(|| {
                parsed
                    .as_ref()
                    .map(|value| extract_non_stream_response(value).1)
                    .unwrap_or_default()
            });
        let finish_reason = parsed_response
            .as_ref()
            .map(|response| response.finish_reason.to_openai())
            .or_else(|| {
                parsed
                    .as_ref()
                    .and_then(|value| extract_non_stream_response(value).2)
            });
        let (effective_usage, estimated) = resolve_usage_for_protocol(
            &upstream_protocol,
            raw_usage.clone(),
            prompt_estimate,
            &output_text,
        );

        let mut meta = meta_base.clone();
        meta.upstream_model = context.upstream_model.clone();
        meta.provider_id = provider_id.clone();
        meta.provider_code = provider_code.clone();
        meta.provider_name = provider_name.clone();
        meta.channel_id = Some(context.channel_id.clone());
        meta.channel_name = context.channel_name.clone();
        meta.channel_key_id = Some(channel_key.id.clone());
        meta.channel_key_label = channel_key.label.clone();
        meta.upstream_request_id = upstream_request_id.clone();
        meta.http_status = Some(status.as_u16());
        meta.requested_at = Some(requested_at);
        meta.completed_at = Some(Utc::now().fixed_offset());
        meta.estimated = estimated;

        let response_facts = build_response_facts(
            finish_reason.as_deref(),
            estimated,
            &output_text,
            &effective_usage,
        );
        let charge_json = match compute_and_commit_success(
            alias,
            &snapshot,
            sale_discount.bp,
            sale_discount.source,
            channel_cost_discount_bp,
            &upstream_protocol,
            effective_usage.clone(),
            request_facts.clone(),
            response_facts.clone(),
            meta.clone(),
            requested_at,
        ) {
            Ok(charge) => charge,
            Err(err) => {
                // 定价异常：退款并告警
                let _ = ledger::refund(
                    &state.redis,
                    state.db.as_ref(),
                    &ledger_ctx,
                    &key.tenant_id,
                    &request_id,
                    &reservation,
                )
                .await;
                reservation_guard.disarm();
                return Err(err);
            }
        };
        let actual_micro = charge_json
            .get("charge_cny_micro")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        attempts.push(AttemptRecord {
            attempt_index,
            channel_id: context.channel_id.clone(),
            channel_name: context.channel_name.clone(),
            upstream_model: context.upstream_model.clone(),
            status: "success".to_owned(),
            error_class: None,
            http_status: Some(status.as_u16()),
            error_message: None,
            ttft_ms: Some(ttft_ms),
            upstream_ttft_ms: Some(upstream_ttft_ms),
            duration_ms: upstream_duration_ms,
            queue_ms,
            perf: json!({}),
        });
        let (prompt_tokens, completion_tokens, _) = usage_token_counts(&effective_usage);
        let output_tps = if stream {
            compute_output_tps(true, completion_tokens, duration_ms, Some(ttft_ms))
        } else {
            None
        };
        let mut perf = build_perf_json(
            1,
            0,
            Some(upstream_ttft_ms),
            &attempts,
            bytes_in,
            bytes_in,
            false,
            estimated,
            load_test,
        );
        attach_dropped_fields(&mut perf, &dropped_fields);
        let mut overdraft = false;
        match ledger::commit(
            &state.redis,
            state.db.as_ref(),
            &ledger_ctx,
            &key.tenant_id,
            &request_id,
            &reservation,
            actual_micro,
        )
        .await
        {
            Ok(result) => {
                overdraft = result.overdraft;
                reservation_guard.disarm();
            }
            Err(err) => {
                tracing::error!(error = %err, request_id = %request_id, "ledger commit failed");
                if state.config.strict_mode {
                    if let Err(refund_err) = ledger::refund(
                        &state.redis,
                        state.db.as_ref(),
                        &ledger_ctx,
                        &key.tenant_id,
                        &request_id,
                        &reservation,
                    )
                    .await
                    {
                        tracing::warn!(error = %refund_err, request_id = %request_id, "ledger refund after commit failure failed");
                    }
                    reservation_guard.disarm();
                    let completed_at = Utc::now().fixed_offset();
                    let final_duration_ms = elapsed_ms(t0).max(duration_ms);
                    let billing_error = json!({
                        "code": "billing_unavailable",
                        "type": "billing_error",
                        "message": "Billing ledger commit failed.",
                        "http_status": 503
                    });
                    observe_charge_flags(
                        &state.metrics,
                        &alias.name,
                        &upstream_protocol,
                        &charge_json,
                        false,
                    );
                    let failure_event = EventFields {
                        request_id: request_id.clone(),
                        trace_id: trace_id.clone(),
                        tenant_id: key.tenant_id.clone(),
                        key_id: key.id.clone(),
                        key_prefix: key.key_prefix.clone(),
                        key_name: key.name.clone(),
                        client_ip: client_ip.clone(),
                        user_agent: user_agent.clone(),
                        user_id: user_id.clone(),
                        alias: alias.name.clone(),
                        model: alias.name.clone(),
                        upstream_model: context.upstream_model.clone(),
                        provider_id: provider_id.clone(),
                        provider_code: provider_code.clone(),
                        provider_name: provider_name.clone(),
                        channel_id: Some(context.channel_id.clone()),
                        channel_name: context.channel_name.clone(),
                        outcome: "error",
                        error_class: Some("internal".to_owned()),
                        http_status: Some(503),
                        upstream_request_id: upstream_request_id.clone(),
                        upstream_error: billing_error,
                        requested_at,
                        completed_at,
                        stream,
                        attempt_count: attempt_count as i64,
                        queue_ms,
                        ttft_ms: Some(ttft_ms),
                        upstream_ttft_ms: Some(upstream_ttft_ms),
                        duration_ms: final_duration_ms,
                        upstream_duration_ms,
                        output_tps,
                        gateway_node: state.config.node_id.clone(),
                        inflight_at_start,
                        perf: perf.clone(),
                        raw_usage: raw_usage.clone(),
                        usage: effective_usage.clone(),
                        request_facts: request_facts.clone(),
                        response_facts: response_facts.clone(),
                        charge: charge_json.clone(),
                        reserve_amount_micro: reserve_micro,
                        reserve_mode: ledger_ctx.mode().to_owned(),
                        overdraft: false,
                        config_revision: snapshot.config_revision,
                        fx_revision: snapshot.fx_revision,
                        snapshot_hash: snapshot.snapshot_hash.clone(),
                        entry_protocol: entry_protocol.to_owned(),
                        protocol: upstream_protocol.clone(),
                        model_version: alias.active_version.clone(),
                        version_id: alias.active_version_id.clone(),
                    };
                    failure_event.log_completion();
                    emit_usage_event(&state, &request_id, &failure_event.into_json()).await;
                    state.metrics.record_tokens("input", prompt_tokens);
                    state.metrics.record_tokens("output", completion_tokens);
                    state.metrics.observe_timing(
                        Some(ttft_ms.max(0) as u64),
                        Some(upstream_ttft_ms.max(0) as u64),
                        final_duration_ms.max(0) as u64,
                    );
                    drop(inflight_guard);
                    return Err(ApiError::unavailable(
                        "billing_unavailable",
                        "Billing ledger commit failed.",
                    ));
                }
                reservation_guard.disarm();
            }
        }
        observe_charge_flags(
            &state.metrics,
            &alias.name,
            &upstream_protocol,
            &charge_json,
            overdraft,
        );
        let completed_at = Utc::now().fixed_offset();
        let event = EventFields {
            request_id: request_id.clone(),
            trace_id: trace_id.clone(),
            tenant_id: key.tenant_id.clone(),
            key_id: key.id.clone(),
            key_prefix: key.key_prefix.clone(),
            key_name: key.name.clone(),
            client_ip: client_ip.clone(),
            user_agent: user_agent.clone(),
            user_id: user_id.clone(),
            alias: alias.name.clone(),
            model: alias.name.clone(),
            upstream_model: context.upstream_model.clone(),
            provider_id: provider_id.clone(),
            provider_code: provider_code.clone(),
            provider_name: provider_name.clone(),
            channel_id: Some(context.channel_id.clone()),
            channel_name: context.channel_name.clone(),
            outcome: "success",
            error_class: None,
            http_status: Some(status.as_u16()),
            upstream_request_id: upstream_request_id.clone(),
            upstream_error: json!({}),
            requested_at,
            completed_at,
            stream,
            attempt_count: attempt_count as i64,
            queue_ms,
            ttft_ms: Some(ttft_ms),
            upstream_ttft_ms: Some(upstream_ttft_ms),
            duration_ms,
            upstream_duration_ms,
            output_tps,
            gateway_node: state.config.node_id.clone(),
            inflight_at_start,
            perf,
            raw_usage: raw_usage.clone(),
            usage: effective_usage.clone(),
            request_facts,
            response_facts,
            charge: charge_json,
            reserve_amount_micro: reserve_micro,
            reserve_mode: ledger_ctx.mode().to_owned(),
            overdraft,
            config_revision: snapshot.config_revision,
            fx_revision: snapshot.fx_revision,
            snapshot_hash: snapshot.snapshot_hash.clone(),
            entry_protocol: entry_protocol.to_owned(),
            protocol: upstream_protocol.clone(),
            model_version: alias.active_version.clone(),
            version_id: alias.active_version_id.clone(),
        };
        event.log_completion();
        emit_usage_event(&state, &request_id, &event.into_json()).await;

        state.metrics.record_request("success", &alias.name, None);
        state.metrics.record_tokens("input", prompt_tokens);
        state.metrics.record_tokens("output", completion_tokens);
        state.metrics.observe_timing(
            Some(ttft_ms as u64),
            Some(upstream_ttft_ms as u64),
            duration_ms as u64,
        );
        drop(inflight_guard);

        let (response_bytes, response_content_type) = if passthrough {
            (
                upstream_body.clone(),
                content_type.unwrap_or_else(|| "application/json".to_owned()),
            )
        } else {
            let mut chat_response = match parsed_response {
                Some(response) => response,
                None => ChatResponse {
                    id: String::new(),
                    model: String::new(),
                    content: if output_text.is_empty() {
                        Vec::new()
                    } else {
                        vec![ContentBlock::Text {
                            text: output_text.clone(),
                            cache_control: None,
                        }]
                    },
                    finish_reason: finish_reason
                        .as_deref()
                        .map(FinishReason::from_openai)
                        .unwrap_or(FinishReason::Stop),
                    usage_raw: Value::Null,
                },
            };
            chat_response.usage_raw = if mf_proto::ir::raw_usage_is_empty(&raw_usage) {
                effective_usage.clone()
            } else {
                raw_usage.clone()
            };
            let rendered = mf_proto::entry::render_response_with_tools(
                entry_protocol,
                &chat_response,
                &ir.tools,
            )
            .map_err(api_error_from_proto_error)?;
            let bytes = serde_json::to_vec(&rendered)
                .map_err(|_| ApiError::internal("Failed to serialize response."))?;
            (Bytes::from(bytes), "application/json".to_owned())
        };
        let mut response = Response::new(Body::from(response_bytes));
        *response.status_mut() = status;
        set_header(&mut response, "content-type", &response_content_type);
        set_header(&mut response, "x-trace-id", &trace_id);
        if !upstream_request_id.is_empty() {
            set_header(&mut response, "x-request-id", &upstream_request_id);
        }
        state.cooldown.record_success(&channel_cooldown_id);
        state.cooldown.record_success(&key_cooldown_id);
        return Ok(response);
    }

    // 全部失败 / 4xx 不 fallback
    if ledger_ctx.strict {
        if let Err(err) = ledger::refund(
            &state.redis,
            state.db.as_ref(),
            &ledger_ctx,
            &key.tenant_id,
            &request_id,
            &reservation,
        )
        .await
        {
            tracing::warn!(error = %err, request_id = %request_id, "ledger refund failed");
        }
    }
    reservation_guard.disarm();

    // 能力校验失败（未产生上游 attempt）也必须把返回给客户端的错误写入事件，
    // 否则用量日志只能看到默认的 upstream_unavailable 且没有错误详情/HTTP 状态。
    if attempts.is_empty() {
        if let Some(protocol_error) = &capability_error {
            let error = api_error_from_protocol_error(protocol_error.clone());
            last_error = json!({
                "code": error.code,
                "message": error.message,
                "type": error.error_type,
                "param": error.param
            });
            last_status = Some(error.status.as_u16());
            last_error_class = if error.status.is_client_error() {
                "invalid_request".to_owned()
            } else {
                "internal".to_owned()
            };
        }
    }

    let completed_at = Utc::now().fixed_offset();
    let duration_ms = elapsed_ms(t0).max(0);
    let attempt_total = attempts.len();
    let upstream_duration_ms = attempts
        .last()
        .map(|attempt| attempt.duration_ms + attempt.queue_ms)
        .unwrap_or(0);
    let ttft_ms: Option<i64> = None;
    let upstream_ttft_ms: Option<i64> = None;
    let mut meta = meta_base.clone();
    if let Some(context) = &last_context {
        meta.upstream_model = context.upstream_model.clone();
        meta.channel_id = Some(context.channel_id.clone());
        meta.channel_name = context.channel_name.clone();
    }
    meta.provider_id = provider_id.clone();
    meta.provider_code = provider_code.clone();
    meta.provider_name = provider_name.clone();
    meta.error_class = Some(last_error_class.clone());
    meta.http_status = last_status;
    meta.upstream_error = last_error.clone();
    meta.upstream_request_id = last_upstream_request_id.clone();
    meta.completed_at = Some(completed_at);
    let response_facts = json!({
        "finish_reason": null,
        "estimated": false,
        "output_chars": 0,
        "prompt_tokens": 0,
        "completion_tokens": 0,
        "total_tokens": 0
    });
    let charge = billing::zero_charge_json(alias, &snapshot, false);
    let mut perf = build_perf_json(0, 0, None, &attempts, 0, 0, false, false, load_test);
    attach_dropped_fields(&mut perf, &dropped_fields);
    let event = EventFields {
        request_id: request_id.clone(),
        trace_id: trace_id.clone(),
        tenant_id: key.tenant_id.clone(),
        key_id: key.id.clone(),
        key_prefix: key.key_prefix.clone(),
        key_name: key.name.clone(),
        client_ip: client_ip.clone(),
        user_agent: user_agent.clone(),
        user_id: user_id.clone(),
        alias: alias.name.clone(),
        model: alias.name.clone(),
        upstream_model: last_context
            .as_ref()
            .map(|context| context.upstream_model.clone())
            .unwrap_or_default(),
        provider_id: provider_id.clone(),
        provider_code: provider_code.clone(),
        provider_name: provider_name.clone(),
        channel_id: last_context
            .as_ref()
            .map(|context| context.channel_id.clone()),
        channel_name: last_context
            .as_ref()
            .map(|context| context.channel_name.clone())
            .unwrap_or_default(),
        outcome: "error",
        error_class: Some(last_error_class.clone()),
        http_status: last_status,
        upstream_request_id: last_upstream_request_id.clone(),
        upstream_error: last_error.clone(),
        requested_at,
        completed_at,
        stream,
        attempt_count: attempt_total as i64,
        queue_ms,
        ttft_ms,
        upstream_ttft_ms,
        duration_ms,
        upstream_duration_ms,
        output_tps: None,
        gateway_node: state.config.node_id.clone(),
        inflight_at_start,
        perf,
        raw_usage: json!({}),
        usage: json!({}),
        request_facts,
        response_facts,
        charge,
        reserve_amount_micro: reserve_micro,
        reserve_mode: ledger_ctx.mode().to_owned(),
        overdraft: false,
        config_revision: snapshot.config_revision,
        fx_revision: snapshot.fx_revision,
        snapshot_hash: snapshot.snapshot_hash.clone(),
        entry_protocol: entry_protocol.to_owned(),
        protocol: last_upstream_protocol,
        model_version: alias.active_version.clone(),
        version_id: alias.active_version_id.clone(),
    };
    event.log_completion();
    emit_usage_event(&state, &request_id, &event.into_json()).await;
    state.metrics.observe_timing(
        ttft_ms.map(|v| v as u64),
        upstream_ttft_ms.map(|v| v as u64),
        duration_ms as u64,
    );
    drop(inflight_guard);

    if attempts.is_empty() {
        if let Some(protocol_error) = capability_error {
            return Err(api_error_from_protocol_error(protocol_error));
        }
    }
    if let Some(error) = last_api_error {
        return Err(attach_upstream_request_id(error, &last_upstream_request_id));
    }
    Err(attach_upstream_request_id(
        upstream_failure_error(last_status, &last_error, last_body, last_retry_after),
        &last_upstream_request_id,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn efforts(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn resolved_effort(
        model_enabled: bool,
        model_efforts: &[&str],
        client: Option<ThinkingConfig>,
    ) -> Option<String> {
        let efforts = efforts(model_efforts);
        resolve_model_thinking(model_enabled, &efforts, client.as_ref())
            .and_then(|thinking| thinking.effort)
    }

    #[test]
    fn thinking_effort_fixed_mapping_and_default() {
        for (raw, expected) in [
            ("minimal", "low"),
            ("low", "low"),
            ("medium", "high"),
            ("high", "high"),
            ("xhigh", "high"),
            ("max", "max"),
            ("ultra", "max"),
        ] {
            assert_eq!(
                resolved_effort(
                    true,
                    &["low", "medium", "high", "xhigh", "max"],
                    Some(ThinkingConfig::from_effort(raw))
                ),
                Some(expected.to_owned()),
                "{raw}"
            );
        }
        // 缺省目标档 high。
        assert_eq!(
            resolved_effort(true, &["low", "medium", "high", "xhigh", "max"], None),
            Some("high".to_owned())
        );
        // Anthropic thinking 预算：2048(medium)→high 4096；8192(xhigh)→high；>8192→max。
        assert_eq!(
            resolved_effort(
                true,
                &["low", "high", "max"],
                Some(ThinkingConfig::from_budget(2048))
            ),
            Some("high".to_owned())
        );
        assert_eq!(
            resolved_effort(
                true,
                &["low", "high", "max"],
                Some(ThinkingConfig::from_budget(8192))
            ),
            Some("high".to_owned())
        );
        assert_eq!(
            resolved_effort(
                true,
                &["low", "high", "max"],
                Some(ThinkingConfig::from_budget(16384))
            ),
            Some("max".to_owned())
        );
    }

    #[test]
    fn thinking_effort_clamps_to_model_reasoning_efforts() {
        // 模型仅 [low, medium]：请求 high → ≤ high 的最高所选档 medium。
        assert_eq!(
            resolved_effort(
                true,
                &["low", "medium"],
                Some(ThinkingConfig::from_effort("high"))
            ),
            Some("medium".to_owned())
        );
        // 模型仅 [low, high]：请求 medium(→high) 在集合内 → high。
        assert_eq!(
            resolved_effort(
                true,
                &["low", "high"],
                Some(ThinkingConfig::from_effort("medium"))
            ),
            Some("high".to_owned())
        );
        // 模型仅 [high, max]：请求 low 无 ≤ low 档 → 取所选最低档 high。
        assert_eq!(
            resolved_effort(
                true,
                &["high", "max"],
                Some(ThinkingConfig::from_effort("low"))
            ),
            Some("high".to_owned())
        );
        // 模型仅 [low]：请求 max → ≤ max 的最高所选档 low。
        assert_eq!(
            resolved_effort(true, &["low"], Some(ThinkingConfig::from_effort("max"))),
            Some("low".to_owned())
        );
        // 缺省且模型不含 high → 取所选最高档。
        assert_eq!(
            resolved_effort(true, &["low"], None),
            Some("low".to_owned())
        );
        assert_eq!(
            resolved_effort(true, &["low", "medium"], None),
            Some("medium".to_owned())
        );
        // 旧快照缺 reasoning_efforts（空）按全选处理。
        assert_eq!(
            resolved_effort(true, &[], Some(ThinkingConfig::from_effort("xhigh"))),
            Some("high".to_owned())
        );
    }

    #[test]
    fn thinking_disabled_clears_params() {
        assert_eq!(
            resolved_effort(
                false,
                &["low", "medium", "high", "xhigh", "max"],
                Some(ThinkingConfig::from_effort("high"))
            ),
            None
        );
        assert_eq!(
            resolved_effort(
                true,
                &["low", "medium", "high", "xhigh", "max"],
                Some(ThinkingConfig::disabled())
            ),
            None
        );
        assert_eq!(
            resolved_effort(true, &["high"], None),
            Some("high".to_owned())
        );
    }

    #[test]
    fn upstream_endpoint_avoids_duplicate_version_segment() {
        assert_eq!(
            join_upstream_endpoint("https://api.deepseek.com/anthropic", "v1/messages"),
            "https://api.deepseek.com/anthropic/v1/messages"
        );
        assert_eq!(
            join_upstream_endpoint("https://open-gateway.anspire.cn/v1", "v1/messages"),
            "https://open-gateway.anspire.cn/v1/messages"
        );
        assert_eq!(
            join_upstream_endpoint("https://open-gateway.anspire.cn/v1/", "v1/messages"),
            "https://open-gateway.anspire.cn/v1/messages"
        );
        assert_eq!(
            join_upstream_endpoint("https://open-gateway.anspire.cn/v6", "chat/completions"),
            "https://open-gateway.anspire.cn/v6/chat/completions"
        );
        assert_eq!(
            join_upstream_endpoint("https://api.openai.com/v1", "responses"),
            "https://api.openai.com/v1/responses"
        );
        assert_eq!(
            join_upstream_endpoint("https://example.com/v10", "v1/messages"),
            "https://example.com/v10/messages"
        );
        assert_eq!(
            join_upstream_endpoint("https://api.example.com", "chat/completions"),
            "https://api.example.com/chat/completions"
        );
        assert_eq!(
            join_upstream_endpoint(
                "https://generativelanguage.googleapis.com",
                "v1beta/models/gemini-2.5-pro:generateContent"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:generateContent"
        );
        assert_eq!(
            join_upstream_endpoint(
                "https://generativelanguage.googleapis.com/v1beta",
                "v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
        );
    }

    #[test]
    fn gemini_endpoint_supports_ai_studio_and_vertex_ai_bases() {
        assert_eq!(
            build_gemini_endpoint(
                "https://generativelanguage.googleapis.com",
                "gemini-2.5-pro",
                false
            )
            .unwrap(),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:generateContent"
        );
        assert_eq!(
            build_gemini_endpoint(
                "https://generativelanguage.googleapis.com/v1beta",
                "models/gemini-2.5-pro",
                true
            )
            .unwrap(),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
        );
        assert_eq!(
            build_gemini_endpoint(
                "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1",
                "gemini-2.5-pro",
                false
            )
            .unwrap(),
            "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1/publishers/google/models/gemini-2.5-pro:generateContent"
        );
        assert_eq!(
            build_gemini_endpoint(
                "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1",
                "gemini-2.5-pro",
                true
            )
            .unwrap(),
            "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1/publishers/google/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
        );
        // 只填到 projects/{project}：由区域主机名推导 location。
        assert_eq!(
            build_gemini_endpoint(
                "https://europe-west4-aiplatform.googleapis.com/v1/projects/demo-proj",
                "gemini-2.5-pro",
                false
            )
            .unwrap(),
            "https://europe-west4-aiplatform.googleapis.com/v1/projects/demo-proj/locations/europe-west4/publishers/google/models/gemini-2.5-pro:generateContent"
        );
        assert_eq!(
            build_gemini_endpoint(
                "https://aiplatform.googleapis.com/v1/projects/demo-proj/locations/global",
                "gemini-2.5-pro",
                false
            )
            .unwrap(),
            "https://aiplatform.googleapis.com/v1/projects/demo-proj/locations/global/publishers/google/models/gemini-2.5-pro:generateContent"
        );
        assert_eq!(
            build_gemini_endpoint(
                "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1/publishers/google/models",
                "gemini-2.5-pro",
                false
            )
            .unwrap(),
            "https://us-central1-aiplatform.googleapis.com/v1/projects/demo-proj/locations/us-central1/publishers/google/models/gemini-2.5-pro:generateContent"
        );
        // Vertex 主机但缺少 project/location：明确报错而不是拼出错误路径。
        assert!(build_gemini_endpoint(
            "https://us-central1-aiplatform.googleapis.com",
            "gemini-2.5-pro",
            false
        )
        .is_err());
    }

    #[test]
    fn proto_unsupported_capability_maps_to_400() {
        let error = api_error_from_proto_error(mf_proto::ProtoError::unsupported_capability(
            "response_format",
            OPENAI_CHAT,
        ));
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
        assert_eq!(error.code, "unsupported_capability");
        assert_eq!(error.param.as_deref(), Some("response_format"));
    }

    #[test]
    fn default_max_tokens_uses_max_across_candidate_protocols() {
        let protocols: BTreeSet<String> = ["openai_chat", "anthropic_messages"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(max_default_max_tokens(&protocols), 32000);
        let chat_only: BTreeSet<String> = ["openai_chat".to_owned()].into_iter().collect();
        assert_eq!(max_default_max_tokens(&chat_only), 1024);
    }

    #[test]
    fn distinct_protocols_cover_all_candidate_routes() {
        use crate::routing::{RouteCandidate, RouteTransform};
        use crate::snapshot::{ChannelCfg, RouteTarget};
        use std::collections::BTreeMap;
        let channel = ChannelCfg {
            id: "ch".to_owned(),
            name: "chan".to_owned(),
            base_url: "https://api.example.com".to_owned(),
            protocol_base_urls: BTreeMap::new(),
            cost_discount_bp: 10_000,
            status: "active".to_owned(),
            auth_type: "bearer".to_owned(),
            auth_header_name: "Authorization".to_owned(),
            auth_value_prefix: "Bearer ".to_owned(),
            auth_query_name: String::new(),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            service_account_email: String::new(),
            service_account_token_uri: String::new(),
            service_account_scope: String::new(),
            keys: Vec::new(),
        };
        let route = RouteTarget {
            route_target_id: "rt".to_owned(),
            version_id: None,
            channel_id: "ch".to_owned(),
            upstream_model: "up".to_owned(),
            protocols: vec!["openai_chat".to_owned()],
            normalize_targets: BTreeMap::new(),
            priority: 10,
            weight: 1,
        };
        let candidates = vec![
            RouteCandidate {
                route: &route,
                channel: &channel,
                transform: RouteTransform::Canonical {
                    upstream_protocol: "anthropic_messages",
                },
            },
            RouteCandidate {
                route: &route,
                channel: &channel,
                transform: RouteTransform::Passthrough,
            },
        ];
        let protocols = distinct_upstream_protocols(&candidates, "openai_chat");
        assert_eq!(protocols.len(), 2);
        assert!(protocols.contains("anthropic_messages"));
        assert!(protocols.contains("openai_chat"));
    }

    #[test]
    fn reserve_takes_max_across_distinct_protocol_books() {
        let payload: crate::snapshot::SnapshotPayload = serde_json::from_value(json!({
            "schema_version": 1,
            "aliases": [{
                "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                "name": "dual-model",
                "status": "active",
                "discount_bp": 10000,
                "currency": "CNY",
                "tier_scheme": {"levels": []},
                "schedule": {},
                "items": [
                    {
                        "item_code": "text_input", "unit": "token", "category": "input",
                        "per_units": 1000000, "prices": {"default": 1000000},
                        "cost_prices": {"default": 0}, "cost_mode": "computed",
                        "status": "active", "mapping": {}
                    },
                    {
                        "item_code": "extra_input", "unit": "token", "category": "input",
                        "per_units": 1000000, "prices": {"default": 5000000},
                        "cost_prices": {"default": 0}, "cost_mode": "computed",
                        "status": "active", "mapping": {}
                    }
                ],
                "routes": [{
                    "route_target_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                    "version_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                    "upstream_model": "dual-model",
                    "protocols": ["openai_chat", "anthropic_messages"],
                    "priority": 10, "weight": 1
                }],
                "mappings_by_protocol": {
                    "openai_chat": {
                        "text_input": {"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]}
                    },
                    "anthropic_messages": {
                        "text_input": {"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]},
                        "extra_input": {"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]}
                    }
                }
            }],
            "channels": [{
                "id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                "name": "chan", "base_url": "https://api.example.com", "status": "active"
            }],
            "tenants": [{"id": "tttttttt-tttt-tttt-tttt-tttttttttttt", "status": "active"}]
        }))
        .expect("payload");
        let snapshot = crate::snapshot::compile_snapshot(&payload).expect("compile");
        let alias = snapshot.aliases.get("dual-model").expect("alias");
        let meta = Meta::default();
        let requested_at = DateTime::parse_from_rfc3339("2026-12-31T10:00:00+08:00").unwrap();
        let protocols: BTreeSet<String> = ["openai_chat", "anthropic_messages"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let max = compute_reserve_micro_max(
            alias,
            &snapshot,
            10_000,
            &protocols,
            1000,
            1000,
            &meta,
            requested_at,
        )
        .expect("reserve max");
        let openai = billing::compute_reserve_micro(
            alias,
            &snapshot,
            10_000,
            "openai_chat",
            1000,
            1000,
            &meta,
            requested_at,
        )
        .expect("openai reserve");
        let anthropic = billing::compute_reserve_micro(
            alias,
            &snapshot,
            10_000,
            "anthropic_messages",
            1000,
            1000,
            &meta,
            requested_at,
        )
        .expect("anthropic reserve");
        assert!(anthropic > openai, "anthropic={anthropic} openai={openai}");
        assert_eq!(max, anthropic.max(openai));
    }

    #[test]
    fn charge_flags_observe_warns_and_records_bounded_metrics() {
        let metrics = crate::observability::metrics::Metrics::new();
        observe_charge_flags(
            &metrics,
            "test-model",
            "openai_chat",
            &json!({"flags": {"mapping_miss": true}, "warnings": ["mapping_miss:text_input"]}),
            true,
        );
        let rendered = metrics.render();
        assert!(rendered.contains(
            "mf_gateway_charge_flags_total{flag=\"mapping_miss\",alias=\"test-model\",protocol=\"openai_chat\"} 1"
        ));
        assert!(rendered.contains(
            "mf_gateway_charge_flags_total{flag=\"warnings\",alias=\"test-model\",protocol=\"openai_chat\"} 1"
        ));
        assert!(rendered.contains(
            "mf_gateway_charge_flags_total{flag=\"overdraft\",alias=\"test-model\",protocol=\"openai_chat\"} 1"
        ));
    }
}
