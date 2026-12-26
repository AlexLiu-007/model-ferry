//! 用量映射：编译为 AST 并在 UsageDoc 上求值（无 JSONPath 解析、无正则）。

use crate::model::{PriceError, UsageDoc, MAX_QTY_MICRO};
use crate::rational::Rational;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use thiserror::Error;

const ALLOWED_TOP_KEYS: [&str; 7] = [
    "sources",
    "array",
    "scale_num",
    "scale_den",
    "clamp_min",
    "constant",
    "optional",
];
const ALLOWED_SOURCE_KEYS: [&str; 7] = [
    "path",
    "paths",
    "sign",
    "scale_num",
    "scale_den",
    "array",
    "optional",
];
const ALLOWED_ARRAY_KEYS: [&str; 4] = ["path", "where", "value_field", "agg"];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CompileError {
    #[error("invalid mapping shape: {0}")]
    InvalidShape(String),
    #[error("invalid mapping path: {0}")]
    InvalidPath(String),
    #[error("invalid mapping number: {0}")]
    InvalidNumber(String),
}

impl From<CompileError> for PriceError {
    fn from(error: CompileError) -> Self {
        PriceError::InvalidMapping(error.to_string())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PathScope {
    Usage,
    Request,
    Response,
    Meta,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompiledPath {
    pub scope: PathScope,
    pub segments: Vec<PathSegment>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArrayAgg {
    Sum,
    First,
    Last,
    Count,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TermValue {
    Paths {
        paths: Vec<CompiledPath>,
    },
    Array {
        path: CompiledPath,
        filter: Vec<(String, Value)>,
        value_field: Option<String>,
        agg: ArrayAgg,
    },
    Constant {
        numerator: i64,
        denominator: i64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompiledTerm {
    pub sign: i8,
    pub scale_num: i64,
    pub scale_den: i64,
    /// 可选来源：路径缺失时按 0 计且不算 `mapping_miss`（REQ-048）。
    #[serde(default)]
    pub optional: bool,
    pub value: TermValue,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompiledExpr {
    pub terms: Vec<CompiledTerm>,
    pub scale_num: i64,
    pub scale_den: i64,
    pub clamp_min: i64,
    /// 无映射：数量恒为 0 且始终标记 mapping_miss。
    #[serde(default)]
    pub always_missing: bool,
}

impl CompiledExpr {
    pub(crate) fn missing_always() -> Self {
        Self {
            terms: Vec::new(),
            scale_num: 1,
            scale_den: 1,
            clamp_min: 0,
            always_missing: true,
        }
    }
}

fn positive_i64(value: &Value) -> Result<i64, CompileError> {
    let parsed = value
        .as_i64()
        .ok_or_else(|| CompileError::InvalidNumber(value.to_string()))?;
    if parsed <= 0 {
        return Err(CompileError::InvalidNumber(value.to_string()));
    }
    Ok(parsed)
}

fn non_negative_i64(value: &Value) -> Result<i64, CompileError> {
    let parsed = value
        .as_i64()
        .ok_or_else(|| CompileError::InvalidNumber(value.to_string()))?;
    if parsed < 0 {
        return Err(CompileError::InvalidNumber(value.to_string()));
    }
    Ok(parsed)
}

fn only_keys(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), CompileError> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(CompileError::InvalidShape(format!("unknown field {key}")));
    }
    Ok(())
}

/// 编译映射路径：`usage.`/`request.`/`response.`/`meta.` 前缀 + 点分字段 + `[n]` 数组索引。
pub fn compile_path(raw: &str) -> Result<CompiledPath, CompileError> {
    if raw.is_empty() || raw.len() > 256 || raw.trim() != raw {
        return Err(CompileError::InvalidPath(raw.to_owned()));
    }
    let (scope_text, rest) = match raw.split_once('.') {
        Some((scope, rest)) => (scope, Some(rest)),
        None => (raw, None),
    };
    let scope = match scope_text {
        "usage" => PathScope::Usage,
        "request" => PathScope::Request,
        "response" => PathScope::Response,
        "meta" => PathScope::Meta,
        _ => return Err(CompileError::InvalidPath(raw.to_owned())),
    };
    let mut segments = Vec::new();
    if let Some(rest) = rest {
        for part in rest.split('.') {
            if part.is_empty() {
                return Err(CompileError::InvalidPath(raw.to_owned()));
            }
            let bracket = part.find('[').unwrap_or(part.len());
            let key = &part[..bracket];
            if !key.is_empty() {
                if !key
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                {
                    return Err(CompileError::InvalidPath(raw.to_owned()));
                }
                segments.push(PathSegment::Key(key.to_owned()));
            }
            let mut tail = &part[bracket..];
            while !tail.is_empty() {
                let Some(inner) = tail.strip_prefix('[') else {
                    return Err(CompileError::InvalidPath(raw.to_owned()));
                };
                let Some(end) = inner.find(']') else {
                    return Err(CompileError::InvalidPath(raw.to_owned()));
                };
                let index = inner[..end]
                    .parse::<usize>()
                    .map_err(|_| CompileError::InvalidPath(raw.to_owned()))?;
                segments.push(PathSegment::Index(index));
                tail = &inner[end + 1..];
            }
        }
    }
    if segments.is_empty() && rest.is_none() {
        // 允许作用域根路径（例如 meta），求值时按非数值处理
    }
    Ok(CompiledPath { scope, segments })
}

fn compile_paths_from_object(
    object: &Map<String, Value>,
    field: &str,
) -> Result<Option<Vec<CompiledPath>>, CompileError> {
    if let Some(path) = object.get("path") {
        let Some(path) = path.as_str() else {
            return Err(CompileError::InvalidPath(path.to_string()));
        };
        return Ok(Some(vec![compile_path(path)?]));
    }
    if let Some(paths) = object.get("paths") {
        let Some(paths) = paths.as_array() else {
            return Err(CompileError::InvalidShape(format!(
                "{field} must be an array"
            )));
        };
        if paths.is_empty() {
            return Err(CompileError::InvalidShape(format!(
                "{field} must not be empty"
            )));
        }
        let mut compiled = Vec::with_capacity(paths.len());
        for path in paths {
            let Some(path) = path.as_str() else {
                return Err(CompileError::InvalidPath(path.to_string()));
            };
            compiled.push(compile_path(path)?);
        }
        return Ok(Some(compiled));
    }
    Ok(None)
}

fn compile_array(value: &Value) -> Result<CompiledTerm, CompileError> {
    let Some(object) = value.as_object() else {
        return Err(CompileError::InvalidShape(
            "array must be an object".to_owned(),
        ));
    };
    only_keys(object, &ALLOWED_ARRAY_KEYS)?;
    let Some(path) = object.get("path").and_then(Value::as_str) else {
        return Err(CompileError::InvalidPath("array.path missing".to_owned()));
    };
    let path = compile_path(path)?;
    let mut filter = BTreeMap::new();
    if let Some(where_value) = object.get("where") {
        let Some(where_object) = where_value.as_object() else {
            return Err(CompileError::InvalidShape(
                "array.where must be an object".to_owned(),
            ));
        };
        for (key, expected) in where_object {
            if !(expected.is_string() || expected.is_number() || expected.is_boolean()) {
                return Err(CompileError::InvalidShape(
                    "array.where values must be scalar".to_owned(),
                ));
            }
            filter.insert(key.clone(), expected.clone());
        }
    }
    let value_field = match object.get("value_field") {
        None | Some(Value::Null) => None,
        Some(Value::String(field)) if !field.is_empty() && field.len() <= 128 => {
            Some(field.clone())
        }
        Some(_) => {
            return Err(CompileError::InvalidShape(
                "array.value_field invalid".to_owned(),
            ))
        }
    };
    let agg = match object.get("agg") {
        None | Some(Value::Null) => ArrayAgg::Sum,
        Some(Value::String(agg)) => match agg.as_str() {
            "sum" => ArrayAgg::Sum,
            "first" => ArrayAgg::First,
            "last" => ArrayAgg::Last,
            "count" => ArrayAgg::Count,
            _ => return Err(CompileError::InvalidShape(format!("unsupported agg {agg}"))),
        },
        Some(_) => {
            return Err(CompileError::InvalidShape(
                "array.agg must be a string".to_owned(),
            ))
        }
    };
    Ok(CompiledTerm {
        sign: 1,
        scale_num: 1,
        scale_den: 1,
        optional: false,
        value: TermValue::Array {
            path,
            filter: filter.into_iter().collect(),
            value_field,
            agg,
        },
    })
}

fn compile_constant(value: &Value) -> Result<CompiledTerm, CompileError> {
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        _ => {
            return Err(CompileError::InvalidNumber(value.to_string()));
        }
    };
    let rational =
        Rational::parse_decimal(&text).ok_or_else(|| CompileError::InvalidNumber(text.clone()))?;
    if rational.is_negative() {
        return Err(CompileError::InvalidNumber(text));
    }
    let numerator = i64::try_from(rational.num)
        .map_err(|_| CompileError::InvalidNumber("constant overflow".to_owned()))?;
    let denominator = i64::try_from(rational.den)
        .map_err(|_| CompileError::InvalidNumber("constant overflow".to_owned()))?;
    Ok(CompiledTerm {
        sign: 1,
        scale_num: 1,
        scale_den: 1,
        optional: false,
        value: TermValue::Constant {
            numerator,
            denominator,
        },
    })
}

fn compile_source(value: &Value) -> Result<Vec<CompiledTerm>, CompileError> {
    let Some(object) = value.as_object() else {
        return Err(CompileError::InvalidShape(
            "source must be an object".to_owned(),
        ));
    };
    only_keys(object, &ALLOWED_SOURCE_KEYS)?;
    let sign = match object.get("sign") {
        None | Some(Value::Null) => 1i8,
        Some(value) => match value.as_i64() {
            Some(1) => 1,
            Some(-1) => -1,
            _ => {
                return Err(CompileError::InvalidNumber(
                    "sign must be 1 or -1".to_owned(),
                ))
            }
        },
    };
    let scale_num = match object.get("scale_num") {
        None | Some(Value::Null) => 1,
        Some(value) => positive_i64(value)?,
    };
    let scale_den = match object.get("scale_den") {
        None | Some(Value::Null) => 1,
        Some(value) => positive_i64(value)?,
    };
    let optional = match object.get("optional") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            return Err(CompileError::InvalidShape(
                "source.optional must be a bool".to_owned(),
            ))
        }
    };
    let mut terms = Vec::new();
    let paths = compile_paths_from_object(object, "paths")?;
    if let Some(paths) = paths {
        terms.push(CompiledTerm {
            sign,
            scale_num,
            scale_den,
            optional,
            value: TermValue::Paths { paths },
        });
    }
    if let Some(array) = object.get("array") {
        let mut term = compile_array(array)?;
        term.sign = sign;
        term.scale_num = scale_num;
        term.scale_den = scale_den;
        term.optional = optional;
        terms.push(term);
    }
    if terms.is_empty() {
        return Err(CompileError::InvalidShape(
            "source requires path/paths or array".to_owned(),
        ));
    }
    if terms.len() > 1 {
        return Err(CompileError::InvalidShape(
            "source cannot combine path/paths and array".to_owned(),
        ));
    }
    Ok(terms)
}

/// 编译映射配置：简写字符串路径或完整对象（sources/array/constant/scale/clamp_min）。
pub fn compile_mapping(config: &Value) -> Result<CompiledExpr, CompileError> {
    match config {
        Value::String(path) => Ok(CompiledExpr {
            terms: vec![CompiledTerm {
                sign: 1,
                scale_num: 1,
                scale_den: 1,
                optional: false,
                value: TermValue::Paths {
                    paths: vec![compile_path(path)?],
                },
            }],
            scale_num: 1,
            scale_den: 1,
            clamp_min: 0,
            always_missing: false,
        }),
        Value::Object(object) => {
            only_keys(object, &ALLOWED_TOP_KEYS)?;
            if object.is_empty() {
                return Err(CompileError::InvalidShape(
                    "mapping config must not be empty".to_owned(),
                ));
            }
            let mut terms = Vec::new();
            if let Some(sources) = object.get("sources") {
                let Some(sources) = sources.as_array() else {
                    return Err(CompileError::InvalidShape(
                        "sources must be an array".to_owned(),
                    ));
                };
                if sources.is_empty() {
                    return Err(CompileError::InvalidShape(
                        "sources must not be empty".to_owned(),
                    ));
                }
                for source in sources {
                    terms.extend(compile_source(source)?);
                }
            }
            if let Some(array) = object.get("array") {
                terms.push(compile_array(array)?);
            }
            if let Some(constant) = object.get("constant") {
                terms.push(compile_constant(constant)?);
            }
            if terms.is_empty() {
                return Err(CompileError::InvalidShape(
                    "mapping requires sources, array or constant".to_owned(),
                ));
            }
            let optional = match object.get("optional") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(value)) => *value,
                Some(_) => {
                    return Err(CompileError::InvalidShape(
                        "mapping optional must be a bool".to_owned(),
                    ))
                }
            };
            if optional {
                for term in &mut terms {
                    term.optional = true;
                }
            }
            let scale_num = match object.get("scale_num") {
                None | Some(Value::Null) => 1,
                Some(value) => positive_i64(value)?,
            };
            let scale_den = match object.get("scale_den") {
                None | Some(Value::Null) => 1,
                Some(value) => positive_i64(value)?,
            };
            let clamp_min = match object.get("clamp_min") {
                None | Some(Value::Null) => 0,
                Some(value) => non_negative_i64(value)?,
            };
            Ok(CompiledExpr {
                terms,
                scale_num,
                scale_den,
                clamp_min,
                always_missing: false,
            })
        }
        _ => Err(CompileError::InvalidShape(
            "mapping must be a path string or object".to_owned(),
        )),
    }
}

enum ResolvedValue<'a> {
    Borrowed(&'a Value),
    Owned(Value),
}

impl ResolvedValue<'_> {
    fn as_ref(&self) -> &Value {
        match self {
            ResolvedValue::Borrowed(value) => value,
            ResolvedValue::Owned(value) => value,
        }
    }
}

