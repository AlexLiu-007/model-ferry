use crate::modules::auth::password::{generate_temporary_password, hash_password};
use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::email_is_valid;
use crate::modules::mail::{self, templates};
use crate::modules::portal_auth::dto::AuthenticatedPortalUser;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::{ROLE_MEMBER, ROLE_OWNER};
use crate::modules::settings::{dto as settings_dto, service as settings_service};
use crate::modules::tenant_invites::dto::{
    CreateInviteRequest, InviteCreatedResponse, InviteListResponse,
};
use crate::modules::tenant_invites::{repository, validation};
use crate::modules::users::dto::TenantMemberListResponse;
use crate::modules::users::repository as user_repository;
use crate::modules::users::service as user_service;
use crate::state::AppState;
use chrono::{DateTime, TimeDelta, Utc};
use mf_config::Config;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub fn member_is_removable(role: &str, removed_at: Option<DateTime<Utc>>) -> bool {
    role == ROLE_MEMBER && removed_at.is_none()
}

pub struct TenantInvitesService {
    pool: PgPool,
    portal_public_url: Option<String>,
    config: Arc<Config>,
}

impl TenantInvitesService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            portal_public_url: state.config.portal_public_url.clone(),
            config: Arc::clone(&state.config),
        }
    }

    pub async fn create(
        &self,
        actor: &AuthenticatedPortalUser,
        request: CreateInviteRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<InviteCreatedResponse, PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        if !settings_service::get_bool(&self.pool, settings_dto::KEY_PORTAL_INVITE_ENABLED, true)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::InvitesDisabled);
        }
        let email = request.email.trim();
        if !email_is_valid(email) {
            return Err(PortalError::InvalidRequest);
        }
        let ttl = request
            .expires_in_seconds
            .unwrap_or(validation::INVITE_DEFAULT_TTL_SECONDS);
        if !validation::ttl_is_valid(ttl) {
            return Err(PortalError::InvalidRequest);
        }
        let lifetime = TimeDelta::try_seconds(ttl).ok_or(PortalError::InvalidRequest)?;
        let expires_at = Utc::now()
            .checked_add_signed(lifetime)
            .ok_or(PortalError::InvalidRequest)?;
        let (token, token_hash) = validation::generate_invite_token();

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        if user_repository::email_exists(&mut transaction, email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        if repository::pending_invite_exists(&mut transaction, actor.tenant_id, email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let (id, expires_at) = repository::insert_invite(
            &mut transaction,
            actor.tenant_id,
            email,
            &token_hash,
            actor.user_id,
            expires_at,
        )
        .await
        .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(actor.user_id),
            action: "member_invite_created",
            target_type: "member_invite",
            target_id: Some(id.to_string()),
            detail: json!({
                "email": email,
                "tenant_id": actor.tenant_id,
                "expires_at": expires_at,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(InviteCreatedResponse {
            id,
            email: email.to_owned(),
            url: validation::invite_url(self.portal_public_url.as_deref(), &token),
            token,
            expires_at,
        })
    }

    pub async fn list(
        &self,
        actor: &AuthenticatedPortalUser,
        page: i64,
        page_size: i64,
        status: Option<String>,
    ) -> Result<InviteListResponse, PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(PortalError::InvalidRequest);
        }
        if let Some(value) = status.as_deref() {
            if !validation::invite_status_is_valid(value) {
                return Err(PortalError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(PortalError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let total = repository::count_invites(&mut transaction, actor.tenant_id, status.as_deref())
            .await
            .map_err(PortalError::internal)?;
        let items = repository::list_invites(
            &mut transaction,
            actor.tenant_id,
            status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(InviteListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn revoke(
        &self,
        actor: &AuthenticatedPortalUser,
        invite_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let invite =
            repository::find_for_tenant_for_update(&mut transaction, actor.tenant_id, invite_id)
                .await
                .map_err(PortalError::internal)?
                .ok_or(PortalError::NotFound)?;
        if invite.status != "pending" && invite.status != "expired" {
            return Err(PortalError::Conflict);
        }
        if !repository::revoke_invite(&mut transaction, invite_id)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(actor.user_id),
            action: "member_invite_revoked",
            target_type: "member_invite",
            target_id: Some(invite_id.to_string()),
            detail: json!({ "email": invite.email, "tenant_id": actor.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(())
    }

    pub async fn list_members(
        &self,
        actor: &AuthenticatedPortalUser,
        page: i64,
        page_size: i64,
        keyword: Option<String>,
    ) -> Result<TenantMemberListResponse, PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        user_service::list_tenant_members(&self.pool, actor.tenant_id, page, page_size, keyword)
            .await
            .map_err(PortalError::from)
    }

    pub async fn reset_member_password(
        &self,
        actor: &AuthenticatedPortalUser,
        member_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        if self.config.smtp.is_none() {
            return Err(PortalError::PasswordResetEmailFailed);
        }
        let temporary_password = generate_temporary_password();
        let password_hash = hash_password_blocking(temporary_password.clone()).await?;
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let member = user_repository::find_tenant_member_for_update(
            &mut transaction,
            actor.tenant_id,
            member_id,
        )
        .await
        .map_err(PortalError::internal)?
        .ok_or(PortalError::NotFound)?;
        if !member_is_removable(&member.role, member.removed_at) {
            return Err(PortalError::InvalidRequest);
        }
        if !user_repository::update_portal_user_password_hash(
            &mut transaction,
            member_id,
            &password_hash,
            true,
        )
        .await
        .map_err(PortalError::internal)?
        {
            return Err(PortalError::NotFound);
        }
        user_repository::revoke_user_portal_sessions(&mut transaction, member_id)
            .await
            .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(actor.user_id),
            action: "member_password_reset",
            target_type: "user",
            target_id: Some(member_id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "member_id": member_id,
                "email": &member.email,
                "display_name": &member.display_name,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        let template = templates::password_reset(
            &member.display_name,
            &member.email,
            &temporary_password,
            self.portal_public_url.as_deref(),
            false,
        );
        mail::send_email(&self.config, vec![member.email.clone()], template)
            .await
            .map_err(|error| {
                tracing::error!(
                    error = %mf_obs::redact_credentials(&error),
                    "failed to send member password reset email"
                );
                PortalError::PasswordResetEmailFailed
            })?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(())
    }

    pub async fn remove_member(
        &self,
        actor: &AuthenticatedPortalUser,
        member_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let member = user_repository::find_tenant_member_for_update(
            &mut transaction,
            actor.tenant_id,
            member_id,
        )
        .await
        .map_err(PortalError::internal)?
        .ok_or(PortalError::NotFound)?;
        if member.removed_at.is_some() {
            return Err(PortalError::NotFound);
        }
        if !member_is_removable(&member.role, member.removed_at) {
            return Err(PortalError::InvalidRequest);
        }
        if !user_repository::mark_member_removed(&mut transaction, member_id, actor.user_id)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::NotFound);
        }
        user_repository::revoke_user_portal_sessions(&mut transaction, member_id)
            .await
            .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: "user",
            actor_id: Some(actor.user_id),
            action: "member_removed",
            target_type: "user",
            target_id: Some(member_id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "member_id": member_id,
                "email": &member.email,
                "display_name": &member.display_name,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(())
    }
}

async fn hash_password_blocking(password: String) -> Result<String, PortalError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(PortalError::internal)?
        .map_err(PortalError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_members_are_removable() {
        assert!(member_is_removable("member", None));
        assert!(!member_is_removable("member", Some(Utc::now())));
        assert!(!member_is_removable("owner", None));
        assert!(!member_is_removable("owner", Some(Utc::now())));
    }
}
