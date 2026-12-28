//! 计费领域模型：UsageDoc / Meta / GatewayContext / Charge / ChargeLine / FxSnapshot / PriceError。

use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::de::Error as DeError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

pub const RATE_SCALE: i64 = 10_000_000_000;
pub const MICRO_SCALE: i64 = 1_000_000;
pub const BP_SCALE: i64 = 10_000;
pub const MAX_QTY_MICRO: i64 = 1_000_000_000_000_000;
pub const MAX_PRICE_MICRO: i64 = 1_000_000_000_000_000;
pub const MAX_PER_UNITS: i64 = 1_000_000_000;
pub const MAX_MULTIPLIER_BP: i32 = 1_000_000;
pub const MAX_GROUP_BP: i32 = 100_000;
pub const MAX_MARKUP_BP: i32 = 100_000;
pub const MAX_AMOUNT_MICRO: i64 = 9_000_000_000_000_000_000;

fn empty_object() -> Value {
    Value::Object(Map::new())
}

fn default_discount_bp() -> i32 {
    10_000
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PriceError {
    #[error("invalid billing request: {0}")]
    InvalidRequest(String),
    #[error("billing calculation overflow")]
    Overflow,
    #[error("missing fx rate for currency {0}")]
    MissingFx(String),
    #[error("invalid price book: {0}")]
    InvalidBook(String),
    #[error("invalid usage mapping: {0}")]
    InvalidMapping(String),
}

/// 汇率定点数：缩放 1e10（对应 numeric(20,10)），序列化为十进制字符串，禁止浮点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rate(i64);

impl Rate {
    pub const ONE: Rate = Rate(RATE_SCALE);

    pub fn from_scaled(scaled: i64) -> Result<Self, PriceError> {
        if scaled <= 0 {
            return Err(PriceError::InvalidRequest(
                "rate must be positive".to_owned(),
            ));
        }
        Ok(Self(scaled))
    }

    pub fn scaled(self) -> i64 {
        self.0
    }

    /// 解析十进制汇率字符串/JSON 数字（最多 30 位整数 + 10 位小数以内，四舍五入到 10 位小数）。
    pub fn parse_decimal(raw: &str) -> Result<Self, PriceError> {
        let text = raw.trim();
        if text.is_empty() {
            return Err(PriceError::InvalidRequest("empty rate".to_owned()));
        }
        let (negative, rest) = match text.as_bytes()[0] {
            b'-' => (true, &text[1..]),
            b'+' => (false, &text[1..]),
            _ => (false, text),
        };
        let (int_part, frac_part) = match rest.split_once('.') {
            Some((a, b)) => (a, b),
            None => (rest, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return Err(PriceError::InvalidRequest("invalid rate".to_owned()));
        }
        if !int_part.chars().all(|c| c.is_ascii_digit())
            || !frac_part.chars().all(|c| c.is_ascii_digit())
        {
            return Err(PriceError::InvalidRequest("invalid rate".to_owned()));
        }
        if int_part.len() > 12 {
            return Err(PriceError::Overflow);
        }
        let mut scaled: i128 = 0;
        for ch in int_part.chars() {
            scaled = scaled
                .checked_mul(10)
                .and_then(|v| v.checked_add((ch as u8 - b'0') as i128))
                .ok_or(PriceError::Overflow)?;
        }
        scaled = scaled
            .checked_mul(RATE_SCALE as i128)
            .ok_or(PriceError::Overflow)?;
        let mut remainder_scaled: i128 = 0;
        let mut exponent: i128 = RATE_SCALE as i128 / 10;
        let mut round_digit: u8 = 0;
        for (index, ch) in frac_part.bytes().enumerate() {
            let digit = ch - b'0';
            if index < 10 {
                remainder_scaled += (digit as i128) * exponent;
                exponent /= 10;
            } else if index == 10 {
                round_digit = digit;
            }
        }
        scaled = scaled
            .checked_add(remainder_scaled)
            .ok_or(PriceError::Overflow)?;
        // half-up：第 11 位 >= 5 进位
        if round_digit >= 5 {
            scaled += 1;
        }
        if negative {
            scaled = -scaled;
        }
        if scaled <= 0 {
            return Err(PriceError::InvalidRequest(
                "rate must be positive".to_owned(),
            ));
        }
        i64::try_from(scaled)
            .map(Rate)
            .map_err(|_| PriceError::Overflow)
    }

    /// 从 JSON 数字或字符串解析汇率（全程整数定点运算）。
    pub fn parse_json(value: &Value) -> Result<Self, PriceError> {
        match value {
            Value::Number(number) => Self::parse_decimal(&number.to_string()),
            Value::String(text) => Self::parse_decimal(text),
            _ => Err(PriceError::InvalidRequest("invalid rate type".to_owned())),
        }
    }

    pub fn format_decimal(self) -> String {
        let value = self.0;
        let negative = value < 0;
        let abs = value.unsigned_abs();
        let int_part = abs / RATE_SCALE as u64;
        let frac_part = abs % RATE_SCALE as u64;
        let sign = if negative { "-" } else { "" };
        format!("{sign}{int_part}.{frac_part:010}")
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_decimal())
    }
}

impl FromStr for Rate {
    type Err = PriceError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_decimal(s)
    }
}

