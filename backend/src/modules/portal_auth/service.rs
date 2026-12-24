use crate::modules::auth::credential::{
    self, ChallengeResponse, CredentialEnvelope, CredentialKeys, CredentialPurpose, PasswordPayload,
};
use crate::modules::auth::password::{
    hash_password, password_is_valid, verify_password, DUMMY_PASSWORD_HASH,
};
use crate::modules::auth::repository::{insert_audit, insert_audit_on, AuditEntry};
use crate::modules::auth::token::{self, TokenIssuer};
use crate::modules::common::is_unique_violation;
use crate::modules::portal_auth::dto::{
    AuthenticatedPortalUser, PortalLoginResponse, PortalLoginUser, PortalMeResponse,
    PortalMeTenant, PortalMeUser, RegisterMemberRequest, RegisterResponse, RegisterTenantRequest,
    RegistrationInfoResponse,
};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::repository::{self, NewPortalSession};
use crate::modules::portal_auth::validation;
use crate::modules::settings::{dto as settings_dto, service as settings_service};
use crate::modules::tenant_invites::{
    repository as invite_repository, validation as invite_validation,
};
use crate::modules::tenants::{repository as tenant_repository, service as tenant_service};
use crate::modules::users::{repository as user_repository, validation as user_validation};
use crate::state::AppState;
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub const ROLE_OWNER: &str = "owner";
pub const ROLE_MEMBER: &str = "member";
pub const REGISTERED_VIA_PORTAL_SIGNUP: &str = "portal_signup";
pub const REGISTERED_VIA_MEMBER_INVITE: &str = "member_invite";

pub struct PortalAuthService {
    pool: PgPool,
    issuer: TokenIssuer,
    credentials: Arc<CredentialKeys>,
}

