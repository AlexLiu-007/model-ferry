//! 模型级时段规则：时区/星期/时间窗（可跨夜）/节假日模式 → 倍率；有序 first-match。

use crate::model::{HolidaySet, PriceError, MAX_MULTIPLIER_BP};
use chrono::{DateTime, Datelike, FixedOffset, Timelike, Weekday};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

pub const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";
pub const DEFAULT_HOLIDAY_CALENDAR: &str = "CN";

const SCHEDULE_KEYS: [&str; 3] = ["timezone", "holiday_calendar", "rules"];
const RULE_KEYS: [&str; 4] = ["key", "when", "multiplier_bp", "applies_to"];
const RULE_WHEN_KEYS: [&str; 3] = ["days", "time", "holiday"];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppliesTo {
    Sale,
    Cost,
    #[default]
    Both,
}

impl AppliesTo {
    pub fn applies_to_sale(self) -> bool {
        matches!(self, Self::Sale | Self::Both)
    }

    pub fn applies_to_cost(self) -> bool {
        matches!(self, Self::Cost | Self::Both)
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HolidayMode {
    Exclude,
    Only,
    #[default]
    Ignore,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeWindow {
    /// 分钟数（0..1440）
    pub start_minute: u32,
    pub end_minute: u32,
}

impl TimeWindow {
    pub fn contains(&self, minute: u32) -> bool {
        if self.start_minute == self.end_minute {
            return true;
        }
        if self.start_minute < self.end_minute {
            minute >= self.start_minute && minute < self.end_minute
        } else {
            minute >= self.start_minute || minute < self.end_minute
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledRule {
    #[serde(default)]
    pub key: Option<String>,
    /// None 表示每天（`*`）
    #[serde(default)]
    pub days: Option<BTreeSet<u8>>,
    /// 空表示任意时间
    #[serde(default)]
    pub windows: Vec<TimeWindow>,
    pub holiday: HolidayMode,
    pub multiplier_bp: i32,
    pub applies_to: AppliesTo,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledSchedule {
    pub timezone: String,
    pub holiday_calendar: String,
    pub rules: Vec<CompiledRule>,
}

impl Default for CompiledSchedule {
    fn default() -> Self {
        Self {
            timezone: DEFAULT_TIMEZONE.to_owned(),
            holiday_calendar: DEFAULT_HOLIDAY_CALENDAR.to_owned(),
            rules: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleMatch {
    pub rule_key: Option<String>,
    pub multiplier_bp: i32,
    pub applies_to: AppliesTo,
}

impl ScheduleMatch {
    pub fn neutral() -> Self {
        Self {
            rule_key: None,
            multiplier_bp: 10_000,
            applies_to: AppliesTo::Both,
        }
    }

    pub fn sale_multiplier_bp(&self) -> i32 {
        if self.applies_to.applies_to_sale() {
            self.multiplier_bp
        } else {
            10_000
        }
    }

    pub fn cost_multiplier_bp(&self) -> i32 {
        if self.applies_to.applies_to_cost() {
            self.multiplier_bp
        } else {
            10_000
        }
    }
}

fn weekday_code(day: Weekday) -> u8 {
    match day {
        Weekday::Mon => 1,
        Weekday::Tue => 2,
        Weekday::Wed => 3,
        Weekday::Thu => 4,
        Weekday::Fri => 5,
        Weekday::Sat => 6,
        Weekday::Sun => 7,
    }
}

fn parse_day(raw: &str) -> Option<u8> {
    match raw.trim() {
        "mon" => Some(1),
        "tue" => Some(2),
        "wed" => Some(3),
        "thu" => Some(4),
        "fri" => Some(5),
        "sat" => Some(6),
        "sun" => Some(7),
        _ => None,
    }
}

fn compile_days(value: &Value) -> Result<Option<BTreeSet<u8>>, PriceError> {
    match value {
        Value::String(text) => match text.trim() {
            "*" => Ok(None),
            "mon-fri" => Ok(Some((1..=5).collect())),
            "sat-sun" => Ok(Some([6, 7].into_iter().collect())),
            other => {
                let day = parse_day(other).ok_or_else(|| {
                    PriceError::InvalidBook(format!("invalid schedule day {other}"))
                })?;
                Ok(Some([day].into_iter().collect()))
            }
        },
        Value::Array(days) => {
            if days.is_empty() {
                return Err(PriceError::InvalidBook(
                    "schedule days must not be empty".to_owned(),
                ));
            }
            let mut set = BTreeSet::new();
            for day in days {
                let Some(text) = day.as_str() else {
                    return Err(PriceError::InvalidBook(
                        "schedule day must be a string".to_owned(),
                    ));
                };
                let code = parse_day(text).ok_or_else(|| {
                    PriceError::InvalidBook(format!("invalid schedule day {text}"))
                })?;
                set.insert(code);
            }
            Ok(Some(set))
        }
        _ => Err(PriceError::InvalidBook(
            "schedule days must be string or array".to_owned(),
        )),
    }
}

fn parse_time_point(raw: &str) -> Result<u32, PriceError> {
    let text = raw.trim();
    let Some((hour_text, minute_text)) = text.split_once(':') else {
        return Err(PriceError::InvalidBook(format!(
            "invalid schedule time {raw}"
        )));
    };
    if hour_text.len() != 2 || minute_text.len() != 2 {
        return Err(PriceError::InvalidBook(format!(
            "invalid schedule time {raw}"
        )));
    }
    let hour: u32 = hour_text
        .parse()
        .map_err(|_| PriceError::InvalidBook(format!("invalid schedule time {raw}")))?;
    let minute: u32 = minute_text
        .parse()
        .map_err(|_| PriceError::InvalidBook(format!("invalid schedule time {raw}")))?;
    if hour > 23 || minute > 59 {
        return Err(PriceError::InvalidBook(format!(
            "invalid schedule time {raw}"
        )));
    }
    Ok(hour * 60 + minute)
}

fn compile_window(raw: &str) -> Result<TimeWindow, PriceError> {
    let Some((start, end)) = raw.split_once('-') else {
        return Err(PriceError::InvalidBook(format!(
            "invalid schedule window {raw}"
        )));
    };
    Ok(TimeWindow {
        start_minute: parse_time_point(start)?,
        end_minute: parse_time_point(end)?,
    })
}

fn compile_windows(value: &Value) -> Result<Vec<TimeWindow>, PriceError> {
    match value {
        Value::String(raw) => Ok(vec![compile_window(raw)?]),
        Value::Array(windows) => {
            if windows.is_empty() {
                return Err(PriceError::InvalidBook(
                    "schedule time must not be empty".to_owned(),
                ));
            }
            let mut compiled = Vec::with_capacity(windows.len());
            for window in windows {
                let Some(raw) = window.as_str() else {
                    return Err(PriceError::InvalidBook(
                        "schedule time window must be a string".to_owned(),
                    ));
                };
                compiled.push(compile_window(raw)?);
            }
            Ok(compiled)
        }
        _ => Err(PriceError::InvalidBook(
            "schedule time must be string or array".to_owned(),
        )),
    }
}

fn compile_rule(value: &Value) -> Result<CompiledRule, PriceError> {
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "schedule rule must be an object".to_owned(),
        ));
    };
    if let Some(key) = object.keys().find(|key| !RULE_KEYS.contains(&key.as_str())) {
        return Err(PriceError::InvalidBook(format!(
            "unknown schedule rule field {key}"
        )));
    }
    let key = match object.get("key") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.trim().is_empty() && text.len() <= 64 => {
            Some(text.trim().to_owned())
        }
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "invalid schedule rule key".to_owned(),
            ))
        }
    };
    let Some(multiplier_bp) = object.get("multiplier_bp").and_then(Value::as_i64) else {
        return Err(PriceError::InvalidBook(
            "schedule rule requires multiplier_bp".to_owned(),
        ));
    };
    if !(0..=MAX_MULTIPLIER_BP as i64).contains(&multiplier_bp) {
        return Err(PriceError::InvalidBook(
            "schedule multiplier_bp out of range".to_owned(),
        ));
    }
    let applies_to = match object.get("applies_to") {
        None | Some(Value::Null) => AppliesTo::Both,
        Some(Value::String(text)) => match text.as_str() {
            "sale" => AppliesTo::Sale,
            "cost" => AppliesTo::Cost,
            "both" => AppliesTo::Both,
            _ => {
                return Err(PriceError::InvalidBook(
                    "invalid schedule applies_to".to_owned(),
                ))
            }
        },
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "invalid schedule applies_to".to_owned(),
            ))
        }
    };
    let mut days = None;
    let mut windows = Vec::new();
    let mut holiday = HolidayMode::Ignore;
    if let Some(when) = object.get("when") {
        if !when.is_null() {
            let Some(when) = when.as_object() else {
                return Err(PriceError::InvalidBook(
                    "schedule rule when must be an object".to_owned(),
                ));
            };
            if let Some(key) = when
                .keys()
                .find(|key| !RULE_WHEN_KEYS.contains(&key.as_str()))
            {
                return Err(PriceError::InvalidBook(format!(
                    "unknown schedule when field {key}"
                )));
            }
            if let Some(value) = when.get("days") {
                if !value.is_null() {
                    days = compile_days(value)?;
                }
            }
            if let Some(value) = when.get("time") {
                if !value.is_null() {
                    windows = compile_windows(value)?;
                }
            }
            if let Some(value) = when.get("holiday") {
                if !value.is_null() {
                    let Some(text) = value.as_str() else {
                        return Err(PriceError::InvalidBook(
                            "schedule holiday must be a string".to_owned(),
                        ));
                    };
                    holiday = match text {
                        "exclude" => HolidayMode::Exclude,
                        "only" => HolidayMode::Only,
                        "ignore" => HolidayMode::Ignore,
                        _ => {
                            return Err(PriceError::InvalidBook(
                                "invalid schedule holiday mode".to_owned(),
                            ))
                        }
                    };
                }
            }
        }
    }
    Ok(CompiledRule {
        key,
        days,
        windows,
        holiday,
        multiplier_bp: multiplier_bp as i32,
        applies_to,
    })
}

