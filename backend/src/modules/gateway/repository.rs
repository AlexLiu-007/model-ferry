use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct AliasRow {
    pub id: Uuid,
    pub name: String,
    pub owned_by: String,
    pub provider_id: Option<Uuid>,
    pub provider_code: String,
    pub provider_name: String,
    pub description: String,
    pub status: String,
    pub thinking_enabled: bool,
    pub reasoning_efforts: Vec<String>,
    pub entry_protocols: Vec<String>,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub supports_structured_output: bool,
    pub supports_tools: bool,
    pub discount_bp: i32,
    pub max_context_tokens: Option<i32>,
    pub max_output_tokens: Option<i32>,
    pub active_version_id: Uuid,
    pub active_version: String,
}

#[derive(Debug, FromRow)]
pub struct RouteRow {
    pub id: Uuid,
    pub version_id: Uuid,
    pub channel_id: Uuid,
    pub upstream_model: String,
    pub protocols: Vec<String>,
    #[sqlx(json)]
    pub normalize_targets: BTreeMap<String, String>,
    pub priority: i32,
    pub weight: i32,
}

#[derive(Debug, FromRow)]
pub struct PriceRow {
    pub id: Uuid,
    pub version_id: Uuid,
    pub currency: String,
    pub tier_scheme: Value,
    pub schedule: Value,
}

#[derive(Debug, FromRow)]
pub struct PriceItemRow {
    pub price_id: Uuid,
    pub item_code: String,
    pub unit: String,
    pub category: String,
    pub per_units: i64,
    pub prices: Value,
    pub cost_prices: Value,
    pub cost_mode: String,
    pub cost_mapping: Value,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct MappingRow {
    pub protocol_code: Option<String>,
    pub alias_id: Option<Uuid>,
    pub item_code: String,
    pub config: Value,
}

#[derive(Debug, FromRow)]
pub struct ProviderRow {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct ChannelRow {
    pub id: Uuid,
    pub name: String,
    pub base_url: String,
    pub protocol_base_urls: Value,
    pub weight: i32,
    pub cost_discount_bp: i32,
    pub status: String,
    pub auth_type: String,
    pub auth_header_name: Option<String>,
    pub auth_value_prefix: Option<String>,
    pub extra_headers: Value,
    pub service_account_email: Option<String>,
    pub service_account_token_uri: Option<String>,
    pub service_account_scope: Option<String>,
}

#[derive(Debug, FromRow)]
pub struct ChannelKeyRow {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub label: String,
    pub secret_ciphertext: String,
    pub secret_last4: String,
    pub status: String,
    pub weight: i32,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
pub struct VirtualKeyRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub created_by: Uuid,
    pub assigned_user_id: Option<Uuid>,
    pub name: String,
    pub key_hash: Vec<u8>,
    pub key_prefix: String,
    pub status: String,
    pub approval_status: String,
    pub allowed_models: Vec<String>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
}

#[derive(Debug, FromRow)]
pub struct TenantDiscountRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub alias_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub channel_key_id: Option<Uuid>,
    pub discount_bp: i32,
}

#[derive(Debug, FromRow)]
pub struct TenantRow {
    pub id: Uuid,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct TenantRateLimitRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub alias_id: Option<Uuid>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
}

#[derive(Debug, FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct BillingItemRow {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub category: String,
    pub description: String,
    pub status: String,
}

