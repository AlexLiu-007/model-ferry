use crate::api::error::ApiError;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("{0}")]
    InvalidRequestMessage(&'static str),
    #[error("invalid currency")]
    InvalidCurrency,
    #[error("billing schedule not found")]
    ScheduleNotFound,
    #[error("model alias name is immutable")]
    ModelAliasNameImmutable,
    #[error("conflict")]
    Conflict,
    #[error("model version required")]
    ModelVersionRequired,
    #[error("provider not found")]
    ProviderNotFound,
    #[error("resource not found")]
    NotFound,
    #[error("operation failed")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl DomainError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::invalid_request(),
            Self::InvalidRequestMessage(message) => {
                ApiError::invalid_request_with_message(*message)
            }
            Self::InvalidCurrency => ApiError::invalid_currency(),
            Self::ScheduleNotFound => ApiError::new(
                axum::http::StatusCode::BAD_REQUEST,
                "schedule_not_found",
                "billing schedule not found",
            ),
            Self::ModelAliasNameImmutable => ApiError::model_alias_name_immutable(),
            Self::Conflict => ApiError::conflict(),
            Self::ModelVersionRequired => ApiError::model_version_required(),
            Self::ProviderNotFound => ApiError::provider_not_found(),
            Self::NotFound => ApiError::not_found(),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "admin data operation failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}

pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.code())
        .is_some_and(|code| code.as_ref() == "23505")
}

pub fn is_foreign_key_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database_error| database_error.code())
        .is_some_and(|code| code.as_ref() == "23503")
}

pub fn like_pattern(keyword: &str) -> String {
    let escaped = keyword
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub const MAX_EMAIL_CHARS: usize = 254;

pub fn email_is_valid(email: &str) -> bool {
    let length = email.chars().count();
    length > 0
        && length <= MAX_EMAIL_CHARS
        && !email.chars().any(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
}

pub fn email_shape_is_valid(email: &str) -> bool {
    email_is_valid(email) && !email.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_pattern_escapes_wildcards_and_backslashes() {
        assert_eq!(like_pattern("gpt-4o"), "%gpt-4o%");
        assert_eq!(like_pattern(r"a%b_c\d"), r"%a\%b\_c\\d%");
    }
}