impl PortalAuthService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            issuer: TokenIssuer::new(
                state.config.jwt_secret.expose().to_owned(),
                state.config.jwt_ttl_seconds,
            ),
            credentials: Arc::clone(&state.credentials),
        }
    }

    /// 注册开关固定读 primary（读己之写）；行缺失回退默认 true。
    async fn registration_enabled(&self) -> Result<bool, PortalError> {
        settings_service::get_bool(
            &self.pool,
            settings_dto::KEY_PORTAL_REGISTRATION_ENABLED,
            true,
        )
        .await
        .map_err(PortalError::internal)
    }

    async fn ensure_registration_enabled(&self) -> Result<(), PortalError> {
        if self.registration_enabled().await? {
            Ok(())
        } else {
            Err(PortalError::RegistrationDisabled)
        }
    }

    pub async fn credential_challenge(
        &self,
        purpose: CredentialPurpose,
    ) -> Result<ChallengeResponse, PortalError> {
        credential::issue_challenge(&self.pool, &self.credentials, purpose)
            .await
            .map_err(PortalError::from)
    }

    async fn decrypt_credential<T: DeserializeOwned>(
        &self,
        purpose: CredentialPurpose,
        envelope: &CredentialEnvelope,
    ) -> Result<T, PortalError> {
        credential::decrypt_request(&self.pool, &self.credentials, purpose, envelope)
            .await
            .map_err(PortalError::from)
    }

    pub async fn register_tenant(
        &self,
        request: RegisterTenantRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RegisterResponse, PortalError> {
        self.ensure_registration_enabled().await?;
        if !validation::tenant_registration_fields_valid(
            &request.name,
            request.slug.as_deref(),
            request.contact_email.as_deref(),
            request.contact_phone.as_deref(),
            &request.email,
            &request.display_name,
        ) {
            return Err(PortalError::InvalidRequest);
        }
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::TenantRegister, &request.credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(payload.password).await?;

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        if user_repository::email_exists(&mut transaction, &request.email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let slug = match request.slug.as_deref() {
            Some(slug) => {
                if tenant_repository::slug_exists_for_other_tenant(&mut transaction, None, slug)
                    .await
                    .map_err(PortalError::internal)?
                {
                    return Err(PortalError::Conflict);
                }
                slug.to_owned()
            }
            None => {
                let mut chosen = None;
                for candidate in validation::auto_slug_candidates() {
                    if !tenant_repository::slug_exists_for_other_tenant(
                        &mut transaction,
                        None,
                        &candidate,
                    )
                    .await
                    .map_err(PortalError::internal)?
                    {
                        chosen = Some(candidate);
                        break;
                    }
                }
                chosen.ok_or(PortalError::Conflict)?
            }
        };
        let tenant = tenant_service::insert_tenant_with_wallet(
            &mut transaction,
            &request.name,
            &slug,
            request.contact_email.as_deref(),
            request.contact_phone.as_deref(),
            "",
        )
        .await
        .map_err(PortalError::from)?;
        let user_id = match user_repository::insert_portal_user(
            &mut transaction,
            tenant.id,
            &request.email,
            &request.display_name,
            &password_hash,
            ROLE_OWNER,
            REGISTERED_VIA_PORTAL_SIGNUP,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(PortalError::Conflict),
            Err(error) => return Err(PortalError::internal(error)),
        };
        let tenant_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "tenant_registered",
            target_type: "tenant",
            target_id: Some(tenant.id.to_string()),
            detail: json!({ "name": &tenant.name, "slug": &tenant.slug }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &tenant_audit)
            .await
            .map_err(PortalError::internal)?;
        let user_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "portal_user_registered",
            target_type: "user",
            target_id: Some(user_id.to_string()),
            detail: json!({
                "email": &request.email,
                "role": ROLE_OWNER,
                "tenant_id": tenant.id,
                "registered_via": REGISTERED_VIA_PORTAL_SIGNUP,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &user_audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(RegisterResponse {
            tenant_id: tenant.id,
            user_id,
        })
    }

    pub async fn registration_info(
        &self,
        token: &str,
    ) -> Result<RegistrationInfoResponse, PortalError> {
        let registration_enabled = self.registration_enabled().await?;
        let token_hash =
            invite_validation::hash_invite_token(token).ok_or(PortalError::InvalidRequest)?;
        let invite = invite_repository::find_by_token_hash(&self.pool, &token_hash)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::InvalidRequest)?;
        if !invite_validation::invite_usable(&invite.status, invite.expires_at, Utc::now()) {
            return Err(PortalError::InvalidRequest);
        }
        if invite.tenant_status != "active" {
            return Err(PortalError::Forbidden);
        }
        Ok(RegistrationInfoResponse {
            invitation_type: "member_invite",
            tenant_name: invite.tenant_name,
            email: invite.email,
            expires_at: invite.expires_at,
            registration_enabled,
        })
    }

    pub async fn register_member(
        &self,
        request: RegisterMemberRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RegisterResponse, PortalError> {
        self.ensure_registration_enabled().await?;
        if !validation::member_registration_fields_valid(&request.email, &request.display_name) {
            return Err(PortalError::InvalidRequest);
        }
        let token_hash = invite_validation::hash_invite_token(&request.token)
            .ok_or(PortalError::InvalidRequest)?;
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::MemberRegister, &request.credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(payload.password).await?;

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let invite = invite_repository::lock_by_token_hash(&mut transaction, &token_hash)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::InvalidRequest)?;
        if !invite_validation::invite_usable(&invite.status, invite.expires_at, Utc::now())
            || !invite_validation::invite_email_matches(&invite.email, &request.email)
        {
            return Err(PortalError::InvalidRequest);
        }
        if invite.tenant_status != "active" {
            return Err(PortalError::Forbidden);
        }
        if user_repository::email_exists(&mut transaction, &request.email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let user_id = match user_repository::insert_portal_user(
            &mut transaction,
            invite.tenant_id,
            &request.email,
            &request.display_name,
            &password_hash,
            ROLE_MEMBER,
            REGISTERED_VIA_MEMBER_INVITE,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(PortalError::Conflict),
            Err(error) => return Err(PortalError::internal(error)),
        };
        if !invite_repository::accept_invite(&mut transaction, invite.id, user_id)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::InvalidRequest);
        }
        let user_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "portal_user_registered",
            target_type: "user",
            target_id: Some(user_id.to_string()),
            detail: json!({
                "email": &request.email,
                "role": ROLE_MEMBER,
                "tenant_id": invite.tenant_id,
                "registered_via": REGISTERED_VIA_MEMBER_INVITE,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &user_audit)
            .await
            .map_err(PortalError::internal)?;
        let invite_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "member_invite_accepted",
            target_type: "member_invite",
            target_id: Some(invite.id.to_string()),
            detail: json!({ "email": &request.email, "tenant_id": invite.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &invite_audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(RegisterResponse {
            tenant_id: invite.tenant_id,
            user_id,
        })
    }

    pub async fn login(
        &self,
        email: &str,
        credential: &CredentialEnvelope,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<PortalLoginResponse, PortalError> {
        let email = email.trim();
        if !user_validation::email_is_valid(email) {
            return Err(PortalError::InvalidRequest);
        }
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::PortalLogin, credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let record = repository::find_user_by_email(&self.pool, email)
            .await
            .map_err(PortalError::internal)?;
        let Some(record) = record else {
            let _ =
                verify_password_blocking(payload.password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(email, None, None, "unknown_account", request_id, client_ip)
                .await;
            return Err(PortalError::InvalidCredentials);
        };
        let Some(password_hash) = record.password_hash.clone() else {
            let _ =
                verify_password_blocking(payload.password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "no_password",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::InvalidCredentials);
        };
        if !verify_password_blocking(payload.password, password_hash).await? {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "bad_password",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::InvalidCredentials);
        }
        if record.status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::AccountDisabled);
        }
        if record.tenant_status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "tenant_disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::Forbidden);
        }

        let issued = self
            .issuer
            .issue(record.id, &record.role)
            .map_err(PortalError::internal)?;
        let session_id = Uuid::new_v4();
        let session = NewPortalSession {
            id: session_id,
            user_id: record.id,
            token_jti: issued.claims.jti.clone(),
            expires_at: issued.expires_at,
        };
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(record.id),
            action: "portal_login_success",
            target_type: "portal_session",
            target_id: Some(session_id.to_string()),
            detail: json!({
                "email": &record.email,
                "tenant_id": record.tenant_id,
                "role": &record.role,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        repository::create_session_with_audit(&self.pool, &session, &audit)
            .await
            .map_err(PortalError::internal)?;
        Ok(PortalLoginResponse {
            token: issued.token,
            expires_at: issued.expires_at,
            user: PortalLoginUser {
                id: record.id,
                email: record.email,
                display_name: record.display_name,
                role: record.role,
                tenant_id: record.tenant_id,
                tenant_name: record.tenant_name,
            },
        })
    }

    pub async fn authenticate(&self, token: &str) -> Result<AuthenticatedPortalUser, PortalError> {
        let user = self.authenticate_session(token).await?;
        if let Some(error) = session_status_error(&user.user_status, &user.tenant_status) {
            return Err(error);
        }
        Ok(user)
    }

    pub async fn authenticate_session(
        &self,
        token: &str,
    ) -> Result<AuthenticatedPortalUser, PortalError> {
        let claims = self
            .issuer
            .validate(token)
            .map_err(|_| PortalError::Unauthorized)?;
        if !token::portal_role_allowed(&claims.role) {
            return Err(PortalError::Unauthorized);
        }
        let subject = Uuid::parse_str(&claims.sub).map_err(|_| PortalError::Unauthorized)?;
        let session = repository::find_session(&self.pool, &claims.jti, subject)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::Unauthorized)?;
        if !token::portal_role_allowed(&session.role) {
            return Err(PortalError::Unauthorized);
        }
        Ok(AuthenticatedPortalUser {
            user_id: session.user_id,
            tenant_id: session.tenant_id,
            email: session.email,
            display_name: session.display_name,
            role: session.role,
            user_status: session.user_status,
            tenant_name: session.tenant_name,
            tenant_slug: session.tenant_slug,
            tenant_status: session.tenant_status,
            session_id: session.session_id,
            token_jti: session.token_jti,
        })
    }

    pub fn me(&self, user: &AuthenticatedPortalUser) -> PortalMeResponse {
        PortalMeResponse {
            user: PortalMeUser {
                id: user.user_id,
                email: user.email.clone(),
                display_name: user.display_name.clone(),
                role: user.role.clone(),
                tenant_id: user.tenant_id,
            },
            tenant: PortalMeTenant {
                id: user.tenant_id,
                name: user.tenant_name.clone(),
                slug: user.tenant_slug.clone(),
                status: user.tenant_status.clone(),
            },
        }
    }

    pub async fn logout(
        &self,
        user: &AuthenticatedPortalUser,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user.user_id),
            action: "portal_logout",
            target_type: "portal_session",
            target_id: Some(user.session_id.to_string()),
            detail: json!({ "email": &user.email, "tenant_id": user.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        let revoked = repository::revoke_session_with_audit(&self.pool, &user.token_jti, &audit)
            .await
            .map_err(PortalError::internal)?;
        if !revoked {
            return Err(PortalError::Unauthorized);
        }
        Ok(())
    }

    async fn audit_login_failure(
        &self,
        email: &str,
        user_id: Option<Uuid>,
        tenant_id: Option<Uuid>,
        reason: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) {
        let audit = AuditEntry {
            actor_type: "anonymous",
            actor_id: None,
            action: "portal_login_failed",
            target_type: "user",
            target_id: user_id.map(|id| id.to_string()),
            detail: json!({ "email": email, "tenant_id": tenant_id, "reason": reason }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        if let Err(error) = insert_audit(&self.pool, &audit).await {
            tracing::error!(
                error = %mf_obs::redact_credentials(&error.to_string()),
                "failed to persist portal login failure audit"
            );
        }
    }
}

pub fn session_status_error(user_status: &str, tenant_status: &str) -> Option<PortalError> {
    if user_status != "active" {
        return Some(PortalError::AccountDisabled);
    }
    if tenant_status != "active" {
        return Some(PortalError::Forbidden);
    }
    None
}

async fn hash_password_blocking(password: String) -> Result<String, PortalError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(PortalError::internal)?
        .map_err(PortalError::internal)
}

async fn verify_password_blocking(
    password: String,
    encoded_hash: String,
) -> Result<bool, PortalError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &encoded_hash))
        .await
        .map_err(PortalError::internal)?
        .map_err(PortalError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_status_maps_disabled_entities_to_403() {
        assert!(session_status_error("active", "active").is_none());
        assert!(matches!(
            session_status_error("disabled", "active"),
            Some(PortalError::AccountDisabled)
        ));
        assert!(matches!(
            session_status_error("disabled", "disabled"),
            Some(PortalError::AccountDisabled)
        ));
        assert!(matches!(
            session_status_error("active", "disabled"),
            Some(PortalError::Forbidden)
        ));
    }
}