fn navigate<'a>(root: &'a Value, segments: &[PathSegment]) -> Option<&'a Value> {
    let mut current = root;
    for segment in segments {
        current = match segment {
            PathSegment::Key(key) => match current {
                Value::Object(map) => map.get(key)?,
                _ => return None,
            },
            PathSegment::Index(index) => match current {
                Value::Array(items) => items.get(*index)?,
                _ => return None,
            },
        };
    }
    if current.is_null() {
        None
    } else {
        Some(current)
    }
}

fn resolve_path<'a>(path: &CompiledPath, doc: &'a UsageDoc) -> Option<ResolvedValue<'a>> {
    match path.scope {
        PathScope::Usage => navigate(&doc.usage, &path.segments).map(ResolvedValue::Borrowed),
        PathScope::Request => navigate(&doc.request, &path.segments).map(ResolvedValue::Borrowed),
        PathScope::Response => navigate(&doc.response, &path.segments).map(ResolvedValue::Borrowed),
        PathScope::Meta => {
            if path.segments.len() == 1 {
                if let PathSegment::Key(key) = &path.segments[0] {
                    return doc.meta.field(key).map(ResolvedValue::Owned);
                }
            }
            let value = serde_json::to_value(&doc.meta).ok()?;
            navigate(&value, &path.segments)
                .cloned()
                .map(ResolvedValue::Owned)
        }
    }
}

