//! 内置维度解析：context / pixels / resolution / service_tier 及 tier_scheme.dimensions 覆盖。

use crate::mapping::{compile_path, resolve_value, value_to_rational, CompiledPath};
use crate::model::{PriceError, UsageDoc, MICRO_SCALE};
use crate::rational::Rational;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DIMENSION_SPEC_KEYS: [&str; 5] = ["mode", "path", "paths", "fallback", "items"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    Context,
    Pixels,
    Resolution,
    ServiceTier,
}

impl Dimension {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "context" => Some(Self::Context),
            "pixels" => Some(Self::Pixels),
            "resolution" => Some(Self::Resolution),
            "service_tier" => Some(Self::ServiceTier),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Pixels => "pixels",
            Self::Resolution => "resolution",
            Self::ServiceTier => "service_tier",
        }
    }

    pub fn is_numeric(self) -> bool {
        matches!(self, Self::Context | Self::Pixels)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DimensionMode {
    Path,
    Product,
    SumItems,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FallbackSpec {
    pub path: CompiledPath,
    pub multiplier: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DimensionSpec {
    pub mode: DimensionMode,
    pub paths: Vec<CompiledPath>,
    pub fallback: Option<FallbackSpec>,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DimensionOverrides {
    #[serde(default)]
    pub context: Option<DimensionSpec>,
    #[serde(default)]
    pub pixels: Option<DimensionSpec>,
    #[serde(default)]
    pub resolution: Option<DimensionSpec>,
    #[serde(default)]
    pub service_tier: Option<DimensionSpec>,
}

impl DimensionOverrides {
    pub fn get(&self, dimension: Dimension) -> Option<&DimensionSpec> {
        match dimension {
            Dimension::Context => self.context.as_ref(),
            Dimension::Pixels => self.pixels.as_ref(),
            Dimension::Resolution => self.resolution.as_ref(),
            Dimension::ServiceTier => self.service_tier.as_ref(),
        }
    }
}

fn compile_fallback(raw: &str) -> Result<FallbackSpec, PriceError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PriceError::InvalidBook(
            "dimension fallback must not be empty".to_owned(),
        ));
    }
    let (path_text, multiplier) = match trimmed.rsplit_once('*') {
        Some((path, multiplier)) => {
            let parsed = multiplier.trim().parse::<i64>().map_err(|_| {
                PriceError::InvalidBook(format!("invalid dimension fallback {raw}"))
            })?;
            if parsed < 0 {
                return Err(PriceError::InvalidBook(
                    "dimension fallback multiplier must be non-negative".to_owned(),
                ));
            }
            (path.trim(), parsed)
        }
        None => (trimmed, 1),
    };
    let path =
        compile_path(path_text).map_err(|error| PriceError::InvalidBook(error.to_string()))?;
    Ok(FallbackSpec { path, multiplier })
}

fn compile_dimension_spec(value: &Value) -> Result<DimensionSpec, PriceError> {
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "dimension spec must be an object".to_owned(),
        ));
    };
    if let Some(key) = object
        .keys()
        .find(|key| !DIMENSION_SPEC_KEYS.contains(&key.as_str()))
    {
        return Err(PriceError::InvalidBook(format!(
            "unknown dimension field {key}"
        )));
    }
    let mode = match object.get("mode").and_then(Value::as_str) {
        Some("path") => DimensionMode::Path,
        Some("product") => DimensionMode::Product,
        Some("sum_items") => DimensionMode::SumItems,
        _ => {
            return Err(PriceError::InvalidBook(
                "dimension mode must be path/product/sum_items".to_owned(),
            ))
        }
    };
    let mut paths = Vec::new();
    if let Some(path) = object.get("path") {
        let Some(path) = path.as_str() else {
            return Err(PriceError::InvalidBook(
                "dimension path must be a string".to_owned(),
            ));
        };
        paths.push(compile_path(path).map_err(|error| PriceError::InvalidBook(error.to_string()))?);
    }
    if let Some(path_values) = object.get("paths") {
        let Some(path_values) = path_values.as_array() else {
            return Err(PriceError::InvalidBook(
                "dimension paths must be an array".to_owned(),
            ));
        };
        if path_values.is_empty() {
            return Err(PriceError::InvalidBook(
                "dimension paths must not be empty".to_owned(),
            ));
        }
        for path in path_values {
            let Some(path) = path.as_str() else {
                return Err(PriceError::InvalidBook(
                    "dimension path must be a string".to_owned(),
                ));
            };
            paths.push(
                compile_path(path).map_err(|error| PriceError::InvalidBook(error.to_string()))?,
            );
        }
    }
    let mut items = Vec::new();
    if let Some(item_values) = object.get("items") {
        let Some(item_values) = item_values.as_array() else {
            return Err(PriceError::InvalidBook(
                "dimension items must be an array".to_owned(),
            ));
        };
        for item in item_values {
            match item.as_str() {
                Some(code) if !code.is_empty() => items.push(code.to_owned()),
                _ => {
                    return Err(PriceError::InvalidBook(
                        "dimension items must be non-empty strings".to_owned(),
                    ))
                }
            }
        }
    }
    match mode {
        DimensionMode::Path if paths.is_empty() => {
            return Err(PriceError::InvalidBook(
                "path dimension requires path or paths".to_owned(),
            ))
        }
        DimensionMode::Product if paths.len() < 2 => {
            return Err(PriceError::InvalidBook(
                "product dimension requires two paths".to_owned(),
            ))
        }
        _ => {}
    }
    let fallback = match object.get("fallback") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(compile_fallback(raw)?),
        Some(_) => {
            return Err(PriceError::InvalidBook(
                "dimension fallback must be a string".to_owned(),
            ))
        }
    };
    Ok(DimensionSpec {
        mode,
        paths,
        fallback,
        items,
    })
}

