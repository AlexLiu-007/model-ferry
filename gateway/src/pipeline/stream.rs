//! 流式 SSE 响应任务：逐事件转换/转发、客户端断开取消上游、idle/总时长超时、usage/性能采集、结算与事件。

use super::chat::{compute_and_commit_success, elapsed_ms, observe_charge_flags, since_ms};
use super::guards::{InFlightGuard, ReservationGuard};
use super::telemetry::{
    attach_dropped_fields, build_perf_json, build_response_facts, compute_output_tps,
    usage_token_counts, AttemptRecord, EventFields,
};
use crate::api::error::ApiError;
use crate::billing;
use crate::ledger::{self, LedgerContext, LedgerReservation};
use crate::observability::event::emit_usage_event;
use crate::snapshot::CompiledSnapshot;
use crate::state::{AdmissionPermit, AppState};
use crate::upstream::{
    build_upstream_error_with_params, resolve_usage_for_protocol, SseParser, StreamAggregate,
};
use bytes::Bytes;
use chrono::{DateTime, FixedOffset, Utc};
use futures_util::StreamExt;
use mf_billing::Meta;
use mf_proto::ir::StreamEvent;
use mf_proto::ProtocolError;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;

pub(crate) struct StreamTask {
    pub(crate) state: Arc<AppState>,
    pub(crate) snapshot: Arc<CompiledSnapshot>,
    pub(crate) alias_name: String,
    pub(crate) entry_protocol: String,
    pub(crate) upstream_protocol: String,
    pub(crate) passthrough: bool,
    pub(crate) tools: Vec<mf_proto::ir::Tool>,
    pub(crate) dropped_fields: Vec<String>,
    pub(crate) sale_discount_bp: i32,
    pub(crate) sale_discount_source: String,
    pub(crate) channel_discount_bp: i32,
    pub(crate) meta_base: Meta,
    pub(crate) tenant_id: String,
    pub(crate) key_id: String,
    pub(crate) key_prefix: String,
    pub(crate) key_name: String,
    pub(crate) client_ip: String,
    pub(crate) user_agent: String,
    pub(crate) user_id: Option<String>,
    pub(crate) request_facts: Value,
    pub(crate) prompt_estimate: i64,
    pub(crate) requested_at: DateTime<FixedOffset>,
    pub(crate) request_id: String,
    pub(crate) trace_id: String,
    pub(crate) t0: Instant,
    pub(crate) t2: Instant,
    pub(crate) t3: Instant,
    pub(crate) queue_ms: i64,
    pub(crate) inflight_at_start: i64,
    pub(crate) attempts: Vec<AttemptRecord>,
    pub(crate) attempt_count: usize,
    pub(crate) reserved_micro: i64,
    pub(crate) ledger_reservation: LedgerReservation,
    pub(crate) reserve_mode: String,
    pub(crate) ledger: LedgerContext,
    pub(crate) upstream_request_id: String,
    pub(crate) upstream_status: u16,
    pub(crate) upstream_model: String,
    pub(crate) channel_id: String,
    pub(crate) channel_name: String,
    pub(crate) channel_key_id: String,
    pub(crate) sensitive_query_params: Vec<String>,
    pub(crate) provider_id: Option<String>,
    pub(crate) provider_code: String,
    pub(crate) provider_name: String,
    pub(crate) config_revision: i64,
    pub(crate) fx_revision: i64,
    pub(crate) snapshot_hash: String,
    pub(crate) model_version: String,
    pub(crate) version_id: Option<String>,
    pub(crate) load_test: bool,
    pub(crate) response: reqwest::Response,
    pub(crate) tx: mpsc::Sender<Result<Bytes, std::io::Error>>,
    pub(crate) inflight_guard: InFlightGuard,
    pub(crate) reservation_guard: ReservationGuard,
    pub(crate) admission_permit: AdmissionPermit,
}

/// 协议级流式错误事件 → 事件 `upstream_error`（保留上游 code/type/message 并脱敏）。
fn stream_event_upstream_error(
    status: u16,
    error: &ProtocolError,
    extra_params: &[String],
) -> Value {
    let body = json!({
        "error": {
            "code": error.code,
            "type": error.error_type,
            "message": error.message
        }
    })
    .to_string();
    build_upstream_error_with_params(Some(status), &body, None, extra_params)
}