pub(crate) fn value_to_rational(value: &Value) -> Option<Rational> {
    match value {
        Value::Number(number) => Rational::parse_decimal(&number.to_string()),
        _ => None,
    }
}

pub(crate) fn resolve_value(path: &CompiledPath, doc: &UsageDoc) -> Option<Value> {
    resolve_path(path, doc).map(|resolved| resolved.as_ref().clone())
}

fn eval_term(term: &CompiledTerm, doc: &UsageDoc) -> Result<(Rational, bool), PriceError> {
    match &term.value {
        TermValue::Paths { paths } => {
            for path in paths {
                if let Some(resolved) = resolve_path(path, doc) {
                    if let Some(value) = value_to_rational(resolved.as_ref()) {
                        return Ok((value, false));
                    }
                }
            }
            Ok((Rational::from_int(0), true))
        }
        TermValue::Array {
            path,
            filter,
            value_field,
            agg,
        } => {
            let Some(resolved) = resolve_path(path, doc) else {
                return Ok((Rational::from_int(0), true));
            };
            let Value::Array(items) = resolved.as_ref() else {
                return Ok((Rational::from_int(0), true));
            };
            let mut count: i128 = 0;
            let mut values: Vec<Rational> = Vec::new();
            for item in items {
                let matches = if filter.is_empty() {
                    true
                } else {
                    match item.as_object() {
                        Some(object) => filter
                            .iter()
                            .all(|(key, expected)| object.get(key) == Some(expected)),
                        None => false,
                    }
                };
                if !matches {
                    continue;
                }
                count += 1;
                if matches!(agg, ArrayAgg::Count) {
                    continue;
                }
                let candidate = match value_field {
                    Some(field) => item.get(field.as_str()),
                    None => Some(item),
                };
                if let Some(candidate) = candidate {
                    if let Some(value) = value_to_rational(candidate) {
                        values.push(value);
                    }
                }
            }
            let result = match agg {
                ArrayAgg::Count => Rational::from_int(count),
                ArrayAgg::Sum => {
                    let mut total = Rational::from_int(0);
                    for value in values {
                        total = total.add(value)?;
                    }
                    total
                }
                ArrayAgg::First => values
                    .first()
                    .copied()
                    .unwrap_or_else(|| Rational::from_int(0)),
                ArrayAgg::Last => values
                    .last()
                    .copied()
                    .unwrap_or_else(|| Rational::from_int(0)),
            };
            Ok((result, false))
        }
        TermValue::Constant {
            numerator,
            denominator,
        } => Ok((
            Rational::new(*numerator as i128, *denominator as i128)?,
            false,
        )),
    }
}