/// 编译 tier_scheme.dimensions（缺省/空对象为空覆盖）。
pub fn compile_dimensions(value: Option<&Value>) -> Result<DimensionOverrides, PriceError> {
    let Some(value) = value else {
        return Ok(DimensionOverrides::default());
    };
    if value.is_null() {
        return Ok(DimensionOverrides::default());
    }
    let Some(object) = value.as_object() else {
        return Err(PriceError::InvalidBook(
            "dimensions must be an object".to_owned(),
        ));
    };
    let mut overrides = DimensionOverrides::default();
    for (key, spec_value) in object {
        let Some(dimension) = Dimension::parse(key) else {
            return Err(PriceError::InvalidBook(format!("unknown dimension {key}")));
        };
        let spec = compile_dimension_spec(spec_value)?;
        match dimension {
            Dimension::Context => overrides.context = Some(spec),
            Dimension::Pixels => overrides.pixels = Some(spec),
            Dimension::Resolution => overrides.resolution = Some(spec),
            Dimension::ServiceTier => overrides.service_tier = Some(spec),
        }
    }
    Ok(overrides)
}

#[derive(Clone, Debug)]
pub(crate) struct DimensionItem<'a> {
    pub item_code: &'a str,
    pub unit: &'a str,
    pub category: &'a str,
    pub qty_micro: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResolvedDimensions {
    pub(crate) context: Rational,
    pub(crate) pixels: Rational,
    pub(crate) resolution: String,
    pub(crate) service_tier: String,
}

impl ResolvedDimensions {
    pub(crate) fn numeric(&self, dimension: Dimension) -> Option<Rational> {
        match dimension {
            Dimension::Context => Some(self.context),
            Dimension::Pixels => Some(self.pixels),
            Dimension::Resolution | Dimension::ServiceTier => None,
        }
    }

    pub(crate) fn text(&self, dimension: Dimension) -> Option<&str> {
        match dimension {
            Dimension::Resolution => Some(&self.resolution),
            Dimension::ServiceTier => Some(&self.service_tier),
            Dimension::Context | Dimension::Pixels => None,
        }
    }
}

fn is_context_item(item: &DimensionItem<'_>) -> bool {
    item.unit == "token" && matches!(item.category, "input" | "cache")
}

