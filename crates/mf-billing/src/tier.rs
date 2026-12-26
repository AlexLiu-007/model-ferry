//! 模型级档位：有序 levels first-match，多条件 AND，最后必须为 `{}` 默认档。

use crate::dimension::{compile_dimensions, Dimension, DimensionOverrides, ResolvedDimensions};
use crate::model::PriceError;
use crate::rational::Rational;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeSet;

const TIER_TOP_KEYS: [&str; 2] = ["dimensions", "levels"];
const TIER_LEVEL_KEYS: [&str; 2] = ["key", "when"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConditionOp {
    Le,
    Lt,
    Gt,
    Ge,
    Eq,
    In,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ConditionAtom {
    Int(i64),
    Text(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledCondition {
    pub dimension: Dimension,
    pub op: ConditionOp,
    pub target: ConditionAtom,
    #[serde(default)]
    pub list: Vec<ConditionAtom>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledLevel {
    pub key: String,
    pub conditions: Vec<CompiledCondition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledTierScheme {
    pub dimensions: DimensionOverrides,
    pub levels: Vec<CompiledLevel>,
}

fn parse_atom(dimension: Dimension, raw: &str) -> Result<ConditionAtom, PriceError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(PriceError::InvalidBook(
            "empty tier condition value".to_owned(),
        ));
    }
    if dimension.is_numeric() {
        let parsed = text.parse::<i64>().map_err(|_| {
            PriceError::InvalidBook(format!(
                "numeric dimension {} requires integer condition value",
                dimension.as_str()
            ))
        })?;
        return Ok(ConditionAtom::Int(parsed));
    }
    Ok(ConditionAtom::Text(match dimension {
        Dimension::Resolution => text.to_ascii_uppercase(),
        Dimension::ServiceTier => text.to_ascii_lowercase(),
        _ => text.to_owned(),
    }))
}

fn parse_condition(dimension: Dimension, value: &Value) -> Result<CompiledCondition, PriceError> {
    let raw = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => {
            return Err(PriceError::InvalidBook(format!(
                "invalid tier condition for {}",
                dimension.as_str()
            )))
        }
    };
    if raw.is_empty() {
        return Err(PriceError::InvalidBook("empty tier condition".to_owned()));
    }
    for (prefix, op) in [
        ("<=", ConditionOp::Le),
        (">=", ConditionOp::Ge),
        ("==", ConditionOp::Eq),
        ("in[", ConditionOp::In),
        ("<", ConditionOp::Lt),
        (">", ConditionOp::Gt),
    ] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            if op == ConditionOp::In {
                let Some(inner) = rest.strip_suffix(']') else {
                    return Err(PriceError::InvalidBook(format!(
                        "invalid in[] condition {raw}"
                    )));
                };
                let mut list = Vec::new();
                for part in inner.split(',') {
                    if part.trim().is_empty() {
                        return Err(PriceError::InvalidBook(format!(
                            "invalid in[] condition {raw}"
                        )));
                    }
                    list.push(parse_atom(dimension, part)?);
                }
                if list.is_empty() {
                    return Err(PriceError::InvalidBook(format!(
                        "invalid in[] condition {raw}"
                    )));
                }
                let target = list[0].clone();
                return Ok(CompiledCondition {
                    dimension,
                    op,
                    target,
                    list,
                });
            }
            if matches!(
                op,
                ConditionOp::Le | ConditionOp::Lt | ConditionOp::Ge | ConditionOp::Gt
            ) && !dimension.is_numeric()
            {
                return Err(PriceError::InvalidBook(format!(
                    "relational operator not supported for {}",
                    dimension.as_str()
                )));
            }
            let target = parse_atom(dimension, rest)?;
            return Ok(CompiledCondition {
                dimension,
                op,
                target,
                list: Vec::new(),
            });
        }
    }
    if !dimension.is_numeric() && matches!(value, Value::String(_)) {
        let target = parse_atom(dimension, &raw)?;
        return Ok(CompiledCondition {
            dimension,
            op: ConditionOp::Eq,
            target,
            list: Vec::new(),
        });
    }
    let target = parse_atom(dimension, &raw)?;
    Ok(CompiledCondition {
        dimension,
        op: ConditionOp::Eq,
        target,
        list: Vec::new(),
    })
}

fn compile_level(value: &Value, keys: &mut BTreeSet<String>) -> Result<CompiledLevel, PriceError> {
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "tier level must be an object".to_owned(),
        ));
    };
    if let Some(key) = object
        .keys()
        .find(|key| !TIER_LEVEL_KEYS.contains(&key.as_str()))
    {
        return Err(PriceError::InvalidBook(format!(
            "unknown tier level field {key}"
        )));
    }
    let Some(key) = object.get("key").and_then(Value::as_str) else {
        return Err(PriceError::InvalidBook(
            "tier level requires key".to_owned(),
        ));
    };
    let key = key.trim();
    if key.is_empty() || key.len() > 64 {
        return Err(PriceError::InvalidBook("invalid tier level key".to_owned()));
    }
    if !keys.insert(key.to_owned()) {
        return Err(PriceError::InvalidBook(format!(
            "duplicate tier level key {key}"
        )));
    }
    let Some(when) = object.get("when").and_then(Value::as_object) else {
        return Err(PriceError::InvalidBook(format!(
            "tier level {key} requires when"
        )));
    };
    let mut conditions = Vec::new();
    for (dimension_key, condition_value) in when {
        let Some(dimension) = Dimension::parse(dimension_key) else {
            return Err(PriceError::InvalidBook(format!(
                "unknown tier dimension {dimension_key}"
            )));
        };
        conditions.push(parse_condition(dimension, condition_value)?);
    }
    Ok(CompiledLevel {
        key: key.to_owned(),
        conditions,
    })
}

