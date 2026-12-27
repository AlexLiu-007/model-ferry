//! 请求管线主流程：解析 → 鉴权 → 限流 → 预检/预留 → 路由转发 → usage 采集 → 定价 → 结算 → 事件 → 响应。

use super::guards::{InFlightGuard, ReservationGuard};
use super::set_header;
use super::stream::StreamTask;
use super::telemetry::{
    build_perf_json, build_request_facts, build_response_facts, compute_output_tps,
    usage_token_counts, AttemptContext, AttemptRecord, EventFields,
};
use crate::api::error::ApiError;
use crate::auth::{authenticate_key, check_model_allowed};
use crate::billing;
use crate::ledger::{self, LedgerContext};
use crate::observability::event::emit_usage_event;
use crate::routing::ratelimit::check_rate_limits;
use crate::routing::{build_candidates, build_upstream_headers, select_channel_key};
use crate::snapshot::{ChannelCfg, CompiledAlias, CompiledSnapshot};
use crate::state::AppState;
use crate::upstream::{
    build_upstream_error, estimate_prompt_tokens, extract_non_stream_response, is_stream_request,
    requested_max_tokens, resolve_usage, rewrite_request_body,
};
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::{DateTime, FixedOffset, Utc};
use mf_billing::Meta;
use serde_json::{json, Map, Value};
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
    headers
        .get("x-trace-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 128
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        })
        .map(str::to_owned)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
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

fn build_upstream_url(channel: &ChannelCfg, secret: Option<&str>) -> Result<String, String> {
    let base = channel.effective_base_url("openai_chat");
    if base.is_empty() {
        return Err("channel base_url is empty".to_owned());
    }
    let endpoint = format!("{}/chat/completions", base.trim_end_matches('/'));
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
                        retry_after: (status == Some(429)).then_some(60),
                        passthrough_body: Some(body),
                        passthrough_content_type: content_type,
                    };
                }
            }
        }
    }
    let mut error = ApiError::new(status_code, &code, message).with_type("upstream_error");
    if status == Some(429) {
        error = error.with_retry_after(60);
    }
    error
}

