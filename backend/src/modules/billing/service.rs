use crate::modules::billing::dto::{BillingPreviewRequest, BillingPreviewResponse, FxOverride};
use crate::modules::billing::error::BillingPreviewError;
use crate::modules::billing::repository;
use crate::modules::protocols::{mapping_protocol_code, protocol_is_valid, DEFAULT_PROTOCOL};
use crate::state::AppState;
use chrono::Utc;
use mf_billing::{
    compile_price_book, price, FxRate, FxSnapshot, HolidaySet, Meta, PriceBookConfig, PriceError,
    PriceInput, PriceItemConfig, Rate, UsageDoc,
};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::BTreeMap;

const DEFAULT_GROUP_BP: i32 = 10_000;
const DEFAULT_FX_MARKUP_BP: i64 = 200;
const MAX_FX_MARKUP_BP: i64 = 100_000;

pub struct BillingService {
    pool: PgPool,
}

fn price_map(
    value: &Value,
    field: &str,
    item_code: &str,
) -> Result<BTreeMap<String, i64>, BillingPreviewError> {
    if value.is_null() {
        return Ok(BTreeMap::new());
    }
    let Some(object) = value.as_object() else {
        return Err(BillingPreviewError::InvalidPriceBook(format!(
            "{item_code}.{field} must be an object"
        )));
    };
    let mut map = BTreeMap::new();
    for (key, price) in object {
        let Some(price) = price.as_i64() else {
            return Err(BillingPreviewError::InvalidPriceBook(format!(
                "{item_code}.{field}.{key} must be an integer"
            )));
        };
        map.insert(key.clone(), price);
    }
    Ok(map)
}

fn resolve_markup_bp(setting: Option<&Value>, currency: &str) -> i32 {
    let default_bp = setting
        .and_then(|value| value.get("default_bp"))
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_FX_MARKUP_BP)
        .clamp(0, MAX_FX_MARKUP_BP) as i32;
    setting
        .and_then(|value| value.get("by_currency"))
        .and_then(Value::as_object)
        .and_then(|map| map.get(currency))
        .and_then(Value::as_i64)
        .map(|bp| bp.clamp(0, MAX_FX_MARKUP_BP) as i32)
        .unwrap_or(default_bp)
}

fn currency_is_valid(currency: &str) -> bool {
    currency.len() == 3 && currency.chars().all(|ch| ch.is_ascii_uppercase())
}

fn normalize_protocol(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && protocol_is_valid(trimmed)).then_some(trimmed)
}

fn build_fx_override_rate(
    fx_override: &FxOverride,
    markup_setting: Option<&Value>,
) -> Result<(String, FxRate), BillingPreviewError> {
    if !currency_is_valid(&fx_override.currency) {
        return Err(BillingPreviewError::InvalidRequest);
    }
    let market = Rate::parse_json(&fx_override.market_rate)
        .map_err(|_| BillingPreviewError::InvalidRequest)?;
    let markup_bp = match fx_override.markup_bp {
        Some(bp) => {
            if !(0..=MAX_FX_MARKUP_BP as i32).contains(&bp) {
                return Err(BillingPreviewError::InvalidRequest);
            }
            bp
        }
        None => resolve_markup_bp(markup_setting, &fx_override.currency),
    };
    let rate = FxRate::new(market, markup_bp).map_err(map_price_error)?;
    Ok((
        fx_override.currency.clone(),
        rate.with_metadata(None, "override".to_owned(), None),
    ))
}

fn map_price_error(error: PriceError) -> BillingPreviewError {
    match error {
        PriceError::InvalidRequest(_) => BillingPreviewError::InvalidRequest,
        PriceError::Overflow => BillingPreviewError::Overflow,
        PriceError::MissingFx(currency) => BillingPreviewError::MissingFx(currency),
        PriceError::InvalidBook(message) if message.contains("mapping") => {
            BillingPreviewError::InvalidMapping(message)
        }
        PriceError::InvalidBook(message) => BillingPreviewError::InvalidPriceBook(message),
        PriceError::InvalidMapping(message) => BillingPreviewError::InvalidMapping(message),
    }
}

