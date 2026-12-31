use crate::modules::recharge::dto::{AttachmentDownload, AttachmentMeta};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub submitted_by: Uuid,
    pub amount: i64,
    pub currency: String,
    pub transfer_ref: String,
    pub remark: String,
    pub status: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_remark: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct PortalOrderSummary {
    pub id: Uuid,
    pub amount: i64,
    pub currency: String,
    pub transfer_ref: String,
    pub remark: String,
    pub status: String,
    pub review_remark: Option<String>,
    pub submitted_by: Uuid,
    pub submitted_by_name: String,
    pub created_at: DateTime<Utc>,
    pub reviewed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct AdminOrderSummary {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub amount: i64,
    pub currency: String,
    pub transfer_ref: String,
    pub remark: String,
    pub status: String,
    pub submitted_by: Uuid,
    pub submitted_by_email: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_remark: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, FromRow)]
pub struct LockedWallet {
    pub id: Uuid,
    pub balance: i64,
    pub version: i64,
}

const ORDER_COLUMNS: &str = "id, tenant_id, submitted_by, amount, currency, transfer_ref, remark, \
     status, reviewed_by, reviewed_at, review_remark, created_at";

const PORTAL_SUMMARY_SELECT: &str =
    "SELECT o.id, o.amount, o.currency, o.transfer_ref, o.remark, o.status, o.review_remark, \
            o.submitted_by, u.display_name AS submitted_by_name, o.created_at, o.reviewed_at \
     FROM recharge_orders o JOIN users u ON u.id = o.submitted_by";

const ADMIN_SUMMARY_SELECT: &str =
    "SELECT o.id, o.tenant_id, t.name AS tenant_name, o.amount, o.currency, o.transfer_ref, \
            o.remark, o.status, o.submitted_by, u.email AS submitted_by_email, o.reviewed_by, \
            o.reviewed_at, o.review_remark, o.created_at \
     FROM recharge_orders o \
     JOIN tenants t ON t.id = o.tenant_id \
     JOIN users u ON u.id = o.submitted_by";

pub async fn insert_order(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    submitted_by: Uuid,
    amount: i64,
    transfer_ref: &str,
    remark: &str,
) -> Result<OrderRow, sqlx::Error> {
    let query = format!(
        "INSERT INTO recharge_orders (tenant_id, submitted_by, amount, transfer_ref, remark) \
         VALUES ($1, $2, $3, $4, $5) RETURNING {ORDER_COLUMNS}"
    );
    sqlx::query_as::<_, OrderRow>(&query)
        .bind(tenant_id)
        .bind(submitted_by)
        .bind(amount)
        .bind(transfer_ref)
        .bind(remark)
        .fetch_one(connection)
        .await
}

pub async fn insert_attachment(
    connection: &mut PgConnection,
    order_id: Uuid,
    file_name: &str,
    content_type: &str,
    content: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO recharge_attachments (order_id, file_name, content_type, size_bytes, content) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(order_id)
    .bind(file_name)
    .bind(content_type)
    .bind(content.len() as i64)
    .bind(content)
    .execute(connection)
    .await
    .map(|_| ())
}

pub async fn list_attachments(
    connection: &mut PgConnection,
    order_id: Uuid,
) -> Result<Vec<AttachmentMeta>, sqlx::Error> {
    sqlx::query_as::<_, AttachmentMeta>(
        "SELECT id, file_name, content_type, size_bytes FROM recharge_attachments \
         WHERE order_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(connection)
    .await
}

pub async fn count_portal_orders(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    submitted_by: Option<Uuid>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM recharge_orders o \
         WHERE o.tenant_id = $1 \
           AND ($2::uuid IS NULL OR o.submitted_by = $2) \
           AND ($3::text IS NULL OR o.status = $3)",
    )
    .bind(tenant_id)
    .bind(submitted_by)
    .bind(status)
    .fetch_one(connection)
    .await
}