fn sum_items(items: &[DimensionItem<'_>], codes: &[String], context_default: bool) -> Rational {
    let mut total: i128 = 0;
    for item in items {
        let include = if codes.is_empty() {
            context_default && is_context_item(item)
        } else {
            codes.iter().any(|code| code == item.item_code)
        };
        if include {
            total += item.qty_micro as i128;
        }
    }
    Rational::from_int(total)
        .div(Rational::from_int(MICRO_SCALE as i128))
        .unwrap_or_else(|_| Rational::from_int(0))
}

fn default_context(items: &[DimensionItem<'_>]) -> Rational {
    sum_items(items, &[], true)
}

fn number_field(value: &Value, key: &str) -> Option<Rational> {
    value.get(key).and_then(value_to_rational)
}

fn default_pixels(doc: &UsageDoc) -> Rational {
    let response = &doc.response;
    if let (Some(width), Some(height)) = (
        number_field(response, "width"),
        number_field(response, "height"),
    ) {
        if let Ok(product) = width.mul(height) {
            return product;
        }
    }
    let request = &doc.request;
    if let (Some(width), Some(height)) = (
        number_field(request, "width"),
        number_field(request, "height"),
    ) {
        if let Ok(product) = width.mul(height) {
            return product;
        }
    }
    if let Some(tokens) = number_field(&doc.usage, "output_tokens") {
        if let Ok(scaled) = tokens.mul(Rational::from_int(256)) {
            return scaled;
        }
    }
    Rational::from_int(0)
}

fn read_string_field(value: &Value, key: &str) -> Option<String> {
    match value.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn default_resolution(doc: &UsageDoc) -> String {
    read_string_field(&doc.request, "resolution")
        .or_else(|| read_string_field(&doc.response, "resolution"))
        .unwrap_or_default()
        .to_ascii_uppercase()
}

fn default_service_tier(doc: &UsageDoc) -> String {
    read_string_field(&doc.usage, "service_tier")
        .or_else(|| read_string_field(&doc.request, "service_tier"))
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn eval_fallback_numeric(fallback: &FallbackSpec, doc: &UsageDoc) -> Rational {
    let Some(value) = resolve_value(&fallback.path, doc) else {
        return Rational::from_int(0);
    };
    let Some(base) = value_to_rational(&value) else {
        return Rational::from_int(0);
    };
    base.mul(Rational::from_int(fallback.multiplier as i128))
        .unwrap_or_else(|_| Rational::from_int(0))
}

fn eval_spec_numeric(
    spec: &DimensionSpec,
    doc: &UsageDoc,
    items: &[DimensionItem<'_>],
    default_value: Rational,
) -> Rational {
    match spec.mode {
        DimensionMode::Path => {
            for path in &spec.paths {
                if let Some(value) = resolve_value(path, doc) {
                    if let Some(number) = value_to_rational(&value) {
                        return number;
                    }
                }
            }
            match &spec.fallback {
                Some(fallback) => eval_fallback_numeric(fallback, doc),
                None => Rational::from_int(0),
            }
        }
        DimensionMode::Product => {
            let first = spec
                .paths
                .first()
                .and_then(|path| resolve_value(path, doc))
                .and_then(|value| value_to_rational(&value));
            let second = spec
                .paths
                .get(1)
                .and_then(|path| resolve_value(path, doc))
                .and_then(|value| value_to_rational(&value));
            if let (Some(a), Some(b)) = (first, second) {
                if let Ok(product) = a.mul(b) {
                    return product;
                }
            }
            match &spec.fallback {
                Some(fallback) => eval_fallback_numeric(fallback, doc),
                None => Rational::from_int(0),
            }
        }
        DimensionMode::SumItems => {
            if spec.items.is_empty() {
                if default_value.is_zero() {
                    default_context(items)
                } else {
                    default_value
                }
            } else {
                sum_items(items, &spec.items, false)
            }
        }
    }
}

fn eval_spec_text(
    spec: &DimensionSpec,
    doc: &UsageDoc,
    items: &[DimensionItem<'_>],
    normalize: fn(String) -> String,
) -> String {
    if spec.mode == DimensionMode::Path {
        for path in &spec.paths {
            if let Some(value) = resolve_value(path, doc) {
                match &value {
                    Value::String(text) if !text.trim().is_empty() => {
                        return normalize(text.trim().to_owned())
                    }
                    Value::Number(number) => return normalize(number.to_string()),
                    _ => {}
                }
            }
        }
        if let Some(fallback) = &spec.fallback {
            if let Some(value) = resolve_value(&fallback.path, doc) {
                let text = match &value {
                    Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
                    Value::Number(number) => Some(number.to_string()),
                    _ => None,
                };
                if let Some(text) = text {
                    return normalize(text);
                }
            }
        }
        return String::new();
    }
    let numeric = eval_spec_numeric(spec, doc, items, Rational::from_int(0));
    normalize(numeric.format_decimal())
}

/// 解析本次请求的全部维度值。
pub(crate) fn resolve_dimensions(
    doc: &UsageDoc,
    items: &[DimensionItem<'_>],
    overrides: &DimensionOverrides,
) -> ResolvedDimensions {
    let context = match &overrides.context {
        Some(spec) => eval_spec_numeric(spec, doc, items, default_context(items)),
        None => default_context(items),
    };
    let pixels = match &overrides.pixels {
        Some(spec) => eval_spec_numeric(spec, doc, items, Rational::from_int(0)),
        None => default_pixels(doc),
    };
    let resolution = match &overrides.resolution {
        Some(spec) => eval_spec_text(spec, doc, items, |value| value.to_ascii_uppercase()),
        None => default_resolution(doc),
    };
    let service_tier = match &overrides.service_tier {
        Some(spec) => eval_spec_text(spec, doc, items, |value| value.to_ascii_lowercase()),
        None => default_service_tier(doc),
    };
    ResolvedDimensions {
        context,
        pixels,
        resolution,
        service_tier,
    }
}
