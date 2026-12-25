use crate::modules::email_verification::code::generate_code;
use crate::modules::email_verification::dto::{
    EmailCodePurpose, SendEmailCodeRequest, SendEmailCodeResponse,
};
use crate::modules::email_verification::repository;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::settings::{dto as settings_dto, service as settings_service};
use crate::modules::tenant_invites::{
    repository as invite_repository, validation as invite_validation,
};
use crate::modules::users::{repository as user_repository, validation as user_validation};
use crate::state::AppState;
use chrono::Utc;
use lettre::message::{header::ContentType, Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::SmtpTransport;
use lettre::Address;
use lettre::Transport;
use mf_config::{Config, SmtpTlsMode};
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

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
        if !self.registration_enabled().await? {
            return Err(PortalError::RegistrationDisabled);
        }
        let (email, context_id) = match purpose {
            EmailCodePurpose::TenantRegister => {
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
                (email.to_owned(), None)
            }
            EmailCodePurpose::MemberRegister => {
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
                (invite.email, Some(invite.id))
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
            if let Err(error) = deliver_smtp(Arc::clone(&self.config), email.clone(), code).await {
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

async fn deliver_smtp(config: Arc<Config>, to: String, code: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || send_smtp(&config, &to, &code))
        .await
        .map_err(|error| format!("mail task failed: {error}"))?
}

fn send_smtp(config: &Config, to: &str, code: &str) -> Result<(), String> {
    let smtp = config
        .smtp
        .as_ref()
        .ok_or_else(|| "SMTP is not configured".to_owned())?;
    let from_address: Address = smtp
        .from
        .parse()
        .map_err(|error| format!("invalid SMTP_FROM: {error}"))?;
    let to_address: Address = to
        .parse()
        .map_err(|error| format!("invalid recipient address: {error}"))?;
    let minutes = repository::CODE_TTL_SECS / 60;
    let email = Message::builder()
        .from(Mailbox::new(Some("Model Ferry".to_owned()), from_address))
        .to(Mailbox::new(None, to_address))
        .subject("Model Ferry verification code")
        .header(ContentType::TEXT_PLAIN)
        .date_now()
        .body(format!(
            "Your Model Ferry verification code is {code}.\n\
             It expires in {minutes} minutes. If you did not request this code, ignore this email.\n"
        ))
        .map_err(|error| format!("failed to build email: {error}"))?;

    let builder = match smtp.tls {
        SmtpTlsMode::Tls => SmtpTransport::relay(&smtp.host),
        SmtpTlsMode::StartTls => SmtpTransport::starttls_relay(&smtp.host),
        SmtpTlsMode::None => Ok(SmtpTransport::builder_dangerous(&smtp.host)),
    }
    .map_err(|error| format!("failed to configure SMTP transport: {error}"))?;
    let mut builder = builder
        .port(smtp.port)
        .timeout(Some(Duration::from_secs(10)));
    if let (Some(username), Some(password)) = (&smtp.username, &smtp.password) {
        builder = builder.credentials(Credentials::new(
            username.clone(),
            password.expose().to_owned(),
        ));
    }
    builder
        .build()
        .send(&email)
        .map(|_| ())
        .map_err(|error| format!("SMTP delivery failed: {error}"))
}
