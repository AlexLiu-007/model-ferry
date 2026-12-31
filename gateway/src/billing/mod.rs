//! 定价集成：用 `mf_billing::price` 计算预留额与结算 Charge（请求级 pin 快照）。

use crate::api::error::ApiError;
use crate::snapshot::{CompiledAlias, CompiledSnapshot};
use chrono::{DateTime, FixedOffset};
use mf_billing::{price, Charge, Meta, PriceError, PriceInput, UsageDoc};
use serde_json::{json, Value};

pub const DEFAULT_SALE_DISCOUNT_BP: i32 = 10_000;
pub const DEFAULT_CHANNEL_COST_BP: i32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaleDiscount {
    pub bp: i32,
    pub source: &'static str,
}

/// 单一售价折扣解析：租户折扣 > 模型折扣 > 1×；命中一个后立即停止，绝不叠乘。
pub fn resolve_sale_discount(
    snapshot: &CompiledSnapshot,
    tenant_id: &str,
    alias: &CompiledAlias,
    channel_id: Option<&str>,
    channel_key_id: Option<&str>,
) -> SaleDiscount {
    if let Some(rules) = snapshot.tenant_discounts.get(tenant_id) {
        let mut best: Option<(u8, &str, i32)> = None;
        for rule in rules {
            if rule.alias_id != alias.alias_id {
                continue;
            }
            if rule.channel_key_id.is_some() && rule.channel_id.is_none() {
                continue;
            }
            let specificity = match (rule.channel_id.as_deref(), rule.channel_key_id.as_deref()) {
                (Some(rule_channel), Some(rule_key)) => {
                    if channel_id == Some(rule_channel) && channel_key_id == Some(rule_key) {
                        3
                    } else {
                        continue;
                    }
                }
                (Some(rule_channel), None) => {
                    if channel_id == Some(rule_channel) {
                        2
                    } else {
                        continue;
                    }
                }
                (None, None) => 1,
                (None, Some(_)) => continue,
            };
            let replace = match best {
                None => true,
                Some((score, id, _)) => {
                    specificity > score || (specificity == score && rule.id.as_str() < id)
                }
            };
            if replace {
                best = Some((specificity, rule.id.as_str(), rule.discount_bp));
            }
        }
        if let Some((_, _, bp)) = best {
            return SaleDiscount {
                bp,
                source: "tenant_discount",
            };
        }
    }
    if alias.discount_bp != DEFAULT_SALE_DISCOUNT_BP && (1..=100_000).contains(&alias.discount_bp) {
        return SaleDiscount {
            bp: alias.discount_bp,
            source: "model_discount",
        };
    }
    SaleDiscount {
        bp: DEFAULT_SALE_DISCOUNT_BP,
        source: "none",
    }
}

