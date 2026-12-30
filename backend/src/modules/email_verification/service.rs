use crate::modules::email_verification::code::generate_code;
use crate::modules::email_verification::dto::{
    EmailCodePurpose, SendEmailCodeRequest, SendEmailCodeResponse,
};
use crate::modules::email_verification::repository;
use crate::modules::mail::{self, templates};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::repository as portal_repository;
use crate::modules::settings::{dto as settings_dto, service as settings_service};
use crate::modules::tenant_invites::{
    repository as invite_repository, validation as invite_validation,
};
use crate::modules::users::{repository as user_repository, validation as user_validation};
use crate::state::AppState;
use chrono::Utc;
use mf_config::Config;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;

pub struct EmailVerificationService {
    pool: PgPool,
    config: Arc<Config>,
}

impl EmailVerificationService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            config: Arc::clone(&state.config),
        }
    }

    async fn registration_enabled(&self) -> Result<bool, PortalError> {
        settings_service::get_bool(
            &self.pool,
            settings_dto::KEY_PORTAL_REGISTRATION_ENABLED,
            true,
        )
        .await
        .map_err(PortalError::internal)
    }

    pub async fn send(
        &self,
        request: SendEmailCodeRequest,
        _request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<SendEmailCodeResponse, PortalError> {
        let purpose =
            EmailCodePurpose::parse(&request.purpose).ok_or(PortalError::InvalidRequest)?;
        let (email, context_id, tenant_name, invite_url) = match purpose {
            EmailCodePurpose::TenantRegister => {
                if !self.registration_enabled().await? {
                    return Err(PortalError::RegistrationDisabled);
                }
                let email = request
                    .email
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or(PortalError::InvalidRequest)?;
                if !user_validation::email_is_valid(email) {
                    return Err(PortalError::InvalidRequest);
                }
                let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
                if user_repository::email_exists(&mut connection, email)
                    .await
                    .map_err(PortalError::internal)?
                {
                    return Err(PortalError::Conflict);
                }
                (email.to_owned(), None, None, None)
            }
            EmailCodePurpose::MemberRegister => {
                if !self.registration_enabled().await? {
                    return Err(PortalError::RegistrationDisabled);
                }
                let token = request
                    .token
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or(PortalError::InvalidRequest)?;
                let token_hash = invite_validation::hash_invite_token(token)
                    .ok_or(PortalError::InvalidRequest)?;
                let invite = invite_repository::find_by_token_hash(&self.pool, &token_hash)
                    .await
                    .map_err(PortalError::internal)?
                    .ok_or(PortalError::InvalidRequest)?;
                if !invite_validation::invite_usable(&invite.status, invite.expires_at, Utc::now())
                {
                    return Err(PortalError::InvalidRequest);
                }
                if invite.tenant_status != "active" {
                    return Err(PortalError::Forbidden);
                }
                let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
                if user_repository::email_exists(&mut connection, &invite.email)
                    .await
                    .map_err(PortalError::internal)?
                {
                    return Err(PortalError::Conflict);
                }
                let invite_url =
                    invite_validation::invite_url(self.config.portal_public_url.as_deref(), token);
                (
                    invite.email,
                    Some(invite.id),
                    Some(invite.tenant_name),
                    Some(invite_url),
                )
            }
            EmailCodePurpose::PortalLogin => {
                let email = request
                    .email
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or(PortalError::InvalidRequest)?;
                if !user_validation::email_is_valid(email) {
                    return Err(PortalError::InvalidRequest);
                }
                let eligible = portal_repository::find_user_by_email(&self.pool, email)
                    .await
                    .map_err(PortalError::internal)?
                    .is_some_and(|record| {
                        record.removed_at.is_none()
                            && record.status == "active"
                            && record.tenant_status == "active"
                    });
                if !eligible {
                    return Ok(SendEmailCodeResponse {
                        expires_in: repository::CODE_TTL_SECS as u64,
                        dev_code: None,
                    });
                }
                (email.to_owned(), None, None, None)
            }
        };

        let code = generate_code();
        let Some(code_id) = repository::issue_code(
            &self.pool,
            purpose.as_str(),
            &email,
            context_id,
            &code,
            client_ip,
        )
        .await
        .map_err(PortalError::internal)?
        else {
            return Err(PortalError::TooManyRequests);
        };

        if self.config.smtp.is_some() {
            let minutes = repository::CODE_TTL_SECS / 60;
            let template = match purpose {
                EmailCodePurpose::TenantRegister => {
                    templates::tenant_register_code(&email, &code, minutes)
                }
                EmailCodePurpose::MemberRegister => templates::member_register_code(
                    tenant_name.as_deref().unwrap_or_default(),
                    &email,
                    &code,
                    minutes,
                    invite_url.as_deref(),
                ),
                EmailCodePurpose::PortalLogin => templates::portal_login_code(&code, minutes),
            };
            if let Err(error) = mail::send_email(&self.config, vec![email.clone()], template).await
            {
                let _ = repository::delete_code(&self.pool, code_id).await;
                tracing::error!(
                    error = %mf_obs::redact_credentials(&error),
                    "failed to deliver email verification code"
                );
                return Err(PortalError::EmailDeliveryFailed);
            }
            Ok(SendEmailCodeResponse {
                expires_in: repository::CODE_TTL_SECS as u64,
                dev_code: None,
            })
        } else {
            tracing::warn!(
                email = %email,
                purpose = purpose.as_str(),
                code = %code,
                "dev email verification code (SMTP is not configured)"
            );
            Ok(SendEmailCodeResponse {
                expires_in: repository::CODE_TTL_SECS as u64,
                dev_code: Some(code),
            })
        }
    }
}
