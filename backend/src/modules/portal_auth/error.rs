use crate::api::error::ApiError;
use crate::modules::auth::credential::CredentialError;
use crate::modules::common::DomainError;
use axum::http::StatusCode;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PortalError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("account is disabled")]
    AccountDisabled,
    #[error("forbidden")]
    Forbidden,
    #[error("member-created key cannot be assigned")]
    KeyAssignForbidden,
    #[error("conflict")]
    Conflict,
    #[error("key secret unavailable")]
    KeySecretUnavailable,
    #[error("new password cannot reuse a recent password")]
    PasswordReused,
    #[error("resource not found")]
    NotFound,
    #[error("registration is disabled")]
    RegistrationDisabled,
    #[error("member invites are disabled")]
    InvitesDisabled,
    #[error("verification code is invalid or expired")]
    InvalidVerificationCode,
    #[error("too many requests")]
    TooManyRequests,
    #[error("failed to send verification email")]
    EmailDeliveryFailed,
    #[error("failed to send password reset email")]
    PasswordResetEmailFailed,
    #[error("authentication required")]
    Unauthorized,
    #[error("internal portal error")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl From<CredentialError> for PortalError {
    fn from(error: CredentialError) -> Self {
        match error {
            CredentialError::InvalidRequest => Self::InvalidRequest,
            other => Self::Internal(Box::new(other)),
        }
    }
}

impl From<DomainError> for PortalError {
    fn from(error: DomainError) -> Self {
        match error {
            DomainError::InvalidRequest
            | DomainError::InvalidRequestMessage(_)
            | DomainError::ModelAliasNameImmutable
            | DomainError::ScheduleNotFound
            | DomainError::InvalidCurrency => Self::InvalidRequest,
            DomainError::Conflict | DomainError::ModelVersionRequired => Self::Conflict,
            DomainError::ProviderNotFound => Self::InvalidRequest,
            DomainError::NotFound => Self::NotFound,
            DomainError::Internal(source) => Self::Internal(source),
        }
    }
}

impl PortalError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::invalid_request(),
            Self::InvalidCredentials => ApiError::invalid_credentials(),
            Self::AccountDisabled => ApiError::account_disabled(),
            Self::Forbidden => ApiError::forbidden(),
            Self::KeyAssignForbidden => ApiError::key_assign_forbidden(),
            Self::Conflict => ApiError::conflict(),
            Self::KeySecretUnavailable => ApiError::key_secret_unavailable(),
            Self::PasswordReused => ApiError::new(
                StatusCode::BAD_REQUEST,
                "password_reused",
                "new password cannot reuse a recent password",
            ),
            Self::NotFound => ApiError::not_found(),
            Self::RegistrationDisabled => ApiError::new(
                StatusCode::FORBIDDEN,
                "registration_disabled",
                "registration is disabled",
            ),
            Self::InvitesDisabled => ApiError::new(
                StatusCode::FORBIDDEN,
                "invites_disabled",
                "member invites are disabled",
            ),
            Self::InvalidVerificationCode => ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_verification_code",
                "verification code is invalid or expired",
            ),
            Self::TooManyRequests => ApiError::too_many_requests(),
            Self::EmailDeliveryFailed => ApiError::new(
                StatusCode::BAD_GATEWAY,
                "email_delivery_failed",
                "failed to send verification email",
            ),
            Self::PasswordResetEmailFailed => ApiError::new(
                StatusCode::BAD_GATEWAY,
                "email_delivery_failed",
                "failed to send password reset email",
            ),
            Self::Unauthorized => ApiError::unauthorized(),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "portal operation failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}