impl Serialize for Rate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.format_decimal())
    }
}

impl<'de> Deserialize<'de> for Rate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Rate::parse_json(&value).map_err(D::Error::custom)
    }
}

/// 汇率快照中的单条记录。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FxRate {
    pub market_rate: Rate,
    pub markup_bp: i32,
    pub effective_rate: Rate,
    #[serde(default)]
    pub rate_id: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub fetched_at: Option<DateTime<FixedOffset>>,
}

impl FxRate {
    /// 由市场汇率与加价万分比推导生效汇率：effective = round_half_up(market × (1 + markup_bp/10000))。
    pub fn new(market_rate: Rate, markup_bp: i32) -> Result<Self, PriceError> {
        if !(0..=MAX_MARKUP_BP).contains(&markup_bp) {
            return Err(PriceError::InvalidRequest(
                "markup_bp out of range".to_owned(),
            ));
        }
        let numerator = (market_rate.scaled() as i128)
            .checked_mul((BP_SCALE as i128) + markup_bp as i128)
            .ok_or(PriceError::Overflow)?;
        let rounded = (numerator + (BP_SCALE as i128) / 2) / (BP_SCALE as i128);
        let effective_scaled = i64::try_from(rounded).map_err(|_| PriceError::Overflow)?;
        let effective_rate = Rate::from_scaled(effective_scaled)?;
        Ok(Self {
            market_rate,
            markup_bp,
            effective_rate,
            rate_id: None,
            source: String::new(),
            fetched_at: None,
        })
    }

    pub fn with_metadata(
        mut self,
        rate_id: Option<String>,
        source: String,
        fetched_at: Option<DateTime<FixedOffset>>,
    ) -> Self {
        self.rate_id = rate_id;
        self.source = source;
        self.fetched_at = fetched_at;
        self
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FxSnapshot {
    #[serde(default)]
    pub rates: BTreeMap<String, FxRate>,
    #[serde(default)]
    pub revision: Option<i64>,
}

impl FxSnapshot {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, currency: impl Into<String>, rate: FxRate) {
        self.rates.insert(currency.into(), rate);
    }

    pub fn get(&self, currency: &str) -> Option<&FxRate> {
        self.rates.get(currency)
    }
}

/// 节假日集合（按日期匹配，时区/日历名由调用方按需过滤后注入）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HolidaySet {
    #[serde(default)]
    pub dates: BTreeSet<NaiveDate>,
}

impl HolidaySet {
    pub fn from_dates<I: IntoIterator<Item = NaiveDate>>(dates: I) -> Self {
        Self {
            dates: dates.into_iter().collect(),
        }
    }

    pub fn contains(&self, date: NaiveDate) -> bool {
        self.dates.contains(&date)
    }

    pub fn is_empty(&self) -> bool {
        self.dates.is_empty()
    }
}

