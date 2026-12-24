use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct WalletSummary {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub balance: i64,
    pub frozen: i64,
    pub credit_limit: i64,
    pub currency: String,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const SUMMARY_SELECT: &str =
    "SELECT w.id, w.tenant_id, t.name AS tenant_name, w.balance, w.frozen, \
     w.credit_limit, w.currency, w.version, w.created_at, w.updated_at \
     FROM wallets w JOIN tenants t ON t.id = w.tenant_id";

pub async fn count_wallets(
    connection: &mut PgConnection,
    tenant_id: Option<Uuid>,
    currency: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM wallets w \
         WHERE ($1::uuid IS NULL OR w.tenant_id = $1) \
           AND ($2::text IS NULL OR w.currency = $2)",
    )
    .bind(tenant_id)
    .bind(currency)
    .fetch_one(connection)
    .await
}

pub async fn list_wallets(
    connection: &mut PgConnection,
    tenant_id: Option<Uuid>,
    currency: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<WalletSummary>, sqlx::Error> {
    let query = format!(
        "{SUMMARY_SELECT} \
         WHERE ($1::uuid IS NULL OR w.tenant_id = $1) \
           AND ($2::text IS NULL OR w.currency = $2) \
         ORDER BY w.created_at DESC, w.id DESC \
         LIMIT $3 OFFSET $4"
    );
    sqlx::query_as::<_, WalletSummary>(&query)
        .bind(tenant_id)
        .bind(currency)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_wallet_by_tenant(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Option<WalletSummary>, sqlx::Error> {
    let query = format!("{SUMMARY_SELECT} WHERE w.tenant_id = $1");
    sqlx::query_as::<_, WalletSummary>(&query)
        .bind(tenant_id)
        .fetch_optional(connection)
        .await
}

pub async fn tenant_exists(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM tenants WHERE id = $1)")
        .bind(tenant_id)
        .fetch_one(connection)
        .await
}