fn when_is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Object(map)) => map.is_empty(),
        _ => false,
    }
}

/// 编译 schedule：`{timezone?, holiday_calendar?, rules?:[{key?, when?, multiplier_bp, applies_to?}]}`。
/// rules 非空时最后一条 when 必须为空（默认规则）。
pub fn compile_schedule(value: &Value) -> Result<CompiledSchedule, PriceError> {
    if value.is_null() {
        return Ok(CompiledSchedule::default());
    }
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "schedule must be an object".to_owned(),
        ));
    };
    if let Some(key) = object
        .keys()
        .find(|key| !SCHEDULE_KEYS.contains(&key.as_str()))
    {
        return Err(PriceError::InvalidBook(format!(
            "unknown schedule field {key}"
        )));
    }
    let timezone = match object.get("timezone") {
        None | Some(Value::Null) => DEFAULT_TIMEZONE.to_owned(),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.len() > 64 {
                return Err(PriceError::InvalidBook(
                    "invalid schedule timezone".to_owned(),
                ));
            }
            if trimmed.parse::<Tz>().is_err() {
                return Err(PriceError::InvalidBook(format!(
                    "unknown schedule timezone {trimmed}"
                )));
            }
            trimmed.to_owned()
        }
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "schedule timezone must be a string".to_owned(),
            ))
        }
    };
    let holiday_calendar = match object.get("holiday_calendar") {
        None | Some(Value::Null) => DEFAULT_HOLIDAY_CALENDAR.to_owned(),
        Some(Value::String(text)) if !text.trim().is_empty() && text.len() <= 64 => {
            text.trim().to_owned()
        }
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "invalid schedule holiday_calendar".to_owned(),
            ))
        }
    };
    let mut rules = Vec::new();
    match object.get("rules") {
        None | Some(Value::Null) => {}
        Some(Value::Array(values)) => {
            for (index, rule) in values.iter().enumerate() {
                let when = rule.get("when");
                if index + 1 == values.len() && !when_is_empty(when) {
                    return Err(PriceError::InvalidBook(
                        "last schedule rule must be default (when: {})".to_owned(),
                    ));
                }
                rules.push(compile_rule(rule)?);
            }
        }
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "schedule rules must be an array".to_owned(),
            ))
        }
    }
    Ok(CompiledSchedule {
        timezone,
        holiday_calendar,
        rules,
    })
}