pub async fn list_portal_orders(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    submitted_by: Option<Uuid>,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<PortalOrderSummary>, sqlx::Error> {
    let query = format!(
        "{PORTAL_SUMMARY_SELECT} \
         WHERE o.tenant_id = $1 \
           AND ($2::uuid IS NULL OR o.submitted_by = $2) \
           AND ($3::text IS NULL OR o.status = $3) \
         ORDER BY o.created_at DESC, o.id DESC LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, PortalOrderSummary>(&query)
        .bind(tenant_id)
        .bind(submitted_by)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_portal_order(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    order_id: Uuid,
) -> Result<Option<PortalOrderSummary>, sqlx::Error> {
    let query = format!("{PORTAL_SUMMARY_SELECT} WHERE o.tenant_id = $1 AND o.id = $2");
    sqlx::query_as::<_, PortalOrderSummary>(&query)
        .bind(tenant_id)
        .bind(order_id)
        .fetch_optional(connection)
        .await
}

pub async fn find_attachment(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    order_id: Uuid,
    attachment_id: Uuid,
    submitted_by: Option<Uuid>,
) -> Result<Option<AttachmentDownload>, sqlx::Error> {
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT a.file_name, a.content_type, a.content \
         FROM recharge_attachments a JOIN recharge_orders o ON o.id = a.order_id \
         WHERE a.id = $1 AND o.id = $2 AND o.tenant_id = $3 \
           AND ($4::uuid IS NULL OR o.submitted_by = $4)",
    )
    .bind(attachment_id)
    .bind(order_id)
    .bind(tenant_id)
    .bind(submitted_by)
    .fetch_optional(connection)
    .await?;
    Ok(
        row.map(|(file_name, content_type, content)| AttachmentDownload {
            file_name,
            content_type,
            content,
        }),
    )
}

pub async fn find_attachment_by_id(
    connection: &mut PgConnection,
    order_id: Uuid,
    attachment_id: Uuid,
) -> Result<Option<AttachmentDownload>, sqlx::Error> {
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT file_name, content_type, content FROM recharge_attachments \
         WHERE id = $1 AND order_id = $2",
    )
    .bind(attachment_id)
    .bind(order_id)
    .fetch_optional(connection)
    .await?;
    Ok(
        row.map(|(file_name, content_type, content)| AttachmentDownload {
            file_name,
            content_type,
            content,
        }),
    )
}

pub async fn count_admin_orders(
    connection: &mut PgConnection,
    status: Option<&str>,
    tenant_id: Option<Uuid>,
    keyword_pattern: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM recharge_orders o \
         JOIN tenants t ON t.id = o.tenant_id \
         JOIN users u ON u.id = o.submitted_by \
         WHERE ($1::text IS NULL OR o.status = $1) \
           AND ($2::uuid IS NULL OR o.tenant_id = $2) \
           AND ($3::text IS NULL OR o.transfer_ref ILIKE $3 OR t.name ILIKE $3 OR u.email ILIKE $3)",
    )
    .bind(status)
    .bind(tenant_id)
    .bind(keyword_pattern)
    .fetch_one(connection)
    .await
}

pub async fn list_admin_orders(
    connection: &mut PgConnection,
    status: Option<&str>,
    tenant_id: Option<Uuid>,
    keyword_pattern: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminOrderSummary>, sqlx::Error> {
    let query = format!(
        "{ADMIN_SUMMARY_SELECT} \
         WHERE ($1::text IS NULL OR o.status = $1) \
           AND ($2::uuid IS NULL OR o.tenant_id = $2) \
           AND ($3::text IS NULL OR o.transfer_ref ILIKE $3 OR t.name ILIKE $3 OR u.email ILIKE $3) \
         ORDER BY o.created_at DESC, o.id DESC LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, AdminOrderSummary>(&query)
        .bind(status)
        .bind(tenant_id)
        .bind(keyword_pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_admin_order(
    connection: &mut PgConnection,
    order_id: Uuid,
) -> Result<Option<AdminOrderSummary>, sqlx::Error> {
    let query = format!("{ADMIN_SUMMARY_SELECT} WHERE o.id = $1");
    sqlx::query_as::<_, AdminOrderSummary>(&query)
        .bind(order_id)
        .fetch_optional(connection)
        .await
}

pub async fn find_order_for_update(
    connection: &mut PgConnection,
    order_id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error> {
    let query = format!("SELECT {ORDER_COLUMNS} FROM recharge_orders WHERE id = $1 FOR UPDATE");
    sqlx::query_as::<_, OrderRow>(&query)
        .bind(order_id)
        .fetch_optional(connection)
        .await
}

pub async fn mark_approved(
    connection: &mut PgConnection,
    order_id: Uuid,
    reviewed_by: Uuid,
    review_remark: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE recharge_orders \
         SET status = 'approved', reviewed_by = $2, reviewed_at = now(), \
             review_remark = $3, updated_at = now() \
         WHERE id = $1",
    )
    .bind(order_id)
    .bind(reviewed_by)
    .bind(review_remark)
    .execute(connection)
    .await
    .map(|_| ())
}

pub async fn mark_rejected(
    connection: &mut PgConnection,
    order_id: Uuid,
    reviewed_by: Uuid,
    review_remark: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE recharge_orders \
         SET status = 'rejected', reviewed_by = $2, reviewed_at = now(), \
             review_remark = $3, updated_at = now() \
         WHERE id = $1",
    )
    .bind(order_id)
    .bind(reviewed_by)
    .bind(review_remark)
    .execute(connection)
    .await
    .map(|_| ())
}

pub async fn lock_wallet(
    connection: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Option<LockedWallet>, sqlx::Error> {
    sqlx::query_as::<_, LockedWallet>(
        "SELECT id, balance, version FROM wallets WHERE tenant_id = $1 FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_optional(connection)
    .await
}
