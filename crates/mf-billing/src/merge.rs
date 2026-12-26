//! 流式 usage 文档合并：later non-null 覆盖（默认）或数值累加。

use crate::rational::Rational;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MergeStrategy {
    #[default]
    LastNonNull,
    Sum,
}

fn add_numbers(left: &Number, right: &Number) -> Option<Number> {
    if let (Some(a), Some(b)) = (left.as_i64(), right.as_i64()) {
        return a.checked_add(b).map(Number::from);
    }
    if let (Some(a), Some(b)) = (left.as_u64(), right.as_u64()) {
        return a.checked_add(b).map(Number::from);
    }
    let a = Rational::parse_decimal(&left.to_string())?;
    let b = Rational::parse_decimal(&right.to_string())?;
    let sum = a.add(b).ok()?;
    if let Ok(integer) = sum.to_i64() {
        if sum.den == 1 {
            return Some(Number::from(integer));
        }
    }
    let text = sum.format_decimal();
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Number(number) => Some(number),
        _ => None,
    }
}

fn merge_values(strategy: MergeStrategy, base: Value, next: Value) -> Value {
    if next.is_null() {
        return base;
    }
    match (base, next) {
        (Value::Object(mut base_map), Value::Object(next_map)) => {
            for (key, value) in next_map {
                if value.is_null() {
                    continue;
                }
                let merged = match base_map.remove(&key) {
                    Some(existing) => merge_values(strategy, existing, value),
                    None => value,
                };
                base_map.insert(key, merged);
            }
            Value::Object(base_map)
        }
        (Value::Number(a), Value::Number(b)) if strategy == MergeStrategy::Sum => {
            match add_numbers(&a, &b) {
                Some(sum) => Value::Number(sum),
                None => Value::Number(b),
            }
        }
        (_, next) => next,
    }
}

/// 合并流式各事件 usage：`last_non_null` 递归合并对象且后续非空覆盖；`sum` 数值累加。
pub fn merge_stream_usage(strategy: MergeStrategy, docs: &[Value]) -> Value {
    let mut result = Value::Null;
    for doc in docs {
        result = merge_values(strategy, result, doc.clone());
    }
    match result {
        Value::Null => Value::Object(Map::new()),
        other => other,
    }
}
