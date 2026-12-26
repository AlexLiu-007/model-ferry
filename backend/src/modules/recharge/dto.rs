use crate::modules::recharge::repository::{AdminOrderSummary, PortalOrderSummary};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use uuid::Uuid;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentInput {
    pub file_name: String,
    pub content_type: String,
    pub content_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRechargeOrderRequest {
    pub amount: i64,
    pub transfer_ref: String,
    #[serde(default)]
    pub remark: Option<String>,
    #[serde(default)]
    pub attachments: Vec<AttachmentInput>,
}

#[derive(Deserialize)]
pub struct PortalListOrdersQuery {
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct AdminListOrdersQuery {
    pub status: Option<String>,
    pub tenant_id: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveOrderRequest {
    #[serde(default)]
    pub review_remark: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejectOrderRequest {
    pub review_remark: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustWalletRequest {
    pub amount: i64,
    pub reason: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Serialize)]
pub struct RechargeOrderCreated {
    pub id: Uuid,
    pub status: String,
    pub amount: i64,
    pub currency: String,
    pub transfer_ref: String,
    pub created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct AttachmentMeta {
    pub id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i64,
}

#[derive(Serialize)]
pub struct PortalOrderListResponse {
    pub items: Vec<PortalOrderSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct PortalOrderDetailResponse {
    pub order: PortalOrderSummary,
    pub attachments: Vec<AttachmentMeta>,
}

#[derive(Serialize)]
pub struct AdminOrderListResponse {
    pub items: Vec<AdminOrderSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct AdminOrderDetailResponse {
    pub order: AdminOrderSummary,
    pub attachments: Vec<AttachmentMeta>,
}

#[derive(Serialize)]
pub struct WalletBalance {
    pub balance: i64,
    pub version: i64,
}

#[derive(Serialize)]
pub struct ApproveOrderResponse {
    pub order: AdminOrderSummary,
    pub wallet: WalletBalance,
}

#[derive(Serialize)]
pub struct RejectOrderResponse {
    pub order: AdminOrderSummary,
}

#[derive(Serialize)]
pub struct LedgerEntryBrief {
    pub id: Uuid,
    pub kind: String,
    pub amount: i64,
    pub balance_after: i64,
    pub frozen_delta: i64,
    pub frozen_after: i64,
    pub idempotency_key: String,
}

#[derive(Serialize)]
pub struct AdjustWalletResponse {
    pub wallet: WalletBalance,
    pub ledger: LedgerEntryBrief,
}

pub struct AttachmentDownload {
    pub file_name: String,
    pub content_type: String,
    pub content: Vec<u8>,
}

pub fn content_disposition(file_name: &str) -> String {
    let fallback: String = file_name
        .chars()
        .map(|value| {
            if value.is_ascii_alphanumeric() || matches!(value, '.' | '-' | '_') {
                value
            } else {
                '_'
            }
        })
        .collect();
    let fallback = if fallback.is_empty() {
        "attachment".to_owned()
    } else {
        fallback
    };
    let mut encoded = String::with_capacity(file_name.len() * 3);
    for byte in file_name.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
            )
        {
            encoded.push(*byte as char);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}
