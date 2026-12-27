//! 定价集成：用 `mf_billing::price` 计算预留额与结算 Charge（请求级 pin 快照）。

use crate::api::error::ApiError;
use crate::snapshot::{CompiledAlias, CompiledSnapshot, TenantCfg};
use chrono::{DateTime, FixedOffset};
use mf_billing::{price, Charge, Meta, PriceError, PriceInput, UsageDoc};
use serde_json::{json, Value};

pub const DEFAULT_GROUP_BP: i32 = 10_000;

pub fn group_bp_for_tenant(snapshot: &CompiledSnapshot, tenant: &TenantCfg) -> i32 {
    tenant
        .group_id
        .as_ref()
        .and_then(|group_id| snapshot.groups.get(group_id))
        .copied()
        .filter(|bp| (1..=100_000).contains(bp))
        .map(|bp| bp as i32)
        .unwrap_or(DEFAULT_GROUP_BP)
}

pub fn base_meta(
    request_id: &str,
    alias: &CompiledAlias,
    trace_id: &str,
    requested_at: DateTime<FixedOffset>,
) -> Meta {
    Meta {
        request_id: request_id.to_owned(),
        alias: alias.name.clone(),
        model: alias.name.clone(),
        trace_id: trace_id.to_owned(),
        requested_at: Some(requested_at),
        ..Meta::default()
    }
}

/// 构造预留估算合成 UsageDoc 并定价得到 R（micro-CNY）。
#[allow(clippy::too_many_arguments)]
pub fn compute_reserve_micro(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    group_bp: i32,
    upstream_protocol: &str,
    prompt_tokens: i64,
    max_tokens: i64,
    meta: &Meta,
    requested_at: DateTime<FixedOffset>,
) -> Result<i64, ApiError> {
    let mut meta = meta.clone();
    meta.estimated = true;
    let usage = json!({
        "prompt_tokens": prompt_tokens,
        "completion_tokens": max_tokens,
        "total_tokens": prompt_tokens + max_tokens,
        "input_tokens": prompt_tokens,
        "output_tokens": max_tokens,
        "prompt_tokens_details": {},
        "completion_tokens_details": {}
    });
    let doc = UsageDoc {
        usage,
        request: json!({}),
        response: json!({}),
        meta,
    };
    let charge = price(&PriceInput {
        doc: &doc,
        book: alias.book_for_protocol(upstream_protocol),
        fx: &snapshot.fx,
        group_bp,
        requested_at,
        holidays: &snapshot.holidays,
    })
    .map_err(|err| {
        tracing::error!(error = %err, alias = %alias.name, protocol = upstream_protocol, "reserve pricing failed");
        ApiError::internal("Failed to price the request.")
    })?;
    Ok(charge.charge_cny_micro.max(0))
}

#[allow(clippy::too_many_arguments)]
pub fn compute_charge(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    group_bp: i32,
    upstream_protocol: &str,
    usage: Value,
    request_facts: Value,
    response_facts: Value,
    meta: Meta,
    requested_at: DateTime<FixedOffset>,
) -> Result<Charge, PriceError> {
    let doc = UsageDoc {
        usage,
        request: request_facts,
        response: response_facts,
        meta,
    };
    price(&PriceInput {
        doc: &doc,
        book: alias.book_for_protocol(upstream_protocol),
        fx: &snapshot.fx,
        group_bp,
        requested_at,
        holidays: &snapshot.holidays,
    })
}

/// 不计费（error/canceled 无输出）时的零金额 Charge 形状（与 `mf_billing::Charge` 字段一致）。
pub fn zero_charge_json(
    alias: &CompiledAlias,
    snapshot: &CompiledSnapshot,
    estimated: bool,
) -> Value {
    json!({
        "alias_name": alias.name,
        "pricing_currency": alias.currency,
        "lines": [],
        "total_pricing_micro": 0,
        "total_market_cny_micro": 0,
        "charge_cny_micro": 0,
        "fx_cost_cny_micro": 0,
        "cost_cny_micro": 0,
        "margin_cny_micro": 0,
        "fx": {
            "market_rate": "1.0000000000",
            "effective_rate": "1.0000000000",
            "markup_bp": 0,
            "rate_id": null,
            "source": "",
            "fetched_at": null
        },
        "flags": {"estimated": estimated, "incomplete": true, "mapping_miss": false},
        "level_key": "default",
        "schedule_rule_key": null,
        "mapping_misses": [],
        "warnings": ["not_billed"],
        "config_revision": snapshot.config_revision,
        "fx_revision": snapshot.fx_revision
    })
}
