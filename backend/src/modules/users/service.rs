use crate::modules::auth::password::{generate_temporary_password, hash_password};
use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::DomainError;
use crate::modules::mail::{self, templates};
use crate::modules::users::dto::{TenantMemberListResponse, UpdateUserRequest, UserListResponse};
use crate::modules::users::repository::{self, UserSummary};
use crate::modules::users::validation;
use crate::state::AppState;
use mf_config::Config;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub fn manual_disabled_reason(status: &str) -> Option<&'static str> {
    match status {
        "disabled" => Some("manual"),
        _ => None,
    }
}

pub struct UsersService {
    pool: PgPool,
    config: Arc<Config>,
}

impl UsersService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            config: Arc::clone(&state.config),
        }
    }

    /// 平台管理员重置租户管理员（owner）密码：生成临时密码、邮件发送并强制首次登录修改。
    pub async fn reset_tenant_owner_password(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        if self.config.smtp.is_none() {
            return Err(DomainError::internal(std::io::Error::other(
                "SMTP is not configured",
            )));
        }
        let temporary_password = generate_temporary_password();
        let password_hash = hash_password_blocking_for_reset(temporary_password.clone()).await?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let target = repository::find_portal_user_for_password_reset(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if target.removed_at.is_some() {
            return Err(DomainError::NotFound);
        }
        if target.role != "owner" {
            return Err(DomainError::InvalidRequest);
        }
        if !repository::update_portal_user_password_hash(
            &mut transaction,
            target_id,
            &password_hash,
            true,
        )
        .await
        .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::revoke_user_portal_sessions(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        let target_id_string = target.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_owner_password_reset",
            target_type: "user",
            target_id: Some(target_id_string),
            detail: json!({
                "tenant_id": target.tenant_id,
                "email": &target.email,
                "display_name": &target.display_name,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        let template = templates::password_reset(
            &target.display_name,
            &target.email,
            &temporary_password,
            self.config.portal_public_url.as_deref(),
            false,
        );
        mail::send_email(&self.config, vec![target.email.clone()], template)
            .await
            .map_err(|error| {
                tracing::error!(
                    error = %mf_obs::redact_credentials(&error),
                    "failed to send tenant owner password reset email"
                );
                DomainError::internal(std::io::Error::other("failed to send password reset email"))
            })?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }

    pub async fn list(
        &self,
        page: i64,
        page_size: i64,
        tenant_id: Option<Uuid>,
        status: Option<String>,
        keyword: Option<String>,
    ) -> Result<UserListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(value) = status.as_deref() {
            if !validation::status_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let keyword = keyword
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_users(
            &mut transaction,
            tenant_id,
            status.as_deref(),
            keyword.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_users(
            &mut transaction,
            tenant_id,
            status.as_deref(),
            keyword.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(UserListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<UserSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_user(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request: UpdateUserRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<UserSummary, DomainError> {
        let Some(status) = request.status.as_deref() else {
            return Err(DomainError::InvalidRequest);
        };
        if !validation::status_is_valid(status) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        repository::find_user_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        match repository::update_user(
            &mut transaction,
            target_id,
            status,
            manual_disabled_reason(status),
        )
        .await
        {
            Ok(Some(_)) => {}
            Ok(None) => return Err(DomainError::NotFound),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_user(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let target_id_string = updated.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "user_updated",
            target_type: "user",
            target_id: Some(target_id_string),
            detail: json!({
                "email": &updated.email,
                "changed_fields": ["status"],
                "disabled_reason": &updated.disabled_reason,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(updated)
    }

    pub async fn delete(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let target = repository::find_user_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if repository::user_referenced_by_ledger(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        repository::delete_user(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        let target_id_string = target_id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "user_deleted",
            target_type: "user",
            target_id: Some(target_id_string),
            detail: json!({ "email": &target.email, "tenant_id": &target.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }
}

pub async fn list_tenant_members(
    pool: &PgPool,
    tenant_id: Uuid,
    page: i64,
    page_size: i64,
    keyword: Option<String>,
) -> Result<TenantMemberListResponse, DomainError> {
    if page < 1 || !(1..=100).contains(&page_size) {
        return Err(DomainError::InvalidRequest);
    }
    let offset = (page - 1)
        .checked_mul(page_size)
        .ok_or(DomainError::InvalidRequest)?;
    let keyword = keyword
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let mut transaction = pool.begin().await.map_err(DomainError::internal)?;
    let total = repository::count_tenant_members(&mut transaction, tenant_id, keyword.as_deref())
        .await
        .map_err(DomainError::internal)?;
    let items = repository::list_tenant_members(
        &mut transaction,
        tenant_id,
        keyword.as_deref(),
        page_size,
        offset,
    )
    .await
    .map_err(DomainError::internal)?;
    transaction.commit().await.map_err(DomainError::internal)?;
    Ok(TenantMemberListResponse {
        items,
        total,
        page,
        page_size,
    })
}

async fn hash_password_blocking_for_reset(password: String) -> Result<String, DomainError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(DomainError::internal)?
        .map_err(DomainError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_status_to_manual_disabled_reason() {
        assert_eq!(manual_disabled_reason("disabled"), Some("manual"));
        assert_eq!(manual_disabled_reason("active"), None);
    }
}
