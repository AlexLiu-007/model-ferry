//! 汇率抓取、手动覆盖、设置重算、revision 递增与 Redis 通知（REQ-038 §2.3）。

use crate::modules::settings::dto::{
    DEFAULT_FX_PROVIDER_URL, DEFAULT_FX_REFRESH_SECONDS, DEFAULT_FX_STALE_SECONDS,
    KEY_FX_MANUAL_RATES, KEY_FX_MARKUP, KEY_FX_PROVIDER_URL, KEY_FX_REFRESH_SECONDS,
    KEY_FX_STALE_SECONDS, MAX_FX_MARKUP_BP,
};
use chrono::{DateTime, Utc};
use mf_billing::model::RATE_SCALE;
use mf_billing::{FxRate, Rate};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use uuid::Uuid;

use crate::worker::redis_util;

pub const FX_CURRENT_KEY: &str = "mf-fx:current";
pub const CFG_REV_CHANNEL: &str = "mf-cfg:rev";
const DEFAULT_MARKUP_BP: i64 = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxMarkup {
    pub default_bp: i64,
    pub by_currency: BTreeMap<String, i64>,
}

impl FxMarkup {
    pub fn bp_for(&self, currency: &str) -> i32 {
        self.by_currency
            .get(currency)
            .copied()
            .unwrap_or(self.default_bp)
            .clamp(0, MAX_FX_MARKUP_BP) as i32
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxSettings {
    pub provider_url: String,
    pub refresh_seconds: i64,
    pub stale_seconds: i64,
    pub markup: FxMarkup,
    pub manual_rates: BTreeMap<String, Rate>,
}

impl FxSettings {
    pub async fn load(pool: &PgPool) -> Result<Self, sqlx::Error> {
        let keys: Vec<String> = [
            KEY_FX_MARKUP,
            KEY_FX_PROVIDER_URL,
            KEY_FX_REFRESH_SECONDS,
            KEY_FX_STALE_SECONDS,
            KEY_FX_MANUAL_RATES,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let rows: Vec<(String, Value)> =
            sqlx::query_as("SELECT key, value FROM system_settings WHERE key = ANY($1)")
                .bind(&keys)
                .fetch_all(pool)
                .await?;
        let mut map = BTreeMap::new();
        for (key, value) in rows {
            map.insert(key, value);
        }
        Ok(Self::from_values(&map))
    }

    pub fn from_values(map: &BTreeMap<String, Value>) -> Self {
        let provider_url = match map.get(KEY_FX_PROVIDER_URL) {
            Some(Value::String(text)) => text.trim().to_owned(),
            Some(_) => DEFAULT_FX_PROVIDER_URL.to_owned(),
            None => DEFAULT_FX_PROVIDER_URL.to_owned(),
        };
        let refresh_seconds = map
            .get(KEY_FX_REFRESH_SECONDS)
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_FX_REFRESH_SECONDS)
            .max(0);
        let stale_seconds = map
            .get(KEY_FX_STALE_SECONDS)
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_FX_STALE_SECONDS)
            .max(0);

        let mut default_bp = DEFAULT_MARKUP_BP;
        let mut by_currency = BTreeMap::new();
        if let Some(value) = map.get(KEY_FX_MARKUP) {
            if let Some(object) = value.as_object() {
                if let Some(bp) = object.get("default_bp").and_then(Value::as_i64) {
                    default_bp = bp.clamp(0, MAX_FX_MARKUP_BP);
                }
                if let Some(currencies) = object.get("by_currency").and_then(Value::as_object) {
                    for (currency, bp) in currencies {
                        if let Some(bp) = bp.as_i64() {
                            by_currency.insert(
                                currency.trim().to_ascii_uppercase(),
                                bp.clamp(0, MAX_FX_MARKUP_BP),
                            );
                        }
                    }
                }
            }
        }

        let mut manual_rates = BTreeMap::new();
        if let Some(object) = map.get(KEY_FX_MANUAL_RATES).and_then(Value::as_object) {
            for (currency, raw) in object {
                let currency = currency.trim().to_ascii_uppercase();
                if currency.len() != 3 || !currency.chars().all(|ch| ch.is_ascii_alphabetic()) {
                    continue;
                }
                match Rate::parse_json(raw) {
                    Ok(rate) => {
                        manual_rates.insert(currency, rate);
                    }
                    Err(err) => {
                        tracing::warn!(
                            currency = %currency,
                            error = %err,
                            "ignoring invalid fx_manual_rates entry"
                        );
                    }
                }
            }
        }

        Self {
            provider_url,
            refresh_seconds,
            stale_seconds,
            markup: FxMarkup {
                default_bp,
                by_currency,
            },
            manual_rates,
        }
    }

    pub fn signature(&self) -> String {
        let by_currency: Vec<String> = self
            .markup
            .by_currency
            .iter()
            .map(|(currency, bp)| format!("{currency}={bp}"))
            .collect();
        let manual: Vec<String> = self
            .manual_rates
            .iter()
            .map(|(currency, rate)| format!("{currency}={}", rate.format_decimal()))
            .collect();
        format!(
            "default_bp={};by_currency=[{}];manual=[{}]",
            self.markup.default_bp,
            by_currency.join(","),
            manual.join(",")
        )
    }
}

#[derive(Clone, Debug, sqlx::FromRow)]
struct LatestRateRow {
    base_currency: String,
    market_rate: String,
    markup_bp: i32,
    effective_rate: String,
    source: String,
}

#[derive(Clone, Debug)]
struct FxWriteRow {
    base_currency: String,
    market_rate: String,
    markup_bp: i32,
    effective_rate: String,
    source: String,
}

#[derive(Clone, Debug)]
struct StoredFxRow {
    id: Uuid,
    base_currency: String,
    market_rate: String,
    markup_bp: i32,
    effective_rate: String,
    source: String,
    fetched_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct FxOutcome {
    /// 本次周期成功抓取并写入 fx_rates + 递增 revision。
    pub fetched: bool,
    /// 本次周期抓取失败（保留旧值）。
    pub fetch_failed: bool,
    /// 本次周期因设置变化/首次启动手动汇率重算并写入。
    pub recalculated: bool,
    pub rows_written: usize,
    pub revision: Option<i64>,
    pub stale: bool,
    pub stale_warned: bool,
    pub warnings: Vec<String>,
}

pub struct FxRunner {
    client: reqwest::Client,
    timeout_seconds: u64,
    last_signature: Option<String>,
    last_stale_warn_at: Option<DateTime<Utc>>,
}

impl FxRunner {
    pub fn new(timeout_seconds: u64) -> Result<Self, String> {
        let timeout_seconds = timeout_seconds.max(1);
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_seconds))
            .user_agent("mf-worker/0.1")
            .build()
            .map_err(|err| format!("build fx http client: {err}"))?;
        Ok(Self {
            client,
            timeout_seconds,
            last_signature: None,
            last_stale_warn_at: None,
        })
    }