fn timeout_protocol_error(code: &str, message: &str) -> ProtocolError {
    ProtocolError {
        http_status: 504,
        code: code.to_owned(),
        error_type: "server_error".to_owned(),
        message: message.to_owned(),
        param: None,
    }
}

fn record_gap(last_chunk_at: &mut Option<Instant>, max_chunk_gap_ms: &mut i64, now: Instant) {
    if let Some(previous) = *last_chunk_at {
        let gap = since_ms(previous, now);
        if gap > *max_chunk_gap_ms {
            *max_chunk_gap_ms = gap;
        }
    }
    *last_chunk_at = Some(now);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StreamTimeout {
    Idle,
    MaxDuration,
}

impl StreamTimeout {
    fn error_class(self) -> &'static str {
        match self {
            Self::Idle => "stream_idle_timeout",
            Self::MaxDuration => "stream_max_duration",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Idle => "Upstream stream idle timeout.",
            Self::MaxDuration => "Upstream stream exceeded max duration.",
        }
    }
}

/// 终态分类优先级：超时/上游流错误 > 客户端取消；错误一旦发生，后续客户端断开不能覆盖错误分类。
fn classify_stream_outcome(
    timeout: Option<StreamTimeout>,
    stream_event_error: Option<&ProtocolError>,
    stream_error: Option<&String>,
    client_abort: bool,
) -> (&'static str, Option<String>) {
    if let Some(timeout) = timeout {
        return ("error", Some(timeout.error_class().to_owned()));
    }
    if stream_event_error.is_some() {
        return ("error", Some("upstream_stream_error".to_owned()));
    }
    if stream_error.is_some() {
        return ("error", Some("stream_broken".to_owned()));
    }
    if client_abort {
        return ("canceled", Some("client_canceled".to_owned()));
    }
    ("success", None)
}

