//! 汇率换算：逐行换算，`effective = market × (1 + markup_bp/10000)`，CNY 定价 rate=1/fx_cost=0。

use crate::model::{FxSnapshot, PriceError, Rate, RATE_SCALE};
use crate::rational::Rational;
use chrono::{DateTime, FixedOffset};

pub const SETTLEMENT_CURRENCY: &str = "CNY";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRate {
    pub market_rate: Rate,
    pub effective_rate: Rate,
    pub markup_bp: i32,
    pub rate_id: Option<String>,
    pub source: String,
    pub fetched_at: Option<DateTime<FixedOffset>>,
}

impl ResolvedRate {
    fn cny() -> Self {
        Self {
            market_rate: Rate::ONE,
            effective_rate: Rate::ONE,
            markup_bp: 0,
            rate_id: None,
            source: String::new(),
            fetched_at: None,
        }
    }

    pub(crate) fn market_rational(&self) -> Result<Rational, PriceError> {
        rate_rational(self.market_rate)
    }

    pub(crate) fn effective_rational(&self) -> Result<Rational, PriceError> {
        rate_rational(self.effective_rate)
    }
}

fn rate_rational(rate: Rate) -> Result<Rational, PriceError> {
    Rational::new(rate.scaled() as i128, RATE_SCALE as i128)
}

/// 解析定价币种汇率：CNY 恒为 1/1/0；外币缺失返回 MissingFx。
pub fn resolve_rate(fx: &FxSnapshot, currency: &str) -> Result<ResolvedRate, PriceError> {
    if currency == SETTLEMENT_CURRENCY {
        return Ok(ResolvedRate::cny());
    }
    let Some(rate) = fx.get(currency) else {
        return Err(PriceError::MissingFx(currency.to_owned()));
    };
    Ok(ResolvedRate {
        market_rate: rate.market_rate,
        effective_rate: rate.effective_rate,
        markup_bp: rate.markup_bp,
        rate_id: rate.rate_id.clone(),
        source: rate.source.clone(),
        fetched_at: rate.fetched_at,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaleConversion {
    pub amount_market_cny_micro: i64,
    pub amount_cny_micro: i64,
    pub fx_cost_cny_micro: i64,
}

/// 售价行换算：按行精确金额（定价币种 micro 有理数）逐行换算并 round_half_up。
pub(crate) fn convert_sale_line(
    line_exact: Rational,
    rate: &ResolvedRate,
) -> Result<SaleConversion, PriceError> {
    let market = rate.market_rational()?;
    let effective = rate.effective_rational()?;
    let market_value = round_to_i64(line_exact.mul(market)?)?;
    let cny_value = round_to_i64(line_exact.mul(effective)?)?;
    let fx_cost = cny_value
        .checked_sub(market_value)
        .ok_or(PriceError::Overflow)?;
    if fx_cost < 0 {
        return Err(PriceError::InvalidRequest("negative fx cost".to_owned()));
    }
    Ok(SaleConversion {
        amount_market_cny_micro: market_value,
        amount_cny_micro: cny_value,
        fx_cost_cny_micro: fx_cost,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostConversion {
    pub cost_fx_rate: Rate,
    pub cost_amount_cny_micro: i64,
}

/// 成本行换算：按市场汇率折算（成本不乘加价）。
pub(crate) fn convert_cost_line(
    cost_exact: Rational,
    currency: &str,
    fx: &FxSnapshot,
) -> Result<CostConversion, PriceError> {
    let rate = resolve_rate(fx, currency)?;
    let market = rate.market_rational()?;
    let cny_value = round_to_i64(cost_exact.mul(market)?)?;
    Ok(CostConversion {
        cost_fx_rate: rate.market_rate,
        cost_amount_cny_micro: cny_value,
    })
}

pub(crate) fn round_to_i64(value: Rational) -> Result<i64, PriceError> {
    let rounded = value.round_half_up()?;
    if rounded < 0 {
        return Err(PriceError::InvalidRequest("negative amount".to_owned()));
    }
    let result = i64::try_from(rounded).map_err(|_| PriceError::Overflow)?;
    if result > crate::model::MAX_AMOUNT_MICRO {
        return Err(PriceError::Overflow);
    }
    Ok(result)
}