/// 求值得到原始有理数（未乘 1e6）与是否映射缺失。
pub(crate) fn eval_rational(
    expr: &CompiledExpr,
    doc: &UsageDoc,
) -> Result<(Rational, bool), PriceError> {
    if expr.always_missing {
        return Ok((Rational::from_int(0), true));
    }
    let mut total = Rational::from_int(0);
    let mut missing = false;
    for term in &expr.terms {
        let (value, term_missing) = eval_term(term, doc)?;
        missing |= term_missing && !term.optional;
        let signed = Rational::from_int(term.sign as i128)
            .mul(value)?
            .mul(Rational::from_int(term.scale_num as i128))?
            .div(Rational::from_int(term.scale_den as i128))?;
        total = total.add(signed)?;
    }
    total = total
        .mul(Rational::from_int(expr.scale_num as i128))?
        .div(Rational::from_int(expr.scale_den as i128))?;
    let clamp = Rational::from_int(expr.clamp_min as i128);
    if total.compare(clamp)? == std::cmp::Ordering::Less {
        total = clamp;
    }
    Ok((total, missing))
}

/// 求值映射为 micro 单位数量（数量 ×1e6，round_half_up，clamp ≥0）与 mapping_miss。
pub fn eval_micro(expr: &CompiledExpr, doc: &UsageDoc) -> Result<(i64, bool), PriceError> {
    let (value, missing) = eval_rational(expr, doc)?;
    let micro = value
        .mul(Rational::from_int(crate::model::MICRO_SCALE as i128))?
        .round_half_up()?;
    let micro = i64::try_from(micro).map_err(|_| PriceError::Overflow)?;
    if micro < 0 {
        return Err(PriceError::InvalidRequest(
            "negative mapped quantity".to_owned(),
        ));
    }
    if micro > MAX_QTY_MICRO {
        return Err(PriceError::Overflow);
    }
    Ok((micro, missing))
}
