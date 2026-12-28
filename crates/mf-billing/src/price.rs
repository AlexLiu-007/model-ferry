//! 定价引擎主流程：取值 → 维度 → 档位 → 时段 → 行金额（i128 有理数）→ 行级 FX → 汇总。

use crate::dimension::{resolve_dimensions, DimensionItem};
use crate::fx::{convert_cost_line, convert_sale_line, resolve_rate, round_to_i64};
use crate::mapping::eval_rational;
use crate::model::{
    Charge, ChargeFlags, ChargeLine, FxSnapshot, FxSummary, GatewayContext, HolidaySet, PriceError,
    UsageDoc, BP_SCALE, MAX_GROUP_BP, MAX_MULTIPLIER_BP, MAX_PER_UNITS, MAX_PRICE_MICRO,
    MAX_QTY_MICRO, MICRO_SCALE,
};
use crate::rational::Rational;
use crate::schedule::match_schedule;
use crate::snapshot::{CompiledItem, CompiledPriceBook, CostMode};
use crate::tier::select_level;
use chrono::{DateTime, FixedOffset};

pub struct PriceInput<'a> {
    pub doc: &'a UsageDoc,
    pub book: &'a CompiledPriceBook,
    pub fx: &'a FxSnapshot,
    /// 最终生效的售价折扣万分比（同一请求只命中一个折扣规则，非叠乘）。
    pub group_bp: i32,
    /// 渠道采购成本折扣万分比（仅作用于成本，不影响售价）。
    pub channel_discount_bp: i32,
    /// 售价折扣来源快照：tenant_discount / tenant_group / model_discount / none。
    pub sale_discount_source: &'a str,
    pub requested_at: DateTime<FixedOffset>,
    pub holidays: &'a HolidaySet,
}

fn compute_line_exact(
    qty_micro: i64,
    price_micro: i64,
    multiplier_bp: i64,
    group_bp: i64,
    per_units: i64,
) -> Result<Rational, PriceError> {
    if !(0..=MAX_QTY_MICRO).contains(&qty_micro)
        || !(0..=MAX_PRICE_MICRO).contains(&price_micro)
        || !(0..=MAX_MULTIPLIER_BP as i64).contains(&multiplier_bp)
        || !(1..=MAX_GROUP_BP as i64).contains(&group_bp)
        || !(1..=MAX_PER_UNITS).contains(&per_units)
    {
        return Err(PriceError::InvalidRequest(
            "line inputs out of range".to_owned(),
        ));
    }
    let value = Rational::from_int(qty_micro as i128)
        .mul(Rational::from_int(price_micro as i128))?
        .mul(Rational::from_int(multiplier_bp as i128))?
        .mul(Rational::from_int(group_bp as i128))?
        .div(Rational::from_int(MICRO_SCALE as i128))?
        .div(Rational::from_int(per_units as i128))?
        .div(Rational::from_int(BP_SCALE as i128))?
        .div(Rational::from_int(BP_SCALE as i128))?;
    Ok(value)
}

fn lookup_price(
    map: &std::collections::BTreeMap<String, i64>,
    level_key: &str,
    item_code: &str,
    field: &str,
) -> Result<i64, PriceError> {
    map.get(level_key)
        .or_else(|| map.get("default"))
        .copied()
        .ok_or_else(|| {
            PriceError::InvalidBook(format!(
                "{item_code}.{field} missing price for level {level_key} and default"
            ))
        })
}

fn checked_sum(total: i64, value: i64) -> Result<i64, PriceError> {
    total.checked_add(value).ok_or(PriceError::Overflow)
}