impl StreamTask {
    pub(crate) async fn run(mut self) {
        let mut upstream = self.response.bytes_stream();
        let mut parser = SseParser::new();
        let mut aggregate = StreamAggregate::default();
        let mut decoder = mf_proto::upstream::build_decoder(&self.upstream_protocol)
            .expect("validated upstream protocol");
        let mut encoder = if self.passthrough {
            None
        } else {
            Some(
                mf_proto::entry::build_encoder_with_tools(
                    &self.entry_protocol,
                    &self.alias_name,
                    &self.tools,
                )
                .expect("validated entry protocol"),
            )
        };
        let idle_timeout = self.state.config.stream_idle_timeout;
        let max_duration = self.state.config.stream_max_duration;
        let total_deadline = if max_duration.is_zero() {
            None
        } else {
            Some(tokio::time::Instant::now() + max_duration)
        };
        let mut last_activity = tokio::time::Instant::now();

        let mut first_chunk_at: Option<Instant> = None;
        let mut first_forward_at: Option<Instant> = None;
        let mut last_chunk_at: Option<Instant> = None;
        let mut max_chunk_gap_ms: i64 = 0;
        let mut raw_chunks: u64 = 0;
        let mut bytes_in: u64 = 0;
        let mut bytes_out: u64 = 0;
        let mut client_abort = false;
        let mut terminal_forwarded = false;
        let mut stream_error: Option<String> = None;
        let mut stream_event_error: Option<ProtocolError> = None;
        let mut timeout_hit: Option<StreamTimeout> = None;
        let tx_closed = self.tx.clone();

        loop {
            let idle_deadline = if idle_timeout.is_zero() {
                None
            } else {
                Some(last_activity + idle_timeout)
            };
            let next_deadline = match (idle_deadline, total_deadline) {
                (Some(idle), Some(total)) => Some(idle.min(total)),
                (Some(idle), None) => Some(idle),
                (None, Some(total)) => Some(total),
                (None, None) => None,
            };
            tokio::select! {
                _ = tx_closed.closed() => {
                    // 终态事件已成功下发后客户端关闭属于正常结束（如 Codex 收到 response.completed 即断开），
                    // 不能误记为客户端取消。
                    if terminal_forwarded {
                        break;
                    }
                    // 已发生过超时/错误时保持错误分类，不因客户端随后断开改记 canceled。
                    if timeout_hit.is_none() && stream_event_error.is_none() && stream_error.is_none() {
                        client_abort = true;
                    }
                    break;
                }
                _ = async {
                    match next_deadline {
                        Some(deadline) => tokio::time::sleep_until(deadline).await,
                        None => std::future::pending::<()>().await,
                    }
                } => {
                    let selected = match (idle_deadline, total_deadline) {
                        (Some(idle), Some(total)) if idle <= total => StreamTimeout::Idle,
                        (Some(_), Some(_)) => StreamTimeout::MaxDuration,
                        (Some(_), None) => StreamTimeout::Idle,
                        (None, Some(_)) => StreamTimeout::MaxDuration,
                        (None, None) => StreamTimeout::Idle,
                    };
                    timeout_hit = Some(selected);
                    break;
                }
                next = upstream.next() => {
                    match next {
                        None => break,
                        Some(Err(err)) => {
                            stream_error = Some(crate::upstream::redact_text_with_params(
                                &err.to_string(),
                                &self.sensitive_query_params,
                            ));
                            break;
                        }
                        Some(Ok(chunk)) => {
                            let now = Instant::now();
                            last_activity = tokio::time::Instant::now();
                            if first_chunk_at.is_none() {
                                first_chunk_at = Some(now);
                            }
                            bytes_in += chunk.len() as u64;
                            if let Some(encoder) = encoder.as_mut() {
                                // 翻译路径：上游 SSE → IR → 入口协议 SSE，逐事件转换不整包缓冲。
                                let mut rendered: Vec<u8> = Vec::new();
                                let mut error_seen = false;
                                for sse_event in parser.push_chunk(&chunk) {
                                    if serde_json::from_str::<Value>(&sse_event.data).is_ok() {
                                        aggregate.chunk_count += 1;
                                    }
                                    for ir_event in decoder.decode(&sse_event.data) {
                                        if let StreamEvent::Error(error) = &ir_event {
                                            if stream_event_error.is_none() {
                                                stream_event_error = Some(error.clone());
                                            }
                                            error_seen = true;
                                            break;
                                        }
                                        aggregate.ingest_ir_event(&ir_event);
                                        rendered.extend_from_slice(encoder.encode(&ir_event).as_bytes());
                                    }
                                    if error_seen {
                                        break;
                                    }
                                }
                                if !rendered.is_empty() {
                                    let bytes = Bytes::from(rendered);
                                    if self.tx.send(Ok(bytes.clone())).await.is_err() {
                                        if stream_event_error.is_none() {
                                            client_abort = true;
                                        }
                                        break;
                                    }
                                    let forward_now = Instant::now();
                                    record_gap(&mut last_chunk_at, &mut max_chunk_gap_ms, forward_now);
                                    raw_chunks += 1;
                                    bytes_out += bytes.len() as u64;
                                    if first_forward_at.is_none() {
                                        first_forward_at = Some(Instant::now());
                                    }
                                }
                                if error_seen {
                                    break;
                                }
                            } else {
                                // 透传路径：原样转发上游 chunk。
                                if self.tx.send(Ok(chunk.clone())).await.is_err() {
                                    if stream_event_error.is_none() {
                                        client_abort = true;
                                    }
                                    break;
                                }
                                let forward_now = Instant::now();
                                record_gap(&mut last_chunk_at, &mut max_chunk_gap_ms, forward_now);
                                raw_chunks += 1;
                                bytes_out += chunk.len() as u64;
                                if first_forward_at.is_none() {
                                    first_forward_at = Some(Instant::now());
                                }
                                let mut passthrough_error = false;
                                for sse_event in parser.push_chunk(&chunk) {
                                    if serde_json::from_str::<Value>(&sse_event.data).is_ok() {
                                        aggregate.chunk_count += 1;
                                    }
                                    for ir_event in decoder.decode(&sse_event.data) {
                                        match &ir_event {
                                            StreamEvent::MessageStop { .. } => {
                                                terminal_forwarded = true;
                                            }
                                            StreamEvent::Error(error) => {
                                                if stream_event_error.is_none() {
                                                    stream_event_error = Some(error.clone());
                                                }
                                                terminal_forwarded = true;
                                                passthrough_error = true;
                                            }
                                            _ => {}
                                        }
                                        aggregate.ingest_ir_event(&ir_event);
                                    }
                                    if passthrough_error {
                                        break;
                                    }
                                }
                                if passthrough_error {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        // 收尾：正常结束输出终止帧；超时/断流翻译路径输出入口协议错误帧。
        drop(upstream);
        finalize_frames(
            &self.tx,
            &mut parser,
            &mut decoder,
            encoder.as_mut(),
            &mut aggregate,
            &mut raw_chunks,
            &mut bytes_out,
            &mut last_chunk_at,
            &mut max_chunk_gap_ms,
            &mut first_forward_at,
            &mut terminal_forwarded,
            timeout_hit,
            &stream_error,
            &mut stream_event_error,
            client_abort,
        )
        .await;
        drop(self.tx);

        let completed_at = Utc::now().fixed_offset();
        let duration_ms = elapsed_ms(self.t0);
        let ttft_ms = first_forward_at.map(|at| since_ms(self.t0, at));
        let upstream_ttft_ms = first_chunk_at.map(|at| since_ms(self.t2, at));
        let upstream_duration_ms = last_chunk_at
            .map(|at| since_ms(self.t2, at))
            .unwrap_or_else(|| since_ms(self.t2, self.t3));
        let output_text = aggregate.output_text.clone();
        let raw_usage = aggregate.merged_raw_usage();
        let (_, raw_completion, _) = usage_token_counts(&raw_usage);
        let has_output = !output_text.is_empty() || raw_completion > 0 || aggregate.has_tool_use;
        let chunk_count = aggregate.chunk_count.max(raw_chunks);

        let (mut outcome, mut error_class) = classify_stream_outcome(
            timeout_hit,
            stream_event_error.as_ref(),
            stream_error.as_ref(),
            client_abort,
        );
        let mut http_status = self.upstream_status;
        let mut upstream_error: Value = if let Some(timeout) = timeout_hit {
            json!({
                "code": timeout.error_class(),
                "type": "stream_timeout",
                "message": timeout.message(),
                "raw_excerpt": "",
                "http_status": Value::Null
            })
        } else if let Some(error) = &stream_event_error {
            stream_event_upstream_error(self.upstream_status, error, &self.sensitive_query_params)
        } else if let Some(err) = &stream_error {
            build_upstream_error_with_params(
                Some(self.upstream_status),
                "",
                Some(err),
                &self.sensitive_query_params,
            )
        } else if client_abort {
            build_upstream_error_with_params(
                None,
                "",
                Some("client disconnected"),
                &self.sensitive_query_params,
            )
        } else {
            json!({})
        };

        let billable = outcome == "success" || has_output;
        let mut effective_usage = json!({});
        let mut estimated = false;
        let charge_json: Value;
        let mut overdraft = false;

        if billable {
            let (usage, usage_estimated) = resolve_usage_for_protocol(
                &self.upstream_protocol,
                raw_usage.clone(),
                self.prompt_estimate,
                &output_text,
            );
            effective_usage = usage.clone();
            estimated = usage_estimated;
            let mut meta = self.meta_base.clone();
            meta.requested_at = Some(self.requested_at);
            meta.completed_at = Some(completed_at);
            meta.estimated = estimated;
            meta.error_class = error_class.clone();
            meta.http_status = Some(self.upstream_status);
            meta.upstream_error = upstream_error.clone();
            let response_facts = build_response_facts(
                aggregate.finish_reason.as_deref(),
                estimated,
                &output_text,
                &usage,
            );
            let alias = self
                .snapshot
                .aliases
                .get(&self.alias_name.to_ascii_lowercase());
            let charge_result = match alias {
                Some(alias) => compute_and_commit_success(
                    alias,
                    &self.snapshot,
                    self.sale_discount_bp,
                    &self.sale_discount_source,
                    self.channel_discount_bp,
                    &self.upstream_protocol,
                    usage.clone(),
                    self.request_facts.clone(),
                    response_facts,
                    meta,
                    self.requested_at,
                ),
                None => Err(ApiError::internal("Model alias missing from snapshot.")),
            };
            match charge_result {
                Ok(charge) => {
                    let actual = charge
                        .get("charge_cny_micro")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    charge_json = charge;
                    match ledger::commit(
                        &self.state.redis,
                        self.state.db.as_ref(),
                        &self.ledger,
                        &self.tenant_id,
                        &self.request_id,
                        &self.ledger_reservation,
                        actual,
                    )
                    .await
                    {
                        Ok(result) => {
                            overdraft = result.overdraft;
                            self.reservation_guard.disarm();
                            observe_charge_flags(
                                &self.state.metrics,
                                &self.alias_name,
                                &self.upstream_protocol,
                                &charge_json,
                                overdraft,
                            );
                        }
                        Err(err) => {
                            tracing::error!(error = %err, request_id = %self.request_id, "stream ledger commit failed");
                            if self.ledger.strict {
                                if let Err(refund_err) = ledger::refund(
                                    &self.state.redis,
                                    self.state.db.as_ref(),
                                    &self.ledger,
                                    &self.tenant_id,
                                    &self.request_id,
                                    &self.ledger_reservation,
                                )
                                .await
                                {
                                    tracing::warn!(error = %refund_err, request_id = %self.request_id, "stream ledger refund after commit failure failed");
                                }
                                if outcome != "error" {
                                    outcome = "error";
                                    error_class = Some("billing_unavailable".to_owned());
                                    http_status = 503;
                                    upstream_error = json!({
                                        "code": "billing_unavailable",
                                        "type": "billing_error",
                                        "message": "Billing ledger commit failed.",
                                        "http_status": 503
                                    });
                                }
                            }
                            self.reservation_guard.disarm();
                        }
                    }
                }
                Err(err) => {
                    tracing::error!(error = %err, request_id = %self.request_id, "stream pricing failed");
                    if self.ledger.strict {
                        if let Err(refund_err) = ledger::refund(
                            &self.state.redis,
                            self.state.db.as_ref(),
                            &self.ledger,
                            &self.tenant_id,
                            &self.request_id,
                            &self.ledger_reservation,
                        )
                        .await
                        {
                            tracing::warn!(error = %refund_err, request_id = %self.request_id, "stream ledger refund after pricing failure failed");
                        }
                    }
                    self.reservation_guard.disarm();
                    if outcome != "error" {
                        outcome = "error";
                        error_class = Some("pricing_failed".to_owned());
                    }
                    http_status = 503;
                    upstream_error = json!({
                        "code": "pricing_failed",
                        "type": "billing_error",
                        "message": "Failed to price the request.",
                        "http_status": 503
                    });
                    charge_json = zero_charge_for(&self.snapshot, &self.alias_name);
                    estimated = false;
                }
            }
        } else {
            if self.ledger.strict {
                if let Err(err) = ledger::refund(
                    &self.state.redis,
                    self.state.db.as_ref(),
                    &self.ledger,
                    &self.tenant_id,
                    &self.request_id,
                    &self.ledger_reservation,
                )
                .await
                {
                    tracing::warn!(error = %err, request_id = %self.request_id, "stream ledger refund failed");
                }
            }
            self.reservation_guard.disarm();
            charge_json = zero_charge_for(&self.snapshot, &self.alias_name);
        }

        // 渠道/Key 冷却：流式成功重置，流式错误记为失败（客户端取消不计）。
        let cooldown_channel = format!("channel:{}", self.channel_id);
        let cooldown_key = format!("key:{}", self.channel_key_id);
        if outcome == "success" {
            self.state.cooldown.record_success(&cooldown_channel);
            self.state.cooldown.record_success(&cooldown_key);
        } else if outcome == "error" {
            self.state
                .cooldown
                .record_failure(&cooldown_channel, Instant::now(), None);
            self.state
                .cooldown
                .record_failure(&cooldown_key, Instant::now(), None);
        }

        let (prompt_tokens, completion_tokens, _) = usage_token_counts(&effective_usage);
        let output_tps = if outcome == "success" || has_output {
            compute_output_tps(true, completion_tokens, duration_ms, ttft_ms)
        } else {
            None
        };
        let response_facts = build_response_facts(
            aggregate.finish_reason.as_deref(),
            estimated,
            &output_text,
            &effective_usage,
        );

        // 追加最终 attempt 记录
        let final_attempt_status = if outcome == "success" {
            "success"
        } else {
            "error"
        };
        self.attempts.push(AttemptRecord {
            attempt_index: self.attempt_count.max(1),
            channel_id: self.channel_id.clone(),
            channel_name: self.channel_name.clone(),
            upstream_model: self.upstream_model.clone(),
            status: final_attempt_status.to_owned(),
            error_class: error_class.clone(),
            http_status: Some(self.upstream_status),
            error_message: if error_class.is_some() {
                upstream_error
                    .get("message")
                    .and_then(Value::as_str)
                    .map(|m| crate::upstream::truncate_utf8(m, 512))
            } else {
                None
            },
            ttft_ms,
            upstream_ttft_ms,
            duration_ms: upstream_duration_ms,
            queue_ms: self.queue_ms,
            perf: json!({}),
        });
        let mut perf = build_perf_json(
            chunk_count,
            max_chunk_gap_ms,
            first_forward_at.map(|at| since_ms(self.t0, at)),
            &self.attempts,
            bytes_in,
            bytes_out,
            client_abort,
            estimated,
            self.load_test,
        );
        attach_dropped_fields(&mut perf, &self.dropped_fields);

        let event = EventFields {
            request_id: self.request_id.clone(),
            trace_id: self.trace_id.clone(),
            tenant_id: self.tenant_id.clone(),
            key_id: self.key_id.clone(),
            key_prefix: self.key_prefix.clone(),
            key_name: self.key_name.clone(),
            client_ip: self.client_ip.clone(),
            user_agent: self.user_agent.clone(),
            user_id: self.user_id.clone(),
            alias: self.alias_name.clone(),
            model: self.alias_name.clone(),
            upstream_model: self.upstream_model.clone(),
            provider_id: self.provider_id.clone(),
            provider_code: self.provider_code.clone(),
            provider_name: self.provider_name.clone(),
            channel_id: Some(self.channel_id.clone()),
            channel_name: self.channel_name.clone(),
            outcome,
            error_class: error_class.clone(),
            http_status: Some(http_status),
            upstream_request_id: self.upstream_request_id.clone(),
            upstream_error: upstream_error.clone(),
            requested_at: self.requested_at,
            completed_at,
            stream: true,
            attempt_count: self.attempt_count.max(1) as i64,
            queue_ms: self.queue_ms,
            ttft_ms,
            upstream_ttft_ms,
            duration_ms,
            upstream_duration_ms,
            output_tps,
            gateway_node: self.state.config.node_id.clone(),
            inflight_at_start: self.inflight_at_start,
            perf,
            raw_usage,
            usage: effective_usage.clone(),
            request_facts: self.request_facts.clone(),
            response_facts,
            charge: charge_json,
            reserve_amount_micro: self.reserved_micro,
            reserve_mode: self.reserve_mode.clone(),
            overdraft,
            config_revision: self.config_revision,
            fx_revision: self.fx_revision,
            snapshot_hash: self.snapshot_hash.clone(),
            entry_protocol: self.entry_protocol.clone(),
            protocol: self.upstream_protocol.clone(),
            model_version: self.model_version.clone(),
            version_id: self.version_id.clone(),
        };
        event.log_completion();
        emit_usage_event(&self.state, &self.request_id, &event.into_json()).await;

        self.state
            .metrics
            .record_request(outcome, &self.alias_name, error_class.as_deref());
        self.state.metrics.record_tokens("input", prompt_tokens);
        self.state
            .metrics
            .record_tokens("output", completion_tokens);
        self.state.metrics.observe_timing(
            ttft_ms.map(|v| v.max(0) as u64),
            upstream_ttft_ms.map(|v| v.max(0) as u64),
            duration_ms.max(0) as u64,
        );
        drop(self.admission_permit);
        drop(self.inflight_guard);
    }
}

/// 收尾帧：正常结束输出 decoder finish + encoder finish；超时/断流翻译路径输出入口协议错误帧。
#[allow(clippy::too_many_arguments)]
async fn finalize_frames(
    tx: &mpsc::Sender<Result<Bytes, std::io::Error>>,
    parser: &mut SseParser,
    decoder: &mut Box<dyn mf_proto::upstream::StreamDecoder>,
    mut encoder: Option<&mut Box<dyn mf_proto::entry::SseEncoder>>,
    aggregate: &mut StreamAggregate,
    raw_chunks: &mut u64,
    bytes_out: &mut u64,
    last_chunk_at: &mut Option<Instant>,
    max_chunk_gap_ms: &mut i64,
    first_forward_at: &mut Option<Instant>,
    terminal_forwarded: &mut bool,
    timeout_hit: Option<StreamTimeout>,
    stream_error: &Option<String>,
    stream_event_error: &mut Option<ProtocolError>,
    client_abort: bool,
) {
    if client_abort {
        return;
    }
    let error_frame: Option<ProtocolError> = if let Some(timeout) = timeout_hit {
        Some(timeout_protocol_error(
            timeout.error_class(),
            timeout.message(),
        ))
    } else if let Some(error) = stream_event_error {
        Some(error.clone())
    } else if stream_error.is_some() {
        Some(timeout_protocol_error(
            "stream_broken",
            "Upstream stream ended unexpectedly.",
        ))
    } else {
        None
    };
    if let Some(error) = error_frame {
        // 翻译路径：输出入口协议错误帧；passthrough 交由上游原帧/直接结束。
        if let Some(encoder) = encoder.as_deref_mut() {
            let mut rendered = String::new();
            rendered.push_str(&encoder.encode(&StreamEvent::Error(error)));
            rendered.push_str(&encoder.finish());
            if !rendered.is_empty() {
                let bytes = Bytes::from(rendered);
                if tx.send(Ok(bytes.clone())).await.is_ok() {
                    let forward_now = Instant::now();
                    record_gap(last_chunk_at, max_chunk_gap_ms, forward_now);
                    *raw_chunks += 1;
                    *bytes_out += bytes.len() as u64;
                    if first_forward_at.is_none() {
                        *first_forward_at = Some(Instant::now());
                    }
                    *terminal_forwarded = true;
                }
            }
        }
        return;
    }
    let mut final_events = Vec::new();
    for sse_event in parser.finish() {
        if serde_json::from_str::<Value>(&sse_event.data).is_ok() {
            aggregate.chunk_count += 1;
        }
        final_events.extend(decoder.decode(&sse_event.data));
    }
    final_events.extend(decoder.finish());
    if let Some(encoder) = encoder.as_deref_mut() {
        let mut rendered = String::new();
        for ir_event in &final_events {
            if let StreamEvent::Error(error) = ir_event {
                if stream_event_error.is_none() {
                    *stream_event_error = Some(error.clone());
                }
            }
            if matches!(ir_event, StreamEvent::MessageStop { .. }) {
                *terminal_forwarded = true;
            }
            aggregate.ingest_ir_event(ir_event);
            rendered.push_str(&encoder.encode(ir_event));
        }
        rendered.push_str(&encoder.finish());
        if !rendered.is_empty() {
            let bytes = Bytes::from(rendered);
            if tx.send(Ok(bytes.clone())).await.is_ok() {
                let forward_now = Instant::now();
                record_gap(last_chunk_at, max_chunk_gap_ms, forward_now);
                *raw_chunks += 1;
                *bytes_out += bytes.len() as u64;
                if first_forward_at.is_none() {
                    *first_forward_at = Some(Instant::now());
                }
                *terminal_forwarded = true;
            }
        }
    } else {
        for ir_event in &final_events {
            if let StreamEvent::Error(error) = ir_event {
                if stream_event_error.is_none() {
                    *stream_event_error = Some(error.clone());
                }
            }
            if matches!(ir_event, StreamEvent::MessageStop { .. }) {
                *terminal_forwarded = true;
            }
            aggregate.ingest_ir_event(ir_event);
        }
    }
}

fn zero_charge_for(snapshot: &CompiledSnapshot, alias_name: &str) -> Value {
    snapshot
        .aliases
        .get(&alias_name.to_ascii_lowercase())
        .map(|alias| billing::zero_charge_json(alias, snapshot, false))
        .unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_outcome_priority_error_over_cancel() {
        assert_eq!(
            classify_stream_outcome(None, None, None, false),
            ("success", None)
        );
        assert_eq!(
            classify_stream_outcome(None, None, None, true),
            ("canceled", Some("client_canceled".to_owned()))
        );
        let error = ProtocolError::new(502, "overloaded", "server_error", "busy");
        assert_eq!(
            classify_stream_outcome(None, Some(&error), None, true),
            ("error", Some("upstream_stream_error".to_owned()))
        );
        let broken = "connection reset".to_owned();
        assert_eq!(
            classify_stream_outcome(None, Some(&error), Some(&broken), true),
            ("error", Some("upstream_stream_error".to_owned()))
        );
        assert_eq!(
            classify_stream_outcome(Some(StreamTimeout::Idle), Some(&error), None, true),
            ("error", Some("stream_idle_timeout".to_owned()))
        );
        assert_eq!(
            classify_stream_outcome(Some(StreamTimeout::MaxDuration), None, None, true),
            ("error", Some("stream_max_duration".to_owned()))
        );
    }
}