/// POST /v1/chat/completions 入口包装（统一记录错误指标）。
pub async fn chat_completions(
    state: Arc<AppState>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Response {
    let model_label = extract_model_label(&body_bytes);
    match handle_chat_completions(state.clone(), headers, &body_bytes).await {
        Ok(response) => response,
        Err(error) => {
            state.metrics.record_request(
                error_status_label(&error),
                &model_label,
                Some(&error.code),
            );
            error.into_response()
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_and_commit_success(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    group_bp: i32,
    usage: Value,
    request_facts: Value,
    response_facts: Value,
    meta: Meta,
    requested_at: DateTime<FixedOffset>,
) -> Result<Value, ApiError> {
    match billing::compute_charge(
        alias,
        snapshot,
        group_bp,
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
            tracing::error!(error = %err, alias = %alias.name, "final pricing failed");
            Err(ApiError::internal("Failed to price the request."))
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_chat_completions(
    state: Arc<AppState>,
    headers: HeaderMap,
    body_bytes: &[u8],
) -> Result<Response, ApiError> {
    let t0 = Instant::now();
    let requested_at = Utc::now().fixed_offset();
    let snapshot = state.snapshot().ok_or_else(|| {
        ApiError::unavailable("gateway_unavailable", "Gateway snapshot is not loaded.")
    })?;
    let (key, tenant) = authenticate_key(&snapshot, &headers, requested_at)?;
    let key = key.clone();
    let tenant = tenant.clone();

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

    let stream = is_stream_request(&body);
    let prompt_estimate = estimate_prompt_tokens(&body);
    let max_tokens = requested_max_tokens(&body);
    let tpm_tokens = prompt_estimate.saturating_add(max_tokens).max(0);
    let request_id = uuid::Uuid::new_v4().to_string();
    let trace_id = extract_trace_id(&headers);
    let load_test = headers.contains_key("x-load-test");
    let ledger_ctx = LedgerContext::from_config(&state.config);

    let inflight_at_start = state.metrics.inflight_start();
    let inflight_guard = InFlightGuard {
        metrics: Arc::clone(&state.metrics),
    };

    // 限流（RPM/TPM）
    check_rate_limits(&state.redis, &state.config, &key, &request_id, tpm_tokens).await?;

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
    let candidates = {
        let mut rng = rand::thread_rng();
        build_candidates(&snapshot, alias, requested_at, &mut rng)?
    };
    let group_bp = billing::group_bp_for_tenant(&snapshot, &tenant);

    // 定价预留估算 R
    let meta_base = billing::base_meta(&request_id, alias, &trace_id, requested_at);
    let reserve_micro = billing::compute_reserve_micro(
        alias,
        &snapshot,
        group_bp,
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
    state.metrics.observe_queue(queue_ms.max(0) as u64);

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

    for candidate in &candidates {
        if attempt_count >= state.config.max_attempts {
            break;
        }
        let channel = candidate.channel;
        let Some(channel_key) = ({
            let mut rng = rand::thread_rng();
            select_channel_key(channel, requested_at, &mut rng).cloned()
        }) else {
            continue;
        };
        attempt_count += 1;
        let attempt_index = attempt_count;
        let context = AttemptContext::from_candidate(candidate);
        last_context = Some(context.clone());
        last_upstream_request_id.clear();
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
                error_message: message.map(|m| crate::upstream::truncate_utf8(&m, 512)),
                ttft_ms: upstream_ttft_ms,
                upstream_ttft_ms,
                duration_ms,
                queue_ms,
                perf: json!({}),
            });
        };

        let secret = match state
            .secret_cache
            .decrypt(&channel_key, &state.config.channel_secret_key)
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
                continue;
            }
        };
        let url = match build_upstream_url(channel, Some(&secret)) {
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
                last_error = build_upstream_error(None, "", Some(&err));
                last_status = None;
                last_body = None;
                last_error_class = "internal".to_owned();
                continue;
            }
        };
        let rewritten = rewrite_request_body(&body, &context.upstream_model)?;
        let rewritten_bytes = serde_json::to_vec(&rewritten)
            .map_err(|_| ApiError::bad_request("Request body must be valid JSON."))?;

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
        for (name, value) in build_upstream_headers(channel, Some(&secret)) {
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
                last_error = build_upstream_error(None, "", Some(message));
                last_status = None;
                last_body = None;
                last_error_class = "timeout_phase".to_owned();
                continue;
            }
            Ok(Err(err)) => {
                let duration_ms = since_ms(attempt_start, Instant::now());
                let class = if err.is_timeout() {
                    "timeout_phase"
                } else {
                    "upstream_unavailable"
                };
                let message = err.to_string();
                push_attempt_error(
                    &mut attempts,
                    &context,
                    class,
                    None,
                    Some(message.clone()),
                    None,
                    duration_ms,
                );
                last_error = build_upstream_error(None, "", Some(&message));
                last_status = None;
                last_body = None;
                last_error_class = class.to_owned();
                continue;
            }
            Ok(Ok(response)) => response,
        };

        let status = response.status();
        let upstream_request_id = extract_upstream_request_id(response.headers());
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
            let upstream_error = build_upstream_error(Some(status.as_u16()), &body_text, None);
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
            last_body = Some((body_bytes, content_type.clone()));
            last_error_class = class.to_owned();
            last_upstream_request_id = upstream_request_id.clone();
            if status.as_u16() == 429 || status.is_server_error() {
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
            meta.upstream_request_id = upstream_request_id.clone();
            meta.http_status = Some(status.as_u16());

            let task = StreamTask {
                state: Arc::clone(&state),
                snapshot: Arc::clone(&snapshot),
                alias_name: alias.name.clone(),
                group_bp,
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
                upstream_request_id,
                upstream_status: status.as_u16(),
                upstream_model: context.upstream_model.clone(),
                channel_id: context.channel_id.clone(),
                channel_name: context.channel_name.clone(),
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
                last_error = build_upstream_error(Some(status.as_u16()), "", Some(message));
                last_status = Some(status.as_u16());
                last_body = None;
                last_error_class = class.to_owned();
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
                last_error = build_upstream_error(Some(status.as_u16()), "", Some(message));
                last_status = Some(status.as_u16());
                last_body = None;
                last_error_class = class.to_owned();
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
        let (raw_usage, output_text, finish_reason) = parsed
            .as_ref()
            .map(extract_non_stream_response)
            .unwrap_or((None, String::new(), None));
        let raw_usage = raw_usage.unwrap_or_else(|| Value::Object(Map::new()));
        let (effective_usage, estimated) =
            resolve_usage(raw_usage.clone(), prompt_estimate, &output_text);

        let mut meta = meta_base.clone();
        meta.upstream_model = context.upstream_model.clone();
        meta.provider_id = provider_id.clone();
        meta.provider_code = provider_code.clone();
        meta.provider_name = provider_name.clone();
        meta.channel_id = Some(context.channel_id.clone());
        meta.channel_name = context.channel_name.clone();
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
            group_bp,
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
        let perf = build_perf_json(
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
                    let failure_event = EventFields {
                        request_id: request_id.clone(),
                        trace_id: trace_id.clone(),
                        tenant_id: key.tenant_id.clone(),
                        key_id: key.id.clone(),
                        key_prefix: key.key_prefix.clone(),
                        key_name: key.name.clone(),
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
                        model_version: alias.active_version.clone(),
                        version_id: alias.active_version_id.clone(),
                    };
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
        let completed_at = Utc::now().fixed_offset();
        let event = EventFields {
            request_id: request_id.clone(),
            trace_id: trace_id.clone(),
            tenant_id: key.tenant_id.clone(),
            key_id: key.id.clone(),
            key_prefix: key.key_prefix.clone(),
            key_name: key.name.clone(),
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
            raw_usage,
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
            model_version: alias.active_version.clone(),
            version_id: alias.active_version_id.clone(),
        };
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

        let mut response = Response::new(Body::from(upstream_body));
        *response.status_mut() = status;
        if let Some(ct) = content_type.as_deref() {
            set_header(&mut response, "content-type", ct);
        } else {
            set_header(&mut response, "content-type", "application/json");
        }
        set_header(&mut response, "x-trace-id", &trace_id);
        if !upstream_request_id.is_empty() {
            set_header(&mut response, "x-request-id", &upstream_request_id);
        }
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
    let perf = build_perf_json(0, 0, None, &attempts, 0, 0, false, false, load_test);
    let event = EventFields {
        request_id: request_id.clone(),
        trace_id: trace_id.clone(),
        tenant_id: key.tenant_id.clone(),
        key_id: key.id.clone(),
        key_prefix: key.key_prefix.clone(),
        key_name: key.name.clone(),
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
        model_version: alias.active_version.clone(),
        version_id: alias.active_version_id.clone(),
    };
    emit_usage_event(&state, &request_id, &event.into_json()).await;
    state.metrics.observe_timing(
        ttft_ms.map(|v| v as u64),
        upstream_ttft_ms.map(|v| v as u64),
        duration_ms as u64,
    );
    drop(inflight_guard);

    Err(upstream_failure_error(last_status, &last_error, last_body))
}