/// 网关上下文：从 UsageDoc.meta 原样复制到每条 ChargeLine.context。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct GatewayContext {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub upstream_model: String,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_code: String,
    #[serde(default)]
    pub provider_name: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub channel_key_id: Option<String>,
    #[serde(default)]
    pub channel_key_label: String,
    #[serde(default)]
    pub trace_id: String,
    #[serde(default)]
    pub upstream_request_id: String,
    #[serde(default)]
    pub error_class: Option<String>,
    #[serde(default)]
    pub http_status: Option<u16>,
    #[serde(default = "empty_object")]
    pub upstream_error: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    #[serde(default)]
    pub request_id: String,
    /// 对外模型别名（旧字段名兼容）
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub upstream_model: String,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_code: String,
    #[serde(default)]
    pub provider_name: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub channel_key_id: Option<String>,
    #[serde(default)]
    pub channel_key_label: String,
    #[serde(default)]
    pub trace_id: String,
    #[serde(default)]
    pub upstream_request_id: String,
    #[serde(default)]
    pub error_class: Option<String>,
    #[serde(default)]
    pub http_status: Option<u16>,
    #[serde(default = "empty_object")]
    pub upstream_error: Value,
    #[serde(default)]
    pub requested_at: Option<DateTime<FixedOffset>>,
    #[serde(default)]
    pub completed_at: Option<DateTime<FixedOffset>>,
    #[serde(default)]
    pub estimated: bool,
    #[serde(default)]
    pub incomplete: bool,
}

impl Meta {
    pub fn context(&self) -> GatewayContext {
        let model = if self.model.is_empty() {
            self.alias.clone()
        } else {
            self.model.clone()
        };
        GatewayContext {
            model,
            upstream_model: self.upstream_model.clone(),
            provider_id: self.provider_id.clone(),
            provider_code: self.provider_code.clone(),
            provider_name: self.provider_name.clone(),
            channel_id: self.channel_id.clone(),
            channel_name: self.channel_name.clone(),
            channel_key_id: self.channel_key_id.clone(),
            channel_key_label: self.channel_key_label.clone(),
            trace_id: self.trace_id.clone(),
            upstream_request_id: self.upstream_request_id.clone(),
            error_class: self.error_class.clone(),
            http_status: self.http_status,
            upstream_error: self.upstream_error.clone(),
        }
    }

    pub(crate) fn field(&self, name: &str) -> Option<Value> {
        match name {
            "request_id" => Some(Value::String(self.request_id.clone())),
            "alias" => Some(Value::String(self.alias.clone())),
            "model" => Some(Value::String(self.model.clone())),
            "upstream_model" => Some(Value::String(self.upstream_model.clone())),
            "provider_id" => self
                .provider_id
                .as_ref()
                .map(|value| Value::String(value.clone())),
            "provider_code" => Some(Value::String(self.provider_code.clone())),
            "provider_name" => Some(Value::String(self.provider_name.clone())),
            "channel_id" => self
                .channel_id
                .as_ref()
                .map(|value| Value::String(value.clone())),
            "channel_name" => Some(Value::String(self.channel_name.clone())),
            "trace_id" => Some(Value::String(self.trace_id.clone())),
            "upstream_request_id" => Some(Value::String(self.upstream_request_id.clone())),
            "error_class" => self
                .error_class
                .as_ref()
                .map(|value| Value::String(value.clone())),
            "http_status" => self
                .http_status
                .map(|value| Value::Number(serde_json::Number::from(value))),
            "upstream_error" => Some(self.upstream_error.clone()),
            "requested_at" => self
                .requested_at
                .map(|value| Value::String(value.to_rfc3339())),
            "completed_at" => self
                .completed_at
                .map(|value| Value::String(value.to_rfc3339())),
            "estimated" => Some(Value::Bool(self.estimated)),
            "incomplete" => Some(Value::Bool(self.incomplete)),
            _ => None,
        }
    }
}