#[derive(Debug, FromRow)]
pub struct FxRow {
    pub id: Uuid,
    pub base_currency: String,
    pub quote_currency: String,
    pub market_rate: String,
    pub markup_bp: i32,
    pub effective_rate: String,
    pub source: String,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
pub struct GroupRow {
    pub id: Uuid,
    pub multiplier_bp: i32,
}

#[derive(Debug, FromRow)]
pub struct SettingRow {
    pub key: String,
    pub value: Value,
}

pub async fn config_revision(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE(MAX(id), 0)::bigint FROM config_revisions")
        .fetch_one(pool)
        .await
}

pub async fn fx_revision(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE((SELECT revision FROM fx_state WHERE id = 1), 0)")
        .fetch_one(pool)
        .await
}

pub async fn list_snapshot_aliases(pool: &PgPool) -> Result<Vec<AliasRow>, sqlx::Error> {
    sqlx::query_as::<_, AliasRow>(
        "SELECT a.id, a.name, a.owned_by, a.provider_id, \
                COALESCE(p.code, '') AS provider_code, \
                COALESCE(p.name, '') AS provider_name, \
                a.description, a.status, a.thinking_enabled, a.reasoning_efforts, \
                a.entry_protocols, \
                a.input_modalities, a.output_modalities, \
                a.supports_structured_output, a.supports_tools, a.discount_bp, \
                a.max_context_tokens, a.max_output_tokens, \
                v.id AS active_version_id, v.version AS active_version \
         FROM model_aliases a \
         JOIN model_versions v ON v.alias_id = a.id AND v.status = 'active' \
         LEFT JOIN providers p ON p.id = a.provider_id \
         WHERE a.status = 'active' \
           AND EXISTS (SELECT 1 FROM route_targets rt WHERE rt.version_id = v.id) \
         ORDER BY a.name ASC, a.id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_routes_for_versions(
    pool: &PgPool,
    version_ids: &[Uuid],
) -> Result<Vec<RouteRow>, sqlx::Error> {
    if version_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, RouteRow>(
        "SELECT id, version_id, channel_id, upstream_model, protocols, normalize_targets, \
                priority, weight \
         FROM route_targets \
         WHERE version_id = ANY($1) \
         ORDER BY version_id ASC, priority ASC, created_at ASC, id ASC",
    )
    .bind(version_ids)
    .fetch_all(pool)
    .await
}

pub async fn list_prices_for_versions(
    pool: &PgPool,
    version_ids: &[Uuid],
) -> Result<Vec<PriceRow>, sqlx::Error> {
    if version_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, PriceRow>(
        "SELECT p.id, p.version_id, p.currency, p.tier_scheme, \
                CASE WHEN s.id IS NULL THEN '{}'::jsonb ELSE \
                    jsonb_build_object('timezone', s.timezone, 'rules', s.rules) || \
                    CASE WHEN s.holiday_calendar <> '' \
                         THEN jsonb_build_object('holiday_calendar', s.holiday_calendar) \
                         ELSE '{}'::jsonb END \
                END AS schedule \
         FROM model_prices p \
         LEFT JOIN billing_schedules s ON s.id = p.schedule_id \
         WHERE p.version_id = ANY($1)",
    )
    .bind(version_ids)
    .fetch_all(pool)
    .await
}

pub async fn list_price_items_for_prices(
    pool: &PgPool,
    price_ids: &[Uuid],
) -> Result<Vec<PriceItemRow>, sqlx::Error> {
    if price_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, PriceItemRow>(
        "SELECT i.price_id, i.item_code, b.unit, b.category, i.per_units, i.prices, \
                i.cost_prices, i.cost_mode, i.cost_mapping, i.status \
         FROM model_price_items i \
         JOIN billing_items b ON b.code = i.item_code \
         WHERE i.price_id = ANY($1) AND i.channel_id IS NULL \
         ORDER BY i.price_id ASC, i.created_at ASC, i.item_code ASC",
    )
    .bind(price_ids)
    .fetch_all(pool)
    .await
}

pub async fn list_active_mappings(
    pool: &PgPool,
    alias_ids: &[Uuid],
    standard_protocol_codes: &[&str],
) -> Result<Vec<MappingRow>, sqlx::Error> {
    if alias_ids.is_empty() {
        return Ok(Vec::new());
    }
    let protocol_codes: Vec<String> = standard_protocol_codes
        .iter()
        .map(|code| (*code).to_owned())
        .collect();
    sqlx::query_as::<_, MappingRow>(
        "SELECT protocol_code, alias_id, item_code, config \
         FROM usage_mappings \
         WHERE status = 'active' \
           AND (alias_id = ANY($1) \
                OR (alias_id IS NULL AND protocol_code = ANY($2))) \
         ORDER BY protocol_code ASC NULLS LAST, alias_id ASC NULLS LAST, item_code ASC",
    )
    .bind(alias_ids)
    .bind(&protocol_codes)
    .fetch_all(pool)
    .await
}

pub async fn list_providers(pool: &PgPool) -> Result<Vec<ProviderRow>, sqlx::Error> {
    sqlx::query_as::<_, ProviderRow>(
        "SELECT id, code, name, status FROM providers ORDER BY code ASC, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_channels(pool: &PgPool) -> Result<Vec<ChannelRow>, sqlx::Error> {
    sqlx::query_as::<_, ChannelRow>(
        "SELECT id, name, base_url, protocol_base_urls, weight, cost_discount_bp, status, \
                auth_type, auth_header_name, auth_value_prefix, extra_headers, \
                service_account_email, service_account_token_uri, service_account_scope \
         FROM channels ORDER BY name ASC, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_channel_keys(pool: &PgPool) -> Result<Vec<ChannelKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, ChannelKeyRow>(
        "SELECT id, channel_id, label, secret_ciphertext, secret_last4, status, weight, \
                expires_at \
         FROM channel_keys \
         ORDER BY channel_id ASC, weight DESC, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_virtual_keys(pool: &PgPool) -> Result<Vec<VirtualKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, VirtualKeyRow>(
        "SELECT id, tenant_id, created_by, assigned_user_id, name, key_hash, key_prefix, \
                status, approval_status, allowed_models, rpm_limit, tpm_limit \
         FROM virtual_keys \
         ORDER BY tenant_id ASC, created_at ASC, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_tenant_discounts(pool: &PgPool) -> Result<Vec<TenantDiscountRow>, sqlx::Error> {
    sqlx::query_as::<_, TenantDiscountRow>(
        "SELECT id, tenant_id, alias_id, channel_id, channel_key_id, discount_bp \
         FROM tenant_discounts WHERE status = 'active' ORDER BY tenant_id ASC, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_tenants(pool: &PgPool) -> Result<Vec<TenantRow>, sqlx::Error> {
    sqlx::query_as::<_, TenantRow>("SELECT id, status FROM tenants ORDER BY id ASC")
        .fetch_all(pool)
        .await
}

pub async fn list_tenant_rate_limits(
    pool: &PgPool,
) -> Result<Vec<TenantRateLimitRow>, sqlx::Error> {
    sqlx::query_as::<_, TenantRateLimitRow>(
        "SELECT id, tenant_id, alias_id, rpm_limit, tpm_limit \
         FROM tenant_rate_limits \
         ORDER BY tenant_id ASC, alias_id ASC NULLS FIRST, id ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_users(pool: &PgPool) -> Result<Vec<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>("SELECT id, tenant_id, status FROM users ORDER BY id ASC")
        .fetch_all(pool)
        .await
}

pub async fn list_billing_items(pool: &PgPool) -> Result<Vec<BillingItemRow>, sqlx::Error> {
    sqlx::query_as::<_, BillingItemRow>(
        "SELECT id, code, name, unit, category, description, status \
         FROM billing_items ORDER BY code ASC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_current_fx(pool: &PgPool) -> Result<Vec<FxRow>, sqlx::Error> {
    sqlx::query_as::<_, FxRow>(
        "SELECT DISTINCT ON (base_currency) \
                id, base_currency, quote_currency, market_rate::text AS market_rate, \
                markup_bp, effective_rate::text AS effective_rate, source, fetched_at \
         FROM fx_rates \
         WHERE quote_currency = 'CNY' \
         ORDER BY base_currency ASC, fetched_at DESC, id DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_holidays(pool: &PgPool) -> Result<Vec<NaiveDate>, sqlx::Error> {
    sqlx::query_scalar("SELECT date FROM holiday_calendar ORDER BY date ASC")
        .fetch_all(pool)
        .await
}

pub async fn list_settings(pool: &PgPool, keys: &[&str]) -> Result<Vec<SettingRow>, sqlx::Error> {
    let key_list: Vec<String> = keys.iter().map(|key| (*key).to_owned()).collect();
    sqlx::query_as::<_, SettingRow>(
        "SELECT key, value FROM system_settings WHERE key = ANY($1) ORDER BY key ASC",
    )
    .bind(&key_list)
    .fetch_all(pool)
    .await
}