    /// 执行一次汇率检查：到期抓取、设置重算、stale 告警；失败保留旧值。
    pub async fn run_once(
        &mut self,
        pool: &PgPool,
        redis: &redis::Client,
    ) -> Result<FxOutcome, String> {
        let settings = FxSettings::load(pool)
            .await
            .map_err(|err| format!("load fx settings: {err}"))?;
        let now = Utc::now();
        let signature = settings.signature();
        let first_run = self.last_signature.is_none();
        let settings_changed = self
            .last_signature
            .as_deref()
            .is_some_and(|previous| previous != signature);
        let mut outcome = FxOutcome::default();

        let mut latest_provider_at = query_latest_provider_fetched_at(pool).await?;
        let due = !settings.provider_url.trim().is_empty()
            && latest_provider_at
                .is_none_or(|fetched| (now - fetched).num_seconds() >= settings.refresh_seconds);

        let mut fetched_success = false;
        if due {
            match self.fetch_provider(&settings).await {
                Ok(rows) if !rows.is_empty() => match write_rows(pool, &rows, now).await {
                    Ok((revision, stored)) => {
                        outcome.fetched = true;
                        outcome.rows_written += stored.len();
                        outcome.revision = Some(revision);
                        fetched_success = true;
                        tracing::info!(
                            revision,
                            rows = stored.len(),
                            "fx provider rates fetched and stored"
                        );
                        if let Err(err) = publish_fx_redis(redis, &stored, revision).await {
                            let message = format!("fx redis update failed: {err}");
                            tracing::warn!("{message}");
                            outcome.warnings.push(message);
                        }
                    }
                    Err(err) => {
                        outcome.fetch_failed = true;
                        let message = format!("fx provider write failed: {err}");
                        tracing::warn!("{message}");
                        outcome.warnings.push(message);
                    }
                },
                Ok(_) => {
                    outcome.fetch_failed = true;
                    let message = "fx provider returned no usable rates".to_owned();
                    tracing::warn!("{message}");
                    outcome.warnings.push(message);
                }
                Err(err) => {
                    outcome.fetch_failed = true;
                    let message = format!("fx provider fetch failed: {err}");
                    tracing::warn!("{message}");
                    outcome.warnings.push(message);
                }
            }
        }

        // 首次启动（除非刚成功抓取，抓取已应用当前设置）或设置变化时重算；
        // 首次启动按值比对跳过未变化行；设置变化时追加全部币种。
        let do_recalc = !fetched_success && (first_run || settings_changed);
        if do_recalc {
            match recalc_rows(pool, &settings, first_run).await {
                Ok(Some((revision, stored, rows))) => {
                    outcome.recalculated = true;
                    outcome.rows_written += rows;
                    outcome.revision = Some(revision);
                    tracing::info!(revision, rows, "fx rates recalculated from settings");
                    if let Err(err) = publish_fx_redis(redis, &stored, revision).await {
                        let message = format!("fx redis update failed: {err}");
                        tracing::warn!("{message}");
                        outcome.warnings.push(message);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    let message = format!("fx settings recalc failed: {err}");
                    tracing::warn!("{message}");
                    outcome.warnings.push(message);
                }
            }
        }
        self.last_signature = Some(signature);

        if fetched_success {
            latest_provider_at = Some(now);
        }
        if let Some(last_fetched) = latest_provider_at {
            let age_seconds = (now - last_fetched).num_seconds();
            if age_seconds > settings.stale_seconds {
                outcome.stale = true;
                let should_warn = self.last_stale_warn_at.is_none_or(|previous| {
                    (now - previous).num_seconds() >= settings.stale_seconds.max(1)
                });
                if should_warn {
                    self.last_stale_warn_at = Some(now);
                    outcome.stale_warned = true;
                    let message = format!(
                        "fx rates are stale: last provider fetch was {age_seconds}s ago (threshold {}s)",
                        settings.stale_seconds
                    );
                    tracing::warn!(
                        age_seconds,
                        stale_seconds = settings.stale_seconds,
                        "{message}"
                    );
                    outcome.warnings.push(message);
                }
            }
        }
        Ok(outcome)
    }

    async fn fetch_provider(&self, settings: &FxSettings) -> Result<Vec<FxWriteRow>, String> {
        let url = settings.provider_url.trim();
        let response = tokio::time::timeout(
            Duration::from_secs(self.timeout_seconds),
            self.client.get(url).send(),
        )
        .await
        .map_err(|_| {
            format!(
                "fx provider request timed out after {}s",
                self.timeout_seconds
            )
        })?
        .map_err(|err| format!("fx provider request failed: {err}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("fx provider returned HTTP {}", status.as_u16()));
        }
        let body: Value = response
            .json()
            .await
            .map_err(|err| format!("fx provider response is not valid JSON: {err}"))?;
        let provider = parse_provider_payload(&body)?;
        derive_fetch_rows(&provider, settings)
    }
}

struct ProviderPayload {
    cny: Rate,
    rates: BTreeMap<String, Rate>,
}

fn parse_provider_payload(body: &Value) -> Result<ProviderPayload, String> {
    let object = body
        .as_object()
        .ok_or_else(|| "fx provider response must be a JSON object".to_owned())?;
    if let Some(result) = object.get("result") {
        if result.as_str() != Some("success") {
            return Err(format!("fx provider result is not success: {result}"));
        }
    }
    let base = object
        .get("base_code")
        .or_else(|| object.get("base"))
        .and_then(Value::as_str);
    if base != Some("USD") {
        return Err(format!("fx provider base must be USD, got {base:?}"));
    }
    let rates_object = object
        .get("rates")
        .and_then(Value::as_object)
        .ok_or_else(|| "fx provider response missing rates object".to_owned())?;
    let cny_raw = rates_object
        .get("CNY")
        .ok_or_else(|| "fx provider response missing rates.CNY".to_owned())?;
    let cny = Rate::parse_json(cny_raw).map_err(|err| format!("invalid rates.CNY: {err}"))?;
    let mut rates = BTreeMap::new();
    for (currency, raw) in rates_object {
        let currency = currency.trim().to_ascii_uppercase();
        if currency == "CNY"
            || currency.len() != 3
            || !currency.chars().all(|ch| ch.is_ascii_alphabetic())
        {
            continue;
        }
        let rate =
            Rate::parse_json(raw).map_err(|err| format!("invalid rates.{currency}: {err}"))?;
        rates.insert(currency, rate);
    }
    if !rates.contains_key("USD") {
        let one = Rate::parse_decimal("1").map_err(|err| err.to_string())?;
        rates.insert("USD".to_owned(), one);
    }
    Ok(ProviderPayload { cny, rates })
}

fn derive_fetch_rows(
    provider: &ProviderPayload,
    settings: &FxSettings,
) -> Result<Vec<FxWriteRow>, String> {
    let mut currencies: BTreeSet<String> = provider.rates.keys().cloned().collect();
    for currency in settings.manual_rates.keys() {
        currencies.insert(currency.clone());
    }
    let mut rows = Vec::with_capacity(currencies.len());
    for currency in currencies {
        if currency == "CNY" {
            continue;
        }
        let market = if let Some(manual) = settings.manual_rates.get(&currency) {
            *manual
        } else if let Some(rate) = provider.rates.get(&currency) {
            let scaled = cross_market_scaled(provider.cny, *rate)?;
            Rate::from_scaled(scaled).map_err(|err| err.to_string())?
        } else {
            continue;
        };
        rows.push(build_row(&currency, market, settings)?);
    }
    Ok(rows)
}

fn derive_recalc_rows(
    settings: &FxSettings,
    latest_any: &[LatestRateRow],
    latest_base: &[LatestRateRow],
    compare_skip: bool,
) -> Result<Vec<FxWriteRow>, String> {
    let latest_any_map: BTreeMap<&str, &LatestRateRow> = latest_any
        .iter()
        .map(|row| (row.base_currency.as_str(), row))
        .collect();
    let latest_base_map: BTreeMap<&str, &LatestRateRow> = latest_base
        .iter()
        .map(|row| (row.base_currency.as_str(), row))
        .collect();
    let mut currencies: BTreeSet<String> = BTreeSet::new();
    for row in latest_any {
        currencies.insert(row.base_currency.clone());
    }
    for row in latest_base {
        currencies.insert(row.base_currency.clone());
    }
    for currency in settings.manual_rates.keys() {
        currencies.insert(currency.clone());
    }
    let mut rows = Vec::with_capacity(currencies.len());
    for currency in currencies {
        if currency == "CNY" {
            continue;
        }
        let (market, source) = if let Some(manual) = settings.manual_rates.get(&currency) {
            (*manual, "manual")
        } else if let Some(base) = latest_base_map.get(currency.as_str()) {
            let market = Rate::parse_decimal(base.market_rate.trim())
                .map_err(|err| format!("invalid stored market_rate for {currency}: {err}"))?;
            (market, "settings-recalc")
        } else if let Some(latest) = latest_any_map.get(currency.as_str()) {
            // 手动覆盖被移除且无 provider 历史时，沿最新已知 market_rate 重算（不保留 manual 来源）。
            let market = Rate::parse_decimal(latest.market_rate.trim())
                .map_err(|err| format!("invalid stored market_rate for {currency}: {err}"))?;
            (market, "settings-recalc")
        } else {
            continue;
        };
        let bp = settings.markup.bp_for(&currency);
        let effective = FxRate::new(market, bp)
            .map_err(|err| err.to_string())?
            .effective_rate;
        if compare_skip {
            if let Some(latest) = latest_any_map.get(currency.as_str()) {
                let same_values = latest.markup_bp == bp
                    && Rate::parse_decimal(latest.market_rate.trim()).ok() == Some(market)
                    && Rate::parse_decimal(latest.effective_rate.trim()).ok() == Some(effective);
                let source_ok = if source == "manual" {
                    latest.source == "manual"
                } else {
                    latest.source != "manual"
                };
                if same_values && source_ok {
                    continue;
                }
            }
        }
        rows.push(FxWriteRow {
            base_currency: currency,
            market_rate: market.format_decimal(),
            markup_bp: bp,
            effective_rate: effective.format_decimal(),
            source: source.to_owned(),
        });
    }
    Ok(rows)
}

fn build_row(currency: &str, market: Rate, settings: &FxSettings) -> Result<FxWriteRow, String> {
    let bp = settings.markup.bp_for(currency);
    let effective = FxRate::new(market, bp)
        .map_err(|err| err.to_string())?
        .effective_rate;
    let source = if settings.manual_rates.contains_key(currency) {
        "manual"
    } else {
        "provider"
    };
    Ok(FxWriteRow {
        base_currency: currency.to_owned(),
        market_rate: market.format_decimal(),
        markup_bp: bp,
        effective_rate: effective.format_decimal(),
        source: source.to_owned(),
    })
}

fn cross_market_scaled(cny: Rate, currency_rate: Rate) -> Result<i64, String> {
    let numerator = (cny.scaled() as i128) * (RATE_SCALE as i128);
    let denominator = currency_rate.scaled() as i128;
    if denominator <= 0 {
        return Err("fx rate must be positive".to_owned());
    }
    let rounded = ((numerator + denominator / 2) / denominator).max(1);
    i64::try_from(rounded).map_err(|_| "fx market rate overflow".to_owned())
}

async fn query_latest_provider_fetched_at(pool: &PgPool) -> Result<Option<DateTime<Utc>>, String> {
    sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
        "SELECT max(fetched_at) FROM fx_rates WHERE source = 'provider'",
    )
    .fetch_one(pool)
    .await
    .map_err(|err| format!("query fx provider fetched_at: {err}"))
}

async fn load_latest_rows(
    pool: &PgPool,
    non_manual_only: bool,
) -> Result<Vec<LatestRateRow>, String> {
    let sql = if non_manual_only {
        "SELECT DISTINCT ON (base_currency) base_currency, market_rate::text AS market_rate, \
                markup_bp, effective_rate::text AS effective_rate, source \
         FROM fx_rates WHERE quote_currency = 'CNY' AND source IN ('provider', 'settings-recalc') \
         ORDER BY base_currency ASC, fetched_at DESC, created_at DESC, id DESC"
    } else {
        "SELECT DISTINCT ON (base_currency) base_currency, market_rate::text AS market_rate, \
                markup_bp, effective_rate::text AS effective_rate, source \
         FROM fx_rates WHERE quote_currency = 'CNY' \
         ORDER BY base_currency ASC, fetched_at DESC, created_at DESC, id DESC"
    };
    sqlx::query_as::<_, LatestRateRow>(sql)
        .fetch_all(pool)
        .await
        .map_err(|err| format!("query fx_rates: {err}"))
}

async fn recalc_rows(
    pool: &PgPool,
    settings: &FxSettings,
    compare_skip: bool,
) -> Result<Option<(i64, Vec<StoredFxRow>, usize)>, String> {
    let latest_any = load_latest_rows(pool, false).await?;
    let latest_base = load_latest_rows(pool, true).await?;
    let rows = derive_recalc_rows(settings, &latest_any, &latest_base, compare_skip)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let now = Utc::now();
    let (revision, stored) = write_rows(pool, &rows, now).await?;
    let count = rows.len();
    Ok(Some((revision, stored, count)))
}

async fn write_rows(
    pool: &PgPool,
    rows: &[FxWriteRow],
    now: DateTime<Utc>,
) -> Result<(i64, Vec<StoredFxRow>), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|err| format!("begin fx transaction: {err}"))?;
    let mut stored = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO fx_rates (\
                base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, \
                fetched_at, created_at\
             ) VALUES ($1, 'CNY', $2::text::numeric(20,10), $3, $4::text::numeric(20,10), $5, $6, $6) \
             RETURNING id",
        )
        .bind(&row.base_currency)
        .bind(&row.market_rate)
        .bind(row.markup_bp)
        .bind(&row.effective_rate)
        .bind(&row.source)
        .bind(now)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| format!("insert fx_rates {}: {err}", row.base_currency))?;
        stored.push(StoredFxRow {
            id,
            base_currency: row.base_currency.clone(),
            market_rate: row.market_rate.clone(),
            markup_bp: row.markup_bp,
            effective_rate: row.effective_rate.clone(),
            source: row.source.clone(),
            fetched_at: now,
        });
    }
    let revision: i64 = sqlx::query_scalar(
        "INSERT INTO fx_state (id, revision, updated_at) VALUES (1, 1, now()) \
         ON CONFLICT (id) DO UPDATE SET revision = fx_state.revision + 1, updated_at = now() \
         RETURNING revision",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| format!("bump fx_state revision: {err}"))?;
    tx.commit()
        .await
        .map_err(|err| format!("commit fx transaction: {err}"))?;
    Ok((revision, stored))
}

