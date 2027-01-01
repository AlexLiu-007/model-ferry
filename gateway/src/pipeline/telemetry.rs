//! 请求内遥测与事件结构：AttemptRecord/AttemptContext、perf 裁剪、EventFields 及事实提取。

use crate::routing::RouteCandidate;
use chrono::{DateTime, FixedOffset};
use serde::Serialize;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct AttemptRecord {
    pub(crate) attempt_index: usize,
    pub(crate) channel_id: String,
    pub(crate) channel_name: String,
    pub(crate) upstream_model: String,
    pub(crate) status: String,
    pub(crate) error_class: Option<String>,
    pub(crate) http_status: Option<u16>,
    pub(crate) error_message: Option<String>,
    pub(crate) ttft_ms: Option<i64>,
    pub(crate) upstream_ttft_ms: Option<i64>,
    pub(crate) duration_ms: i64,
    pub(crate) queue_ms: i64,
    pub(crate) perf: Value,
}

#[derive(Clone, Debug)]
pub(crate) struct AttemptContext {
    pub(crate) channel_id: String,
    pub(crate) channel_name: String,
    pub(crate) upstream_model: String,
}

impl AttemptContext {
    pub(crate) fn from_candidate(candidate: &RouteCandidate<'_>) -> Self {
        Self {
            channel_id: candidate.channel.id.clone(),
            channel_name: candidate.channel.name.clone(),
            upstream_model: candidate.route.upstream_model.clone(),
        }
    }
}

pub(crate) fn build_request_facts(body: &Value, model: &str, stream: bool) -> Value {
    let message_count = body
        .get("messages")
        .and_then(Value::as_array)
        .map(|messages| messages.len())
        .or_else(|| {
            body.get("input").map(|input| match input {
                Value::Array(items) => items.len(),
                Value::String(text) if !text.is_empty() => 1,
                _ => 0,
            })
        })
        .or_else(|| {
            body.get("contents")
                .and_then(Value::as_array)
                .map(|contents| contents.len())
        })
        .unwrap_or(0);
    let tool_count = body
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| tools.len())
        .unwrap_or(0);
    let mut facts = Map::new();
    facts.insert("model".to_owned(), Value::String(model.to_owned()));
    facts.insert("stream".to_owned(), Value::Bool(stream));
    facts.insert(
        "message_count".to_owned(),
        Value::Number(serde_json::Number::from(message_count)),
    );
    facts.insert(
        "tool_count".to_owned(),
        Value::Number(serde_json::Number::from(tool_count)),
    );
    for field in [
        "max_tokens",
        "max_completion_tokens",
        "max_output_tokens",
        "stop_sequences",
        "temperature",
        "top_p",
        "n",
        "presence_penalty",
        "frequency_penalty",
        "stop",
        "response_format",
        "reasoning_effort",
        "reasoning",
        "thinking",
    ] {
        if let Some(value) = body.get(field) {
            facts.insert(field.to_owned(), value.clone());
        }
    }
    Value::Object(facts)
}

pub(crate) fn build_response_facts(
    finish_reason: Option<&str>,
    estimated: bool,
    output_text: &str,
    usage: &Value,
) -> Value {
    let (prompt, completion, total) = usage_token_counts(usage);
    json!({
        "finish_reason": finish_reason,
        "estimated": estimated,
        "output_chars": output_text.chars().count(),
        "prompt_tokens": prompt,
        "completion_tokens": completion,
        "total_tokens": total
    })
}