/// 预留估算取所有可能命中的唯一售价折扣中的最大倍率，避免预留不足；不改变最终结算。
pub fn reserve_sale_discount_bp(
    snapshot: &CompiledSnapshot,
    tenant_id: &str,
    alias: &CompiledAlias,
) -> i32 {
    let mut bp = if alias.discount_bp != DEFAULT_SALE_DISCOUNT_BP
        && (1..=100_000).contains(&alias.discount_bp)
    {
        alias.discount_bp
    } else {
        DEFAULT_SALE_DISCOUNT_BP
    };
    if let Some(rules) = snapshot.tenant_discounts.get(tenant_id) {
        for rule in rules {
            if rule.alias_id == alias.alias_id && (1..=100_000).contains(&rule.discount_bp) {
                bp = bp.max(rule.discount_bp);
            }
        }
    }
    bp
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
        "promptTokenCount": prompt_tokens,
        "candidatesTokenCount": max_tokens,
        "totalTokenCount": prompt_tokens + max_tokens,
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
        channel_discount_bp: DEFAULT_CHANNEL_COST_BP,
        sale_discount_source: "none",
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
    sale_discount_bp: i32,
    sale_discount_source: &str,
    channel_cost_discount_bp: i32,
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
        group_bp: sale_discount_bp,
        channel_discount_bp: channel_cost_discount_bp,
        sale_discount_source,
        requested_at,
        holidays: &snapshot.holidays,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{compile_snapshot, SnapshotPayload};
    use serde_json::json;

    fn snapshot_with_discounts() -> CompiledSnapshot {
        let payload: SnapshotPayload = serde_json::from_value(json!({
            "schema_version": 1,
            "aliases": [{
                "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                "name": "discount-model",
                "status": "active",
                "discount_bp": 7000,
                "currency": "CNY",
                "tier_scheme": {"levels": []},
                "schedule": {},
                "items": [{
                    "item_code": "text_input",
                    "unit": "token",
                    "category": "input",
                    "per_units": 1000000,
                    "prices": {"default": 2000000},
                    "cost_prices": {"default": 1000000},
                    "cost_mode": "computed",
                    "status": "active",
                    "mapping": {
                        "terms": [{"path": ["usage", "prompt_tokens"], "sign": 1}],
                        "scale_num": 1,
                        "scale_den": 1,
                        "clamp_min": 0,
                        "always_missing": false
                    }
                }],
                "routes": [{
                    "route_target_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                    "version_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                    "upstream_model": "discount-model",
                    "protocols": ["openai_chat"],
                    "priority": 10,
                    "weight": 1
                }],
                "mappings_by_protocol": {"openai_chat": {}}
            }],
            "channels": [{
                "id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                "name": "discount-channel",
                "base_url": "https://api.example.com/v1",
                "cost_discount_bp": 5000,
                "status": "active"
            }],
            "channel_keys": [{
                "id": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee",
                "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                "label": "primary",
                "secret_ciphertext": "v1:test",
                "status": "active",
                "weight": 1
            }],
            "tenants": [{
                "id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
                "status": "active"
            }],
            "tenant_discounts": [
                {
                    "id": "22222222-2222-2222-2222-222222222222",
                    "tenant_id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
                    "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                    "discount_bp": 9500
                },
                {
                    "id": "33333333-3333-3333-3333-333333333333",
                    "tenant_id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
                    "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                    "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                    "discount_bp": 9000
                },
                {
                    "id": "44444444-4444-4444-4444-444444444444",
                    "tenant_id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
                    "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                    "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                    "channel_key_id": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee",
                    "discount_bp": 8500
                }
            ]
        }))
        .expect("snapshot payload");
        compile_snapshot(&payload).expect("snapshot compiles")
    }

    #[test]
    fn sale_discount_uses_single_most_specific_rule_without_stacking() {
        let mut snapshot = snapshot_with_discounts();
        let alias = snapshot
            .aliases
            .get("discount-model")
            .cloned()
            .expect("alias");
        let tenant_id = "ffffffff-ffff-ffff-ffff-ffffffffffff";
        let channel_id = "dddddddd-dddd-dddd-dddd-dddddddddddd";
        let key_id = "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee";

        let exact =
            resolve_sale_discount(&snapshot, tenant_id, &alias, Some(channel_id), Some(key_id));
        assert_eq!(exact.bp, 8500);
        assert_eq!(exact.source, "tenant_discount");

        let channel_only = resolve_sale_discount(
            &snapshot,
            tenant_id,
            &alias,
            Some(channel_id),
            Some("other"),
        );
        assert_eq!(channel_only.bp, 9000);

        let generic = resolve_sale_discount(&snapshot, tenant_id, &alias, Some("other"), None);
        assert_eq!(generic.bp, 9500);

        snapshot.tenant_discounts.clear();
        let model =
            resolve_sale_discount(&snapshot, tenant_id, &alias, Some(channel_id), Some(key_id));
        assert_eq!(model.bp, 7000);
        assert_eq!(model.source, "model_discount");

        let mut plain = snapshot.clone();
        if let Some(alias) = plain.aliases.get_mut("discount-model") {
            alias.discount_bp = 10_000;
        }
        let plain_alias = plain.aliases.get("discount-model").cloned().expect("alias");
        let none = resolve_sale_discount(
            &plain,
            tenant_id,
            &plain_alias,
            Some(channel_id),
            Some(key_id),
        );
        assert_eq!(none.bp, 10_000);
        assert_eq!(none.source, "none");
    }

    #[test]
    fn channel_scoped_tenant_discount_builds_route_binding() {
        use crate::routing::{select_channel_key_with_binding, tenant_route_binding};
        use rand::rngs::StdRng;
        use rand::SeedableRng;

        let mut snapshot = snapshot_with_discounts();
        let tenant_id = "ffffffff-ffff-ffff-ffff-ffffffffffff";
        if let Some(rules) = snapshot.tenant_discounts.get_mut(tenant_id) {
            rules.retain(|rule| rule.channel_key_id.is_some());
        }
        let alias = snapshot.aliases.get("discount-model").expect("alias");
        let binding = tenant_route_binding(&snapshot, tenant_id, &alias.alias_id);
        assert!(binding.is_restricted());
        assert!(binding.allows_channel("dddddddd-dddd-dddd-dddd-dddddddddddd"));
        assert!(!binding.allows_channel("other-channel"));
        let keys = binding
            .channel_key_ids("dddddddd-dddd-dddd-dddd-dddddddddddd")
            .expect("key restriction");
        assert!(keys.contains("eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee"));
        let channel = snapshot
            .channels
            .get("dddddddd-dddd-dddd-dddd-dddddddddddd")
            .expect("channel");
        let mut rng = StdRng::seed_from_u64(1);
        let key = select_channel_key_with_binding(
            channel,
            Some(keys),
            DateTime::parse_from_rfc3339("2026-12-28T10:00:00+08:00").unwrap(),
            &mut rng,
        )
        .expect("bound key selected");
        assert_eq!(key.id, "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee");

        let unrestricted = tenant_route_binding(&snapshot, "no-rules-tenant", &alias.alias_id);
        assert!(!unrestricted.is_restricted());
    }

    #[test]
    fn gemini_usage_metadata_prices_through_gemini_protocol_book() {
        let payload: SnapshotPayload = serde_json::from_value(json!({
            "schema_version": 1,
            "aliases": [{
                "alias_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                "name": "gemini-model",
                "status": "active",
                "discount_bp": 10000,
                "currency": "CNY",
                "tier_scheme": {"levels": []},
                "schedule": {},
                "items": [
                    {
                        "item_code": "text_input", "unit": "token", "category": "input",
                        "per_units": 1000000, "prices": {"default": 1500000},
                        "cost_prices": {"default": 0}, "cost_mode": "computed",
                        "status": "active", "mapping": {}
                    },
                    {
                        "item_code": "text_output", "unit": "token", "category": "output",
                        "per_units": 1000000, "prices": {"default": 9000000},
                        "cost_prices": {"default": 0}, "cost_mode": "computed",
                        "status": "active", "mapping": {}
                    }
                ],
                "routes": [{
                    "route_target_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                    "version_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                    "upstream_model": "gemini-3-flash-preview",
                    "protocols": ["gemini_generate_content"],
                    "priority": 10,
                    "weight": 1
                }],
                "mappings_by_protocol": {
                    "openai_chat": {},
                    "gemini_generate_content": {
                        "text_input": {"sources": [
                            {"paths": ["usage.promptTokenCount"], "sign": 1},
                            {"paths": ["usage.cachedContentTokenCount"], "sign": -1, "optional": true}
                        ]},
                        "text_output": {"sources": [
                            {"paths": ["usage.candidatesTokenCount"], "sign": 1},
                            {"paths": ["usage.thoughtsTokenCount"], "sign": 1, "optional": true}
                        ]}
                    }
                }
            }],
            "channels": [{
                "id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                "name": "gemini-channel",
                "base_url": "https://generativelanguage.googleapis.com",
                "cost_discount_bp": 10000,
                "status": "active"
            }],
            "channel_keys": [{
                "id": "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee",
                "channel_id": "dddddddd-dddd-dddd-dddd-dddddddddddd",
                "label": "primary",
                "secret_ciphertext": "v1:test",
                "status": "active",
                "weight": 1
            }],
            "tenants": [{
                "id": "ffffffff-ffff-ffff-ffff-ffffffffffff",
                "status": "active"
            }]
        }))
        .expect("snapshot payload");
        let snapshot = compile_snapshot(&payload).expect("compile");
        let alias = snapshot.aliases.get("gemini-model").expect("alias");
        let usage = json!({
            "trafficType": "ON_DEMAND",
            "promptTokenCount": 7524,
            "candidatesTokenCount": 679,
            "thoughtsTokenCount": 556,
            "totalTokenCount": 8759,
            "promptTokensDetails": [{"modality": "TEXT", "tokenCount": 7524}],
            "candidatesTokensDetails": [{"modality": "TEXT", "tokenCount": 679}]
        });
        let charge = compute_charge(
            alias,
            &snapshot,
            10000,
            "none",
            10000,
            "gemini_generate_content",
            usage,
            json!({}),
            json!({}),
            Meta::default(),
            DateTime::parse_from_rfc3339("2026-12-31T10:00:00+08:00").unwrap(),
        )
        .expect("charge");
        assert_eq!(charge.total_pricing_micro, 22401);
        assert_eq!(charge.charge_cny_micro, 22401);
    }

    #[test]
    fn reserve_sale_discount_is_conservative_and_channel_discount_is_cost_only() {
        let snapshot = snapshot_with_discounts();
        let alias = snapshot
            .aliases
            .get("discount-model")
            .cloned()
            .expect("alias");
        let tenant_id = "ffffffff-ffff-ffff-ffff-ffffffffffff";
        let reserve_bp = reserve_sale_discount_bp(&snapshot, tenant_id, &alias);
        assert_eq!(reserve_bp, 9500);
        let channel = snapshot
            .channels
            .get("dddddddd-dddd-dddd-dddd-dddddddddddd")
            .expect("channel");
        assert_eq!(channel.cost_discount_bp, 5000);
        assert_eq!(channel.keys[0].label, "primary");
    }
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