fn evaluate_cost(
    item: &CompiledItem,
    qty_micro: i64,
    cost_multiplier_bp: i64,
    channel_discount_bp: i64,
    level_key: &str,
    doc: &UsageDoc,
    fx: &FxSnapshot,
    pricing_currency: &str,
) -> Result<(i64, crate::model::Rate, i64, bool), PriceError> {
    match item.cost_mode {
        CostMode::Computed => {
            let cost_price =
                lookup_price(&item.cost_prices, level_key, &item.item_code, "cost_prices")?;
            let cost_exact = compute_line_exact(
                qty_micro,
                cost_price,
                cost_multiplier_bp,
                channel_discount_bp,
                item.per_units,
            )?;
            let cost_amount_pricing_micro = round_to_i64(cost_exact)?;
            let conversion = convert_cost_line(cost_exact, pricing_currency, fx)?;
            Ok((
                cost_amount_pricing_micro,
                conversion.cost_fx_rate,
                conversion.cost_amount_cny_micro,
                false,
            ))
        }
        CostMode::Mapped => {
            let mapping = item.cost_mapping.as_ref().ok_or_else(|| {
                PriceError::InvalidBook(format!("{}.cost_mapping missing", item.item_code))
            })?;
            let (raw, missing) = eval_rational(&mapping.expr, doc)?;
            let cost_exact = raw
                .mul(Rational::from_int(MICRO_SCALE as i128))?
                .mul(Rational::from_int(cost_multiplier_bp as i128))?
                .mul(Rational::from_int(channel_discount_bp as i128))?
                .div(Rational::from_int(BP_SCALE as i128))?
                .div(Rational::from_int(BP_SCALE as i128))?;
            let cost_amount_pricing_micro = round_to_i64(cost_exact)?;
            let conversion = convert_cost_line(cost_exact, &mapping.currency, fx)?;
            Ok((
                cost_amount_pricing_micro,
                conversion.cost_fx_rate,
                conversion.cost_amount_cny_micro,
                missing,
            ))
        }
    }
}

