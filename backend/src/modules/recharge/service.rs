use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::auth::service::AuthenticatedAdmin;
use crate::modules::channel_expiry::repository as channel_repository;
use crate::modules::common::DomainError;
use crate::modules::mail::{self, templates};
use crate::modules::portal_auth::dto::AuthenticatedPortalUser;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::ROLE_OWNER;
use crate::modules::recharge::dto::{
    AdjustWalletRequest, AdjustWalletResponse, AdminOrderDetailResponse, AdminOrderListResponse,
    ApproveOrderRequest, ApproveOrderResponse, AttachmentDownload, CreateRechargeOrderRequest,
    LedgerEntryBrief, PortalOrderDetailResponse, PortalOrderListResponse, RechargeOrderCreated,
    RejectOrderRequest, RejectOrderResponse, WalletBalance,
};
use crate::modules::recharge::repository::{self, AdminOrderSummary, OrderRow};
use crate::modules::recharge::validation;
use crate::modules::wallets::ledger::{self, AppendOutcome, LedgerError, NewLedgerEntry};
use crate::modules::wallets::repository as wallet_repository;
use crate::state::AppState;
use mf_config::Config;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub const AUDIT_RECHARGE_SUBMITTED: &str = "recharge_submitted";
pub const AUDIT_RECHARGE_APPROVED: &str = "recharge_approved";
pub const AUDIT_RECHARGE_REJECTED: &str = "recharge_rejected";
pub const AUDIT_WALLET_ADJUSTED: &str = "wallet_adjusted";

const MAX_PAGE_SIZE: i64 = 100;
const ACTOR_ADMIN: &str = "admin";
const ACTOR_PORTAL_USER: &str = "portal_user";

pub struct RechargeService {
    pool: PgPool,
    config: Arc<Config>,
}