/// 编译 tier_scheme：`{dimensions?, levels:[{key, when}]}`，非空时最后一个 level 必须为 `{}`。
pub fn compile_tier_scheme(value: &Value) -> Result<CompiledTierScheme, PriceError> {
    if value.is_null() {
        return Ok(CompiledTierScheme::default());
    }
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "tier_scheme must be an object".to_owned(),
        ));
    };
    if let Some(key) = object
        .keys()
        .find(|key| !TIER_TOP_KEYS.contains(&key.as_str()))
    {
        return Err(PriceError::InvalidBook(format!(
            "unknown tier_scheme field {key}"
        )));
    }
    let levels_value = object.get("levels");
    let levels: &[Value] = match levels_value {
        None | Some(Value::Null) => &[],
        Some(Value::Array(levels)) => levels.as_slice(),
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "tier_scheme.levels must be an array".to_owned(),
            ))
        }
    };
    let dimensions = compile_dimensions(object.get("dimensions"))?;
    let mut keys = BTreeSet::new();
    let mut compiled_levels = Vec::with_capacity(levels.len());
    for (index, level) in levels.iter().enumerate() {
        let compiled = compile_level(level, &mut keys)?;
        if index + 1 == levels.len() && !compiled.conditions.is_empty() {
            return Err(PriceError::InvalidBook(
                "last tier level must be default (when: {})".to_owned(),
            ));
        }
        compiled_levels.push(compiled);
    }
    Ok(CompiledTierScheme {
        dimensions,
        levels: compiled_levels,
    })
}

fn compare_numeric(actual: Rational, op: ConditionOp, target: i64) -> Result<bool, PriceError> {
    let target = Rational::from_int(target as i128);
    let ordering = actual.compare(target)?;
    Ok(match op {
        ConditionOp::Le => ordering != Ordering::Greater,
        ConditionOp::Lt => ordering == Ordering::Less,
        ConditionOp::Gt => ordering == Ordering::Greater,
        ConditionOp::Ge => ordering != Ordering::Less,
        ConditionOp::Eq => ordering == Ordering::Equal,
        ConditionOp::In => false,
    })
}

fn condition_matches(
    condition: &CompiledCondition,
    dims: &ResolvedDimensions,
) -> Result<bool, PriceError> {
    if condition.dimension.is_numeric() {
        let Some(actual) = dims.numeric(condition.dimension) else {
            return Ok(false);
        };
        if condition.op == ConditionOp::In {
            for atom in &condition.list {
                if let ConditionAtom::Int(target) = atom {
                    if actual.compare(Rational::from_int(*target as i128))? == Ordering::Equal {
                        return Ok(true);
                    }
                }
            }
            return Ok(false);
        }
        let ConditionAtom::Int(target) = condition.target else {
            return Ok(false);
        };
        return compare_numeric(actual, condition.op, target);
    }
    let Some(actual) = dims.text(condition.dimension) else {
        return Ok(false);
    };
    if condition.op == ConditionOp::In {
        for atom in &condition.list {
            if let ConditionAtom::Text(target) = atom {
                if actual == target {
                    return Ok(true);
                }
            }
        }
        return Ok(false);
    }
    let ConditionAtom::Text(target) = &condition.target else {
        return Ok(false);
    };
    Ok(match condition.op {
        ConditionOp::Eq => actual == target,
        _ => false,
    })
}

/// 选择档位：有序 first-match；无 levels 时返回 `default`。
pub(crate) fn select_level(
    scheme: &CompiledTierScheme,
    dims: &ResolvedDimensions,
) -> Result<(String, Option<usize>), PriceError> {
    if scheme.levels.is_empty() {
        return Ok(("default".to_owned(), None));
    }
    for (index, level) in scheme.levels.iter().enumerate() {
        let mut matched = true;
        for condition in &level.conditions {
            if !condition_matches(condition, dims)? {
                matched = false;
                break;
            }
        }
        if matched {
            return Ok((level.key.clone(), Some(index)));
        }
    }
    Err(PriceError::InvalidBook(
        "no tier level matched (missing default level)".to_owned(),
    ))
}