fn rule_matches(rule: &CompiledRule, day: u8, minute: u32, is_holiday: bool) -> bool {
    if let Some(days) = &rule.days {
        if !days.contains(&day) {
            return false;
        }
    }
    if !rule.windows.is_empty() && !rule.windows.iter().any(|window| window.contains(minute)) {
        return false;
    }
    match rule.holiday {
        HolidayMode::Ignore => true,
        HolidayMode::Exclude => !is_holiday,
        HolidayMode::Only => is_holiday,
    }
}

/// 按请求开始时间在 schedule 时区求值，first-match 命中规则；无命中返回倍率 10000。
pub fn match_schedule(
    schedule: &CompiledSchedule,
    requested_at: DateTime<FixedOffset>,
    holidays: &HolidaySet,
) -> Result<ScheduleMatch, PriceError> {
    if schedule.rules.is_empty() {
        return Ok(ScheduleMatch::neutral());
    }
    let tz: Tz = schedule.timezone.parse().map_err(|_| {
        PriceError::InvalidBook(format!("unknown schedule timezone {}", schedule.timezone))
    })?;
    let local = requested_at.with_timezone(&tz);
    let day = weekday_code(local.weekday());
    let minute = local.hour() * 60 + local.minute();
    let is_holiday = holidays.contains(local.date_naive());
    for rule in &schedule.rules {
        if rule_matches(rule, day, minute, is_holiday) {
            return Ok(ScheduleMatch {
                rule_key: rule.key.clone(),
                multiplier_bp: rule.multiplier_bp,
                applies_to: rule.applies_to,
            });
        }
    }
    Ok(ScheduleMatch::neutral())
}