/// 纯函数定价：相同输入输出逐字段一致（无时钟/随机/IO/浮点）。
pub fn price(input: &PriceInput<'_>) -> Result<Charge, PriceError> {
    let group_bp = input.group_bp;
    let channel_discount_bp = input.channel_discount_bp;
    if !(1..=MAX_GROUP_BP).contains(&group_bp) {
        return Err(PriceError::InvalidRequest(
            "group_bp out of range".to_owned(),
        ));
    }
    if !(1..=MAX_GROUP_BP).contains(&channel_discount_bp) {
        return Err(PriceError::InvalidRequest(
            "channel_discount_bp out of range".to_owned(),
        ));
    }
    let sale_rate = resolve_rate(input.fx, &input.book.currency)?;

    let mut quantities: Vec<(i64, bool)> = Vec::with_capacity(input.book.items.len());
    for item in &input.book.items {
        let (qty_micro, missing) = crate::mapping::eval_micro(&item.mapping, input.doc)?;
        quantities.push((qty_micro, missing));
    }

    let dimension_items: Vec<DimensionItem<'_>> = input
        .book
        .items
        .iter()
        .zip(quantities.iter())
        .map(|(item, (qty_micro, _))| DimensionItem {
            item_code: &item.item_code,
            unit: &item.unit,
            category: &item.category,
            qty_micro: *qty_micro,
        })
        .collect();
    let dimensions = resolve_dimensions(
        input.doc,
        &dimension_items,
        &input.book.tier_scheme.dimensions,
    );
    let (level_key, _) = select_level(&input.book.tier_scheme, &dimensions)?;
    let schedule_match = match_schedule(&input.book.schedule, input.requested_at, input.holidays)?;
    let sale_multiplier_bp = schedule_match.sale_multiplier_bp() as i64;
    let cost_multiplier_bp = schedule_match.cost_multiplier_bp() as i64;
    let context: GatewayContext = input.doc.meta.context();

    let mut lines = Vec::with_capacity(input.book.items.len());
    let mut total_pricing_micro: i64 = 0;
    let mut total_market_cny_micro: i64 = 0;
    let mut charge_cny_micro: i64 = 0;
    let mut fx_cost_cny_micro: i64 = 0;
    let mut cost_cny_micro: i64 = 0;
    let mut mapping_misses = Vec::new();
    let mut warnings = Vec::new();

    for (item, (qty_micro, sale_missing)) in input.book.items.iter().zip(quantities.iter()) {
        let price_micro = lookup_price(&item.prices, &level_key, &item.item_code, "prices")?;
        let line_exact = compute_line_exact(
            *qty_micro,
            price_micro,
            sale_multiplier_bp,
            group_bp as i64,
            item.per_units,
        )?;
        let amount_pricing_micro = round_to_i64(line_exact)?;
        let sale = convert_sale_line(line_exact, &sale_rate)?;
        let (cost_amount_pricing_micro, cost_fx_rate, cost_amount_cny_micro, cost_missing) =
            evaluate_cost(
                item,
                *qty_micro,
                cost_multiplier_bp,
                channel_discount_bp as i64,
                &level_key,
                input.doc,
                input.fx,
                &input.book.currency,
            )?;
        let mapping_miss = *sale_missing || cost_missing;
        if mapping_miss {
            mapping_misses.push(item.item_code.clone());
            warnings.push(format!("mapping_miss:{}", item.item_code));
        }
        let line = ChargeLine {
            item_code: item.item_code.clone(),
            qty_micro: *qty_micro,
            unit: item.unit.clone(),
            level_key: level_key.clone(),
            unit_price_micro: price_micro,
            per_units: item.per_units,
            amount_pricing_micro,
            cost_amount_pricing_micro,
            time_rule_key: schedule_match.rule_key.clone(),
            // 行上记录实际作用于售价行的时段倍率（applies_to=cost 时售价行为 10000）
            time_multiplier_bp: schedule_match.sale_multiplier_bp(),
            group_multiplier_bp: group_bp,
            channel_discount_bp,
            sale_discount_source: input.sale_discount_source.to_owned(),
            mapping_miss,
            fx_rate_id: sale_rate.rate_id.clone(),
            fx_market_rate: sale_rate.market_rate,
            fx_effective_rate: sale_rate.effective_rate,
            fx_markup_bp: sale_rate.markup_bp,
            fx_source: sale_rate.source.clone(),
            fx_fetched_at: sale_rate.fetched_at,
            amount_market_cny_micro: sale.amount_market_cny_micro,
            amount_cny_micro: sale.amount_cny_micro,
            fx_cost_cny_micro: sale.fx_cost_cny_micro,
            cost_fx_rate,
            cost_amount_cny_micro,
            context: context.clone(),
        };
        total_pricing_micro = checked_sum(total_pricing_micro, amount_pricing_micro)?;
        total_market_cny_micro = checked_sum(total_market_cny_micro, sale.amount_market_cny_micro)?;
        charge_cny_micro = checked_sum(charge_cny_micro, sale.amount_cny_micro)?;
        fx_cost_cny_micro = checked_sum(fx_cost_cny_micro, sale.fx_cost_cny_micro)?;
        cost_cny_micro = checked_sum(cost_cny_micro, cost_amount_cny_micro)?;
        lines.push(line);
    }
    if lines.is_empty() {
        warnings.push("no_enabled_price_items".to_owned());
    }
    let margin_cny_micro = charge_cny_micro
        .checked_sub(cost_cny_micro)
        .ok_or(PriceError::Overflow)?;
    let mapping_miss_flag = !mapping_misses.is_empty();
    let flags = ChargeFlags {
        estimated: input.doc.meta.estimated,
        incomplete: input.doc.meta.incomplete,
        mapping_miss: mapping_miss_flag,
    };
    let fx_summary = FxSummary {
        market_rate: sale_rate.market_rate,
        effective_rate: sale_rate.effective_rate,
        markup_bp: sale_rate.markup_bp,
        rate_id: sale_rate.rate_id.clone(),
        source: sale_rate.source.clone(),
        fetched_at: sale_rate.fetched_at,
    };
    Ok(Charge {
        alias_name: input.book.alias_name.clone(),
        pricing_currency: input.book.currency.clone(),
        lines,
        total_pricing_micro,
        total_market_cny_micro,
        charge_cny_micro,
        fx_cost_cny_micro,
        cost_cny_micro,
        margin_cny_micro,
        fx: fx_summary,
        flags,
        level_key: level_key.clone(),
        schedule_rule_key: schedule_match.rule_key.clone(),
        mapping_misses,
        warnings,
        config_revision: input.book.config_revision,
        fx_revision: input.fx.revision,
    })
}
