use crate::api::error::ApiError;
use crate::modules::auth::credential::CredentialError;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("account is disabled")]
    AccountDisabled,
    #[error("too many failed login attempts")]
    TooManyAttempts,
    #[error("authentication required")]
    Unauthorized,
    #[error("internal authentication error")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl From<CredentialError> for AuthError {
    fn from(error: CredentialError) -> Self {
        match error {
            CredentialError::InvalidRequest => Self::InvalidRequest,
            other => Self::Internal(Box::new(other)),
        }
    }
}

impl AuthError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::invalid_request(),
            Self::InvalidCredentials => ApiError::invalid_credentials(),
            Self::AccountDisabled => ApiError::account_disabled(),
            Self::TooManyAttempts => ApiError::new(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "too_many_attempts",
                "too many failed login attempts, please try again later",
            ),
            Self::Unauthorized => ApiError::unauthorized(),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "authentication operation failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::auth::service::{initial_admin_decision, InitialAdminDecision};

    #[test]
    fn initial_admin_decision_and_error_mapping() {
        assert_eq!(initial_admin_decision(false), InitialAdminDecision::Create);
        assert_eq!(
            initial_admin_decision(true),
            InitialAdminDecision::SkipExisting
        );

        assert_eq!(
            AuthError::InvalidRequest.api_error(),
            ApiError::invalid_request()
        );
        assert_eq!(
            AuthError::InvalidCredentials.api_error(),
            ApiError::invalid_credentials()
        );
        assert_eq!(
            AuthError::AccountDisabled.api_error(),
            ApiError::account_disabled()
        );
        assert_eq!(
            AuthError::Unauthorized.api_error(),
            ApiError::unauthorized()
        );
        assert_eq!(
            AuthError::internal(std::io::Error::other("storage")).api_error(),
            ApiError::internal_error()
        );
    }
}