pub(crate) fn usage_token_counts(usage: &Value) -> (i64, i64, i64) {
    let prompt = usage
        .get("prompt_tokens")
        .or_else(|| usage.get("input_tokens"))
        .or_else(|| usage.get("promptTokenCount"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    let completion = match usage
        .get("completion_tokens")
        .or_else(|| usage.get("output_tokens"))
        .and_then(Value::as_i64)
    {
        Some(value) => value.max(0),
        None => {
            let candidates = usage
                .get("candidatesTokenCount")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            let thoughts = usage
                .get("thoughtsTokenCount")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            candidates.saturating_add(thoughts)
        }
    };
    let total = usage
        .get("total_tokens")
        .or_else(|| usage.get("totalTokenCount"))
        .and_then(Value::as_i64)
        .unwrap_or(prompt + completion)
        .max(0);
    (prompt, completion, total)
}

fn shrink_perf(mut perf: Value) -> Value {
    let serialized_len = serde_json::to_string(&perf).map(|s| s.len()).unwrap_or(0);
    if serialized_len <= 1024 {
        return perf;
    }
    if let Some(obj) = perf.as_object_mut() {
        if let Some(attempts) = obj.get_mut("attempts").and_then(Value::as_array_mut) {
            for attempt in attempts.iter_mut() {
                if let Some(attempt_obj) = attempt.as_object_mut() {
                    attempt_obj.remove("error_message");
                    attempt_obj.remove("perf");
                }
            }
        }
        obj.insert("truncated".to_owned(), Value::Bool(true));
    }
    let serialized_len = serde_json::to_string(&perf).map(|s| s.len()).unwrap_or(0);
    if serialized_len > 1024 {
        if let Some(obj) = perf.as_object_mut() {
            obj.remove("attempts");
            obj.insert("truncated".to_owned(), Value::Bool(true));
        }
    }
    perf
}

pub(crate) fn merge_dropped_fields(target: &mut Vec<String>, fields: &[String]) {
    for field in fields {
        if !field.is_empty() && !target.iter().any(|existing| existing == field) {
            target.push(field.clone());
        }
    }
}

pub(crate) fn attach_dropped_fields(perf: &mut Value, fields: &[String]) {
    if fields.is_empty() {
        return;
    }
    if let Some(object) = perf.as_object_mut() {
        object.insert("dropped_fields".to_owned(), json!(fields));
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_perf_json(
    chunk_count: u64,
    max_chunk_gap_ms: i64,
    first_chunk_ms: Option<i64>,
    attempts: &[AttemptRecord],
    bytes_in: u64,
    bytes_out: u64,
    client_abort: bool,
    estimated: bool,
    load_test: bool,
) -> Value {
    let perf = json!({
        "chunk_count": chunk_count,
        "max_chunk_gap_ms": max_chunk_gap_ms,
        "first_chunk_ms": first_chunk_ms,
        "retry_count": attempts.len().saturating_sub(1),
        "attempts": attempts,
        "bytes_in": bytes_in,
        "bytes_out": bytes_out,
        "client_abort": client_abort,
        "estimated": estimated,
        "load_test": load_test
    });
    shrink_perf(perf)
}

#[derive(Clone)]
pub(crate) struct EventFields {
    pub(crate) request_id: String,
    pub(crate) trace_id: String,
    pub(crate) tenant_id: String,
    pub(crate) key_id: String,
    pub(crate) key_prefix: String,
    pub(crate) key_name: String,
    pub(crate) client_ip: String,
    pub(crate) user_agent: String,
    pub(crate) user_id: Option<String>,
    pub(crate) alias: String,
    pub(crate) model: String,
    pub(crate) upstream_model: String,
    pub(crate) provider_id: Option<String>,
    pub(crate) provider_code: String,
    pub(crate) provider_name: String,
    pub(crate) channel_id: Option<String>,
    pub(crate) channel_name: String,
    pub(crate) outcome: &'static str,
    pub(crate) error_class: Option<String>,
    pub(crate) http_status: Option<u16>,
    pub(crate) upstream_request_id: String,
    pub(crate) upstream_error: Value,
    pub(crate) requested_at: DateTime<FixedOffset>,
    pub(crate) completed_at: DateTime<FixedOffset>,
    pub(crate) stream: bool,
    pub(crate) attempt_count: i64,
    pub(crate) queue_ms: i64,
    pub(crate) ttft_ms: Option<i64>,
    pub(crate) upstream_ttft_ms: Option<i64>,
    pub(crate) duration_ms: i64,
    pub(crate) upstream_duration_ms: i64,
    pub(crate) output_tps: Option<f64>,
    pub(crate) gateway_node: String,
    pub(crate) inflight_at_start: i64,
    pub(crate) perf: Value,
    pub(crate) raw_usage: Value,
    pub(crate) usage: Value,
    pub(crate) request_facts: Value,
    pub(crate) response_facts: Value,
    pub(crate) charge: Value,
    pub(crate) reserve_amount_micro: i64,
    pub(crate) reserve_mode: String,
    pub(crate) overdraft: bool,
    pub(crate) config_revision: i64,
    pub(crate) fx_revision: i64,
    pub(crate) snapshot_hash: String,
    pub(crate) entry_protocol: String,
    pub(crate) protocol: String,
    pub(crate) model_version: String,
    pub(crate) version_id: Option<String>,
}

impl EventFields {
    pub(crate) fn log_completion(&self) {
        let (prompt_tokens, completion_tokens, _) = usage_token_counts(&self.usage);
        let http_status = self.http_status.unwrap_or(0);
        let ttft_ms = self.ttft_ms.unwrap_or(0);
        if self.outcome == "success" {
            tracing::info!(
                request_id = %self.request_id,
                trace_id = %self.trace_id,
                entry_protocol = %self.entry_protocol,
                upstream_protocol = %self.protocol,
                model = %self.model,
                upstream_model = %self.upstream_model,
                channel = %self.channel_name,
                stream = self.stream,
                http_status,
                outcome = self.outcome,
                duration_ms = self.duration_ms,
                ttft_ms,
                prompt_tokens,
                completion_tokens,
                attempts = self.attempt_count,
                "gateway request completed"
            );
            return;
        }
        let (error_code, error_message) =
            crate::upstream::upstream_error_summary(&self.upstream_error);
        let safe_message =
            crate::upstream::truncate_utf8(&crate::upstream::redact_text(&error_message), 200);
        if matches!(http_status, 401 | 403) {
            tracing::info!(
                request_id = %self.request_id,
                trace_id = %self.trace_id,
                entry_protocol = %self.entry_protocol,
                upstream_protocol = %self.protocol,
                model = %self.model,
                upstream_model = %self.upstream_model,
                channel = %self.channel_name,
                stream = self.stream,
                http_status,
                outcome = self.outcome,
                error_class = self.error_class.as_deref().unwrap_or(""),
                error_code = %error_code,
                error_message = %safe_message,
                duration_ms = self.duration_ms,
                ttft_ms,
                prompt_tokens,
                completion_tokens,
                attempts = self.attempt_count,
                "gateway request rejected"
            );
        } else {
            tracing::warn!(
                request_id = %self.request_id,
                trace_id = %self.trace_id,
                entry_protocol = %self.entry_protocol,
                upstream_protocol = %self.protocol,
                model = %self.model,
                upstream_model = %self.upstream_model,
                channel = %self.channel_name,
                stream = self.stream,
                http_status,
                outcome = self.outcome,
                error_class = self.error_class.as_deref().unwrap_or(""),
                error_code = %error_code,
                error_message = %safe_message,
                duration_ms = self.duration_ms,
                ttft_ms,
                prompt_tokens,
                completion_tokens,
                attempts = self.attempt_count,
                "gateway request failed"
            );
        }
    }

    pub(crate) fn into_json(self) -> Value {
        let has_error = self
            .upstream_error
            .as_object()
            .map(|obj| !obj.is_empty())
            .unwrap_or(!self.upstream_error.is_null());
        let error_value = if has_error {
            self.upstream_error.clone()
        } else {
            Value::Null
        };
        let context = json!({
            "alias": self.alias,
            "model": self.model,
            "upstream_model": self.upstream_model,
            "provider_id": self.provider_id,
            "provider_code": self.provider_code,
            "provider_name": self.provider_name,
            "channel_id": self.channel_id,
            "channel_name": self.channel_name,
            "trace_id": self.trace_id,
            "upstream_request_id": self.upstream_request_id,
            "error_class": self.error_class,
            "http_status": self.http_status,
            "upstream_error": self.upstream_error,
            "entry_protocol": self.entry_protocol,
            "protocol": self.protocol
        });
        json!({
            "schema_version": 1,
            "request_id": self.request_id,
            "trace_id": self.trace_id,
            "tenant_id": self.tenant_id,
            "key_id": self.key_id,
            "key_prefix": self.key_prefix,
            "key_name": self.key_name,
            "client_ip": self.client_ip,
            "user_agent": self.user_agent,
            "user_id": self.user_id,
            "alias": self.alias,
            "model": self.model,
            "upstream_model": self.upstream_model,
            "provider_id": self.provider_id,
            "provider_code": self.provider_code,
            "provider_name": self.provider_name,
            "channel_id": self.channel_id,
            "channel_name": self.channel_name,
            "status": self.outcome,
            "outcome": self.outcome,
            "error_class": self.error_class,
            "http_status": self.http_status,
            "upstream_request_id": self.upstream_request_id,
            "upstream_error": self.upstream_error,
            "error": error_value,
            "context": context,
            "requested_at": self.requested_at.to_rfc3339(),
            "completed_at": self.completed_at.to_rfc3339(),
            "stream": self.stream,
            "attempt_count": self.attempt_count,
            "queue_ms": self.queue_ms,
            "ttft_ms": self.ttft_ms,
            "upstream_ttft_ms": self.upstream_ttft_ms,
            "duration_ms": self.duration_ms,
            "upstream_duration_ms": self.upstream_duration_ms,
            "output_tps": self.output_tps,
            "gateway_node": self.gateway_node,
            "inflight_at_start": self.inflight_at_start,
            "perf": self.perf,
            "raw_usage": self.raw_usage,
            "usage": self.usage,
            "request_facts": self.request_facts,
            "response_facts": self.response_facts,
            "charge": self.charge,
            "reserve_amount_micro": self.reserve_amount_micro,
            "reserve_mode": self.reserve_mode,
            "overdraft": self.overdraft,
            "config_revision": self.config_revision,
            "fx_revision": self.fx_revision,
            "snapshot_hash": self.snapshot_hash,
            "entry_protocol": self.entry_protocol,
            "protocol": self.protocol,
            "model_version": self.model_version,
            "version_id": self.version_id
        })
    }
}

pub(crate) fn compute_output_tps(
    stream: bool,
    completion_tokens: i64,
    duration_ms: i64,
    ttft_ms: Option<i64>,
) -> Option<f64> {
    if !stream || completion_tokens <= 0 {
        return None;
    }
    let ttft = ttft_ms?;
    let generation_ms = duration_ms - ttft;
    if generation_ms <= 0 {
        return None;
    }
    let tps = completion_tokens as f64 * 1000.0 / generation_ms as f64;
    Some((tps * 100.0).round() / 100.0)
}
