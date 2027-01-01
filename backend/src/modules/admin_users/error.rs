use crate::api::error::ApiError;
use crate::modules::auth::credential::CredentialError;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AdminUsersError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("conflict")]
    Conflict,
    #[error("new password cannot reuse a recent password")]
    PasswordReused,
    #[error("resource not found")]
    NotFound,
    #[error("cannot modify self")]
    CannotModifySelf,
    #[error("administrator management failed")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl From<CredentialError> for AdminUsersError {
    fn from(error: CredentialError) -> Self {
        match error {
            CredentialError::InvalidRequest => Self::InvalidRequest,
            other => Self::Internal(Box::new(other)),
        }
    }
}

impl AdminUsersError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::invalid_request(),
            Self::Conflict => ApiError::conflict(),
            Self::PasswordReused => ApiError::new(
                axum::http::StatusCode::BAD_REQUEST,
                "password_reused",
                "new password cannot reuse a recent password",
            ),
            Self::NotFound => ApiError::not_found(),
            Self::CannotModifySelf => ApiError::cannot_modify_self(),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "administrator management operation failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}