/// 用量文档：适配器产出的取值上下文。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UsageDoc {
    #[serde(default = "empty_object")]
    pub usage: Value,
    #[serde(default = "empty_object")]
    pub request: Value,
    #[serde(default = "empty_object")]
    pub response: Value,
    #[serde(default)]
    pub meta: Meta,
}

impl Default for UsageDoc {
    fn default() -> Self {
        Self {
            usage: empty_object(),
            request: empty_object(),
            response: empty_object(),
            meta: Meta::default(),
        }
    }
}

impl UsageDoc {
    pub fn new(usage: Value) -> Self {
        Self {
            usage,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChargeFlags {
    #[serde(default)]
    pub estimated: bool,
    #[serde(default)]
    pub incomplete: bool,
    #[serde(default)]
    pub mapping_miss: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FxSummary {
    pub market_rate: Rate,
    pub effective_rate: Rate,
    pub markup_bp: i32,
    #[serde(default)]
    pub rate_id: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub fetched_at: Option<DateTime<FixedOffset>>,
}

/// 单条扣费明细（字段与 ADR-007 §7.1 / §8.6 对齐）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChargeLine {
    pub item_code: String,
    #[serde(alias = "quantity_micro")]
    pub qty_micro: i64,
    pub unit: String,
    pub level_key: String,
    pub unit_price_micro: i64,
    pub per_units: i64,
    pub amount_pricing_micro: i64,
    pub cost_amount_pricing_micro: i64,
    #[serde(default)]
    pub time_rule_key: Option<String>,
    pub time_multiplier_bp: i32,
    pub group_multiplier_bp: i32,
    #[serde(default = "default_discount_bp")]
    pub channel_discount_bp: i32,
    #[serde(default)]
    pub sale_discount_source: String,
    pub mapping_miss: bool,
    #[serde(default)]
    pub fx_rate_id: Option<String>,
    pub fx_market_rate: Rate,
    pub fx_effective_rate: Rate,
    pub fx_markup_bp: i32,
    #[serde(default)]
    pub fx_source: String,
    #[serde(default)]
    pub fx_fetched_at: Option<DateTime<FixedOffset>>,
    pub amount_market_cny_micro: i64,
    pub amount_cny_micro: i64,
    pub fx_cost_cny_micro: i64,
    pub cost_fx_rate: Rate,
    pub cost_amount_cny_micro: i64,
    pub context: GatewayContext,
}

/// 定价引擎输出（与 ADR-007 §7.1 对齐）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Charge {
    pub alias_name: String,
    pub pricing_currency: String,
    pub lines: Vec<ChargeLine>,
    pub total_pricing_micro: i64,
    pub total_market_cny_micro: i64,
    pub charge_cny_micro: i64,
    pub fx_cost_cny_micro: i64,
    pub cost_cny_micro: i64,
    pub margin_cny_micro: i64,
    pub fx: FxSummary,
    pub flags: ChargeFlags,
    pub level_key: String,
    #[serde(default)]
    pub schedule_rule_key: Option<String>,
    pub mapping_misses: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub config_revision: Option<i64>,
    #[serde(default)]
    pub fx_revision: Option<i64>,
}

/// 账本计划（ADR-007 §8.2）。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LedgerOutcome {
    Success,
    Failed,
    Canceled,
    Orphan,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LedgerKind {
    Reserve,
    Commit,
    Refund,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerEntry {
    pub kind: LedgerKind,
    pub request_id: String,
    pub idempotency_key: String,
    /// 余额增量（micro-CNY）
    pub amount: i64,
    /// 冻结增量（micro-CNY）
    pub frozen_delta: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerPlan {
    pub request_id: String,
    /// 预留额（0 表示 soft 模式未预留）
    pub reserve_micro: i64,
    /// 成功时实际扣费（正数 micro-CNY），失败为 0
    pub commit_micro: i64,
    /// 失败/取消/孤儿时释放的预留额
    pub refund_micro: i64,
    pub reserve: Option<LedgerEntry>,
    pub commit: Option<LedgerEntry>,
    pub refund: Option<LedgerEntry>,
    pub reserve_key: String,
    pub commit_key: String,
    pub refund_key: String,
}