impl BillingService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.reader().clone(),
        }
    }

    /// 只读试算：读取 DB 组装价格表/映射/汇率/节假日/分组后调用 `mf_billing::price`，不写库不审计。
    pub async fn preview(
        &self,
        request: BillingPreviewRequest,
    ) -> Result<BillingPreviewResponse, BillingPreviewError> {
        if !request.usage.is_object() {
            return Err(BillingPreviewError::InvalidRequest);
        }
        if request
            .request
            .as_ref()
            .is_some_and(|value| !value.is_object() && !value.is_null())
        {
            return Err(BillingPreviewError::InvalidRequest);
        }
        if request
            .response
            .as_ref()
            .is_some_and(|value| !value.is_object() && !value.is_null())
        {
            return Err(BillingPreviewError::InvalidRequest);
        }
        let requested_protocol = match request.protocol.as_deref() {
            Some(raw) => Some(
                normalize_protocol(raw)
                    .ok_or(BillingPreviewError::InvalidRequest)?
                    .to_owned(),
            ),
            None => None,
        };
        if let Some(fx_override) = &request.fx_override {
            if !currency_is_valid(&fx_override.currency) {
                return Err(BillingPreviewError::InvalidRequest);
            }
            if let Some(bp) = fx_override.markup_bp {
                if !(0..=MAX_FX_MARKUP_BP as i32).contains(&bp) {
                    return Err(BillingPreviewError::InvalidRequest);
                }
            }
            Rate::parse_json(&fx_override.market_rate)
                .map_err(|_| BillingPreviewError::InvalidRequest)?;
        }

        let alias_name = repository::find_alias_name(&self.pool, request.alias_id)
            .await
            .map_err(BillingPreviewError::internal)?
            .ok_or(BillingPreviewError::AliasNotFound)?;
        let version_row = match request.version_id {
            Some(version_id) => {
                repository::find_version_by_id(&self.pool, request.alias_id, version_id)
                    .await
                    .map_err(BillingPreviewError::internal)?
            }
            None => repository::find_active_version(&self.pool, request.alias_id)
                .await
                .map_err(BillingPreviewError::internal)?,
        }
        .ok_or(BillingPreviewError::VersionNotFound)?;
        let price_row = repository::find_price_for_version(&self.pool, version_row.id)
            .await
            .map_err(BillingPreviewError::internal)?
            .ok_or(BillingPreviewError::PriceBookNotFound)?;
        let item_rows = repository::list_price_items(&self.pool, price_row.id)
            .await
            .map_err(BillingPreviewError::internal)?;

        let mut items = Vec::with_capacity(item_rows.len());
        for row in item_rows {
            let prices = price_map(&row.prices, "prices", &row.item_code)?;
            let cost_prices = price_map(&row.cost_prices, "cost_prices", &row.item_code)?;
            let cost_mapping = match &row.cost_mapping {
                Value::Null => None,
                Value::Object(map) if map.is_empty() => None,
                other if row.cost_mode == "mapped" => Some(other.clone()),
                _ => None,
            };
            items.push(PriceItemConfig {
                item_code: row.item_code,
                unit: row.unit,
                category: row.category,
                per_units: row.per_units,
                prices,
                cost_prices,
                cost_mode: row.cost_mode,
                cost_mapping,
                status: row.status,
            });
        }

        let protocol = match requested_protocol {
            Some(protocol) => protocol,
            None => repository::first_route_protocol(&self.pool, version_row.id)
                .await
                .map_err(BillingPreviewError::internal)?
                .unwrap_or_else(|| DEFAULT_PROTOCOL.to_owned()),
        };
        let mapping_protocol = mapping_protocol_code(&protocol)
            .map(str::to_owned)
            .unwrap_or_else(|| protocol.clone());
        let mapping_rows =
            repository::list_active_mappings(&self.pool, request.alias_id, &mapping_protocol)
                .await
                .map_err(BillingPreviewError::internal)?;
        let mut mappings = BTreeMap::new();
        for row in mapping_rows {
            // 查询按 is_alias 升序：先协议模板，后 alias 覆盖
            mappings.insert(row.item_code, row.config);
        }

        let config = PriceBookConfig {
            alias_id: Some(request.alias_id.to_string()),
            alias_name,
            currency: price_row.currency,
            tier_scheme: price_row.tier_scheme,
            schedule: price_row.schedule,
            items,
            mappings,
            config_revision: None,
        };
        let book = compile_price_book(&config).map_err(map_price_error)?;

        let markup_setting = repository::find_fx_markup_setting(&self.pool)
            .await
            .map_err(BillingPreviewError::internal)?;
        let mut fx = FxSnapshot::empty();
        for row in repository::list_current_fx(&self.pool)
            .await
            .map_err(BillingPreviewError::internal)?
        {
            let market = Rate::parse_decimal(&row.market_rate).map_err(map_price_error)?;
            let markup_bp = resolve_markup_bp(markup_setting.as_ref(), &row.base_currency);
            let rate = FxRate::new(market, markup_bp).map_err(map_price_error)?;
            fx.insert(
                row.base_currency,
                rate.with_metadata(
                    Some(row.id.to_string()),
                    row.source,
                    Some(row.fetched_at.fixed_offset()),
                ),
            );
        }
        if let Some(fx_override) = &request.fx_override {
            let (currency, rate) = build_fx_override_rate(fx_override, markup_setting.as_ref())?;
            fx.insert(currency, rate);
        }

        let group_bp = match request.group_id {
            Some(group_id) => repository::find_group_multiplier(&self.pool, group_id)
                .await
                .map_err(BillingPreviewError::internal)?
                .ok_or(BillingPreviewError::GroupNotFound)?,
            None => DEFAULT_GROUP_BP,
        };
        let holidays = HolidaySet::from_dates(
            repository::list_holiday_dates(&self.pool)
                .await
                .map_err(BillingPreviewError::internal)?,
        );
        let requested_at = request
            .requested_at
            .unwrap_or_else(|| Utc::now().fixed_offset());
        let doc = UsageDoc {
            usage: request.usage,
            request: request.request.unwrap_or_else(|| json!({})),
            response: request.response.unwrap_or_else(|| json!({})),
            meta: Meta::default(),
        };
        let charge = price(&PriceInput {
            doc: &doc,
            book: &book,
            fx: &fx,
            group_bp,
            channel_discount_bp: 10_000,
            sale_discount_source: "none",
            requested_at,
            holidays: &holidays,
        })
        .map_err(map_price_error)?;
        Ok(BillingPreviewResponse {
            protocol,
            version_id: version_row.id,
            version: version_row.version,
            level_key: charge.level_key.clone(),
            schedule_rule_key: charge.schedule_rule_key.clone(),
            mapping_misses: charge.mapping_misses.clone(),
            warnings: charge.warnings.clone(),
            charge,
        })
    }
}