impl RechargeService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            config: Arc::clone(&state.config),
        }
    }

    pub async fn submit(
        &self,
        actor: &AuthenticatedPortalUser,
        request: CreateRechargeOrderRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RechargeOrderCreated, PortalError> {
        if actor.tenant_status != "active" {
            return Err(PortalError::Forbidden);
        }
        let transfer_ref = request.transfer_ref.trim();
        if !validation::order_amount_is_valid(request.amount)
            || !validation::transfer_ref_is_valid(transfer_ref)
            || !validation::remark_is_valid(request.remark.as_deref().unwrap_or_default())
        {
            return Err(PortalError::InvalidRequest);
        }
        let attachments = validation::decode_attachments(&request.attachments)
            .ok_or(PortalError::InvalidRequest)?;
        let remark = request
            .remark
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_owned();

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let order = repository::insert_order(
            &mut transaction,
            actor.tenant_id,
            actor.user_id,
            request.amount,
            transfer_ref,
            &remark,
        )
        .await
        .map_err(PortalError::internal)?;
        for attachment in &attachments {
            repository::insert_attachment(
                &mut transaction,
                order.id,
                &attachment.file_name,
                &attachment.content_type,
                &attachment.content,
            )
            .await
            .map_err(PortalError::internal)?;
        }
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action: AUDIT_RECHARGE_SUBMITTED,
            target_type: "recharge_order",
            target_id: Some(order.id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "amount": order.amount,
                "transfer_ref": &order.transfer_ref,
                "attachment_count": attachments.len(),
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        self.notify_pending_admins(actor, &order).await;
        Ok(RechargeOrderCreated {
            id: order.id,
            status: order.status,
            amount: order.amount,
            currency: order.currency,
            transfer_ref: order.transfer_ref,
            created_at: order.created_at,
        })
    }

    pub async fn list(
        &self,
        actor: &AuthenticatedPortalUser,
        page: i64,
        page_size: i64,
        status: Option<String>,
    ) -> Result<PortalOrderListResponse, PortalError> {
        let status = normalize_status(status)?;
        let offset = pagination_offset(page, page_size)?;
        let submitted_by = if actor.role == ROLE_OWNER {
            None
        } else {
            Some(actor.user_id)
        };
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        let total = repository::count_portal_orders(
            &mut connection,
            actor.tenant_id,
            submitted_by,
            status.as_deref(),
        )
        .await
        .map_err(PortalError::internal)?;
        let items = repository::list_portal_orders(
            &mut connection,
            actor.tenant_id,
            submitted_by,
            status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(PortalError::internal)?;
        Ok(PortalOrderListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn detail(
        &self,
        actor: &AuthenticatedPortalUser,
        order_id: Uuid,
    ) -> Result<PortalOrderDetailResponse, PortalError> {
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        let order = repository::find_portal_order(&mut connection, actor.tenant_id, order_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if actor.role != ROLE_OWNER && order.submitted_by != actor.user_id {
            return Err(PortalError::NotFound);
        }
        let attachments = repository::list_attachments(&mut connection, order_id)
            .await
            .map_err(PortalError::internal)?;
        Ok(PortalOrderDetailResponse { order, attachments })
    }

    pub async fn attachment(
        &self,
        actor: &AuthenticatedPortalUser,
        order_id: Uuid,
        attachment_id: Uuid,
    ) -> Result<AttachmentDownload, PortalError> {
        let submitted_by = if actor.role == ROLE_OWNER {
            None
        } else {
            Some(actor.user_id)
        };
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        repository::find_attachment(
            &mut connection,
            actor.tenant_id,
            order_id,
            attachment_id,
            submitted_by,
        )
        .await
        .map_err(PortalError::internal)?
        .ok_or(PortalError::NotFound)
    }

    pub async fn admin_list(
        &self,
        page: i64,
        page_size: i64,
        status: Option<String>,
        tenant_id: Option<Uuid>,
        keyword: Option<String>,
    ) -> Result<AdminOrderListResponse, DomainError> {
        let status = normalize_admin_status(status)?;
        let offset = pagination_offset(page, page_size).map_err(map_portal_error)?;
        let keyword_pattern = keyword.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| like_pattern(trimmed))
        });
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        let total = repository::count_admin_orders(
            &mut connection,
            status.as_deref(),
            tenant_id,
            keyword_pattern.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_admin_orders(
            &mut connection,
            status.as_deref(),
            tenant_id,
            keyword_pattern.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        Ok(AdminOrderListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn admin_attachment(
        &self,
        order_id: Uuid,
        attachment_id: Uuid,
    ) -> Result<AttachmentDownload, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_attachment_by_id(&mut connection, order_id, attachment_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn admin_detail(
        &self,
        order_id: Uuid,
    ) -> Result<AdminOrderDetailResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        let order = repository::find_admin_order(&mut connection, order_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let attachments = repository::list_attachments(&mut connection, order_id)
            .await
            .map_err(DomainError::internal)?;
        Ok(AdminOrderDetailResponse { order, attachments })
    }

    pub async fn approve(
        &self,
        admin: &AuthenticatedAdmin,
        order_id: Uuid,
        request: ApproveOrderRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ApproveOrderResponse, DomainError> {
        if request
            .review_remark
            .as_deref()
            .is_some_and(|value| !validation::remark_is_valid(value))
        {
            return Err(DomainError::InvalidRequest);
        }
        let review_remark = request
            .review_remark
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());

        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let order = repository::find_order_for_update(&mut transaction, order_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if !validation::order_is_pending(&order.status) {
            return Err(DomainError::Conflict);
        }
        let wallet = wallet_repository::find_wallet_by_tenant(&mut transaction, order.tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::mark_approved(
            &mut transaction,
            order_id,
            admin.user.id,
            review_remark.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let note = review_remark
            .clone()
            .unwrap_or_else(|| order.transfer_ref.clone());
        let outcome = ledger::append_entry(
            &mut transaction,
            NewLedgerEntry {
                idempotency_key: recharge_idempotency_key(order_id),
                tenant_id: order.tenant_id,
                wallet_id: wallet.id,
                user_id: Some(order.submitted_by),
                kind: ledger::LedgerKind::RechargeApprove,
                amount: order.amount,
                ref_id: Some(order_id.to_string()),
                operator_type: ACTOR_ADMIN.to_owned(),
                operator_id: admin.user.id.to_string(),
                note,
            },
        )
        .await
        .map_err(map_ledger_error)?;
        let (entry, balance, version) = match outcome {
            AppendOutcome::Applied {
                entry,
                balance,
                version,
            }
            | AppendOutcome::Duplicate {
                entry,
                balance,
                version,
            } => (entry, balance, version),
        };
        let updated = repository::find_admin_order(&mut transaction, order_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: ACTOR_ADMIN,
            actor_id: Some(admin.user.id),
            action: AUDIT_RECHARGE_APPROVED,
            target_type: "recharge_order",
            target_id: Some(order_id.to_string()),
            detail: json!({
                "tenant_id": order.tenant_id,
                "amount": order.amount,
                "balance_after": balance,
                "ledger_id": entry.id,
                "review_remark": review_remark,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        self.notify_approved(&updated);
        Ok(ApproveOrderResponse {
            order: updated,
            wallet: WalletBalance { balance, version },
        })
    }

    pub async fn reject(
        &self,
        admin: &AuthenticatedAdmin,
        order_id: Uuid,
        request: RejectOrderRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RejectOrderResponse, DomainError> {
        if !validation::review_remark_is_valid(&request.review_remark) {
            return Err(DomainError::InvalidRequest);
        }
        let review_remark = request.review_remark.trim().to_owned();

        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let order = repository::find_order_for_update(&mut transaction, order_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if !validation::order_is_pending(&order.status) {
            return Err(DomainError::Conflict);
        }
        repository::mark_rejected(&mut transaction, order_id, admin.user.id, &review_remark)
            .await
            .map_err(DomainError::internal)?;
        let updated = repository::find_admin_order(&mut transaction, order_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: ACTOR_ADMIN,
            actor_id: Some(admin.user.id),
            action: AUDIT_RECHARGE_REJECTED,
            target_type: "recharge_order",
            target_id: Some(order_id.to_string()),
            detail: json!({
                "tenant_id": order.tenant_id,
                "amount": order.amount,
                "review_remark": &review_remark,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        self.notify_rejected(&updated, &review_remark);
        Ok(RejectOrderResponse { order: updated })
    }

    async fn notify_pending_admins(&self, actor: &AuthenticatedPortalUser, order: &OrderRow) {
        if self.config.smtp.is_none() {
            return;
        }
        let recipients = match channel_repository::list_admin_recipients(&self.pool).await {
            Ok(recipients) if !recipients.is_empty() => recipients,
            Ok(_) => {
                tracing::warn!("recharge pending notification skipped: no active admin recipients");
                return;
            }
            Err(error) => {
                tracing::warn!(
                    error = %mf_obs::redact_credentials(&error.to_string()),
                    "failed to load admin recipients for recharge notification"
                );
                return;
            }
        };
        let (subject, body) = templates::recharge_pending_admin(
            &actor.tenant_name,
            &actor.display_name,
            &actor.email,
            order.amount,
            &order.transfer_ref,
            order.created_at,
        );
        self.spawn_mail(recipients, subject, body, "recharge_pending_admin");
    }

    fn notify_approved(&self, order: &AdminOrderSummary) {
        if self.config.smtp.is_none() {
            return;
        }
        let reviewed_at = order.reviewed_at.unwrap_or_else(chrono::Utc::now);
        let (subject, body) = templates::recharge_approved(
            &order.tenant_name,
            order.amount,
            &order.transfer_ref,
            reviewed_at,
        );
        self.spawn_mail(
            vec![order.submitted_by_email.clone()],
            subject,
            body,
            "recharge_approved",
        );
    }

    fn notify_rejected(&self, order: &AdminOrderSummary, review_remark: &str) {
        if self.config.smtp.is_none() {
            return;
        }
        let reviewed_at = order.reviewed_at.unwrap_or_else(chrono::Utc::now);
        let (subject, body) = templates::recharge_rejected(
            &order.tenant_name,
            order.amount,
            &order.transfer_ref,
            reviewed_at,
            review_remark,
        );
        self.spawn_mail(
            vec![order.submitted_by_email.clone()],
            subject,
            body,
            "recharge_rejected",
        );
    }

    fn spawn_mail(
        &self,
        recipients: Vec<String>,
        subject: String,
        body: String,
        kind: &'static str,
    ) {
        let config = Arc::clone(&self.config);
        tokio::spawn(async move {
            if let Err(error) = mail::send_plain_text(&config, recipients, subject, body).await {
                tracing::warn!(
                    error = %mf_obs::redact_credentials(&error),
                    kind,
                    "recharge notification email failed"
                );
            }
        });
    }

    pub async fn adjust(
        &self,
        admin: &AuthenticatedAdmin,
        tenant_id: Uuid,
        request: AdjustWalletRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<AdjustWalletResponse, DomainError> {
        if !validation::adjust_amount_is_valid(request.amount)
            || !validation::reason_is_valid(&request.reason)
        {
            return Err(DomainError::InvalidRequest);
        }
        let reason = request.reason.trim().to_owned();
        let idempotency_key = match request.idempotency_key.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::idempotency_key_is_valid(trimmed) {
                    return Err(DomainError::InvalidRequest);
                }
                trimmed.to_owned()
            }
            None => format!("adjust:{}", Uuid::new_v4()),
        };

        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !wallet_repository::tenant_exists(&mut transaction, tenant_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let wallet = repository::lock_wallet(&mut transaction, tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if !validation::balance_allows(wallet.balance, request.amount) {
            return Err(DomainError::Conflict);
        }
        let outcome = ledger::append_entry(
            &mut transaction,
            NewLedgerEntry {
                idempotency_key: idempotency_key.clone(),
                tenant_id,
                wallet_id: wallet.id,
                user_id: None,
                kind: ledger::LedgerKind::Adjust,
                amount: request.amount,
                ref_id: Some(idempotency_key.clone()),
                operator_type: ACTOR_ADMIN.to_owned(),
                operator_id: admin.user.id.to_string(),
                note: reason.clone(),
            },
        )
        .await
        .map_err(map_ledger_error)?;
        let (entry, balance, version, duplicate) = match outcome {
            AppendOutcome::Applied {
                entry,
                balance,
                version,
            } => (entry, balance, version, false),
            AppendOutcome::Duplicate {
                entry,
                balance,
                version,
            } => (entry, balance, version, true),
        };
        if !duplicate {
            let audit = AuditEntry {
                actor_type: ACTOR_ADMIN,
                actor_id: Some(admin.user.id),
                action: AUDIT_WALLET_ADJUSTED,
                target_type: "wallet",
                target_id: Some(wallet.id.to_string()),
                detail: json!({
                    "tenant_id": tenant_id,
                    "amount": request.amount,
                    "reason": &reason,
                    "balance_after": balance,
                    "ledger_id": entry.id,
                }),
                request_id: Some(request_id),
                ip_address: client_ip,
            };
            insert_audit_on(&mut transaction, &audit)
                .await
                .map_err(DomainError::internal)?;
        }
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(AdjustWalletResponse {
            wallet: WalletBalance { balance, version },
            ledger: LedgerEntryBrief {
                id: entry.id,
                kind: entry.kind,
                amount: entry.amount,
                balance_after: entry.balance_after,
                frozen_delta: entry.frozen_delta,
                frozen_after: entry.frozen_after,
                idempotency_key: entry.idempotency_key,
            },
        })
    }
}

pub fn recharge_idempotency_key(order_id: Uuid) -> String {
    format!("recharge:{order_id}")
}

fn normalize_status(status: Option<String>) -> Result<Option<String>, PortalError> {
    match status.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) if validation::order_status_is_valid(value) => Ok(Some(value.to_owned())),
        Some(_) => Err(PortalError::InvalidRequest),
    }
}

fn normalize_admin_status(status: Option<String>) -> Result<Option<String>, DomainError> {
    match status.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) if validation::order_status_is_valid(value) => Ok(Some(value.to_owned())),
        Some(_) => Err(DomainError::InvalidRequest),
    }
}

fn pagination_offset(page: i64, page_size: i64) -> Result<i64, PortalError> {
    if page < 1 || !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return Err(PortalError::InvalidRequest);
    }
    (page - 1)
        .checked_mul(page_size)
        .ok_or(PortalError::InvalidRequest)
}

fn map_portal_error(error: PortalError) -> DomainError {
    match error {
        PortalError::InvalidRequest => DomainError::InvalidRequest,
        PortalError::NotFound => DomainError::NotFound,
        PortalError::Conflict => DomainError::Conflict,
        other => DomainError::internal(other),
    }
}

fn map_ledger_error(error: LedgerError) -> DomainError {
    match error {
        LedgerError::InvalidAmount | LedgerError::BalanceOverflow => DomainError::Conflict,
        LedgerError::NotFound => DomainError::NotFound,
        LedgerError::Database(source) => DomainError::internal(source),
    }
}

fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recharge_idempotency_key_is_stable_per_order() {
        let order_id = Uuid::parse_str("6f1e6a8a-1a0a-4b1a-9b1a-1234567890ab").expect("uuid");
        assert_eq!(
            recharge_idempotency_key(order_id),
            "recharge:6f1e6a8a-1a0a-4b1a-9b1a-1234567890ab"
        );
        assert_eq!(
            recharge_idempotency_key(order_id),
            recharge_idempotency_key(order_id)
        );
    }
}