async fn publish_fx_redis(
    redis: &redis::Client,
    rows: &[StoredFxRow],
    revision: i64,
) -> Result<(), String> {
    let mut conn = redis_util::connect(redis)
        .await
        .map_err(|err| err.to_string())?;
    for row in rows {
        let payload = json!({
            "market_rate": row.market_rate,
            "markup_bp": row.markup_bp,
            "effective_rate": row.effective_rate,
            "rate_id": row.id.to_string(),
            "source": row.source,
            "fetched_at": row.fetched_at.to_rfc3339(),
        });
        redis::cmd("HSET")
            .arg(FX_CURRENT_KEY)
            .arg(&row.base_currency)
            .arg(payload.to_string())
            .query_async::<i64>(&mut conn)
            .await
            .map_err(|err| format!("HSET {FX_CURRENT_KEY}: {err}"))?;
    }
    redis::cmd("PUBLISH")
        .arg(CFG_REV_CHANNEL)
        .arg(format!("fx:{revision}"))
        .query_async::<i64>(&mut conn)
        .await
        .map_err(|err| format!("PUBLISH {CFG_REV_CHANNEL}: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markup(default_bp: i64) -> FxMarkup {
        FxMarkup {
            default_bp,
            by_currency: BTreeMap::new(),
        }
    }

    #[test]
    fn provider_cross_rates_and_markup_are_exact() {
        let value = json!({
            "result": "success",
            "base_code": "USD",
            "rates": {"USD": 1, "CNY": 7.1, "EUR": 0.9}
        });
        let payload = parse_provider_payload(&value).expect("parse");
        let settings = FxSettings {
            provider_url: "http://example".to_owned(),
            refresh_seconds: 600,
            stale_seconds: 3600,
            markup: markup(200),
            manual_rates: BTreeMap::new(),
        };
        let rows = derive_fetch_rows(&payload, &settings).expect("rows");
        let usd = rows
            .iter()
            .find(|row| row.base_currency == "USD")
            .expect("usd");
        assert_eq!(usd.market_rate, "7.1000000000");
        assert_eq!(usd.markup_bp, 200);
        assert_eq!(usd.effective_rate, "7.2420000000");
        assert_eq!(usd.source, "provider");
        let eur = rows
            .iter()
            .find(|row| row.base_currency == "EUR")
            .expect("eur");
        assert_eq!(eur.market_rate, "7.8888888889");
        assert!(!rows.iter().any(|row| row.base_currency == "CNY"));
    }

    #[test]
    fn manual_rates_override_provider_and_by_currency_markup() {
        let value = json!({
            "result": "success",
            "base_code": "USD",
            "rates": {"USD": 1, "CNY": 7.1, "EUR": 0.9}
        });
        let payload = parse_provider_payload(&value).expect("parse");
        let mut manual_rates = BTreeMap::new();
        manual_rates.insert("USD".to_owned(), Rate::parse_decimal("7.0").expect("rate"));
        let mut by_currency = BTreeMap::new();
        by_currency.insert("EUR".to_owned(), 300);
        let settings = FxSettings {
            provider_url: "http://example".to_owned(),
            refresh_seconds: 600,
            stale_seconds: 3600,
            markup: FxMarkup {
                default_bp: 200,
                by_currency,
            },
            manual_rates,
        };
        let rows = derive_fetch_rows(&payload, &settings).expect("rows");
        let usd = rows.iter().find(|row| row.base_currency == "USD").unwrap();
        assert_eq!(usd.market_rate, "7.0000000000");
        assert_eq!(usd.source, "manual");
        assert_eq!(usd.effective_rate, "7.1400000000");
        let eur = rows.iter().find(|row| row.base_currency == "EUR").unwrap();
        assert_eq!(eur.markup_bp, 300);
        assert_eq!(eur.effective_rate, "8.1255555556");
    }

    #[test]
    fn rejects_bad_provider_payloads() {
        for value in [
            json!({"result": "error", "base_code": "USD", "rates": {"CNY": 7.1}}),
            json!({"result": "success", "base_code": "EUR", "rates": {"CNY": 7.1}}),
            json!({"result": "success", "base_code": "USD", "rates": {"USD": 1}}),
            json!({"result": "success", "base_code": "USD", "rates": {"CNY": 0}}),
            json!({"result": "success", "base_code": "USD"}),
        ] {
            assert!(parse_provider_payload(&value).is_err(), "value={value}");
        }
    }

    #[test]
    fn settings_signature_detects_changes() {
        let empty = BTreeMap::new();
        let base = FxSettings::from_values(&empty);
        assert_eq!(base.provider_url, DEFAULT_FX_PROVIDER_URL);
        assert_eq!(base.markup.default_bp, 200);
        assert_eq!(base.markup.bp_for("USD"), 200);
        let mut changed = empty.clone();
        changed.insert(KEY_FX_MARKUP.to_owned(), json!({"default_bp": 300}));
        let updated = FxSettings::from_values(&changed);
        assert_eq!(updated.markup.bp_for("USD"), 300);
        assert_ne!(base.signature(), updated.signature());
    }
}
