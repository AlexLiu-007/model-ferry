use crate::api::error::ApiError;
use axum::http::StatusCode;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BillingPreviewError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("model alias not found")]
    AliasNotFound,
    #[error("model version not found")]
    VersionNotFound,
    #[error("price book not found for alias")]
    PriceBookNotFound,
    #[error("invalid price book: {0}")]
    InvalidPriceBook(String),
    #[error("invalid usage mapping: {0}")]
    InvalidMapping(String),
    #[error("missing fx rate for currency {0}")]
    MissingFx(String),
    #[error("group not found")]
    GroupNotFound,
    #[error("billing calculation overflow")]
    Overflow,
    #[error("operation failed")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl BillingPreviewError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "invalid request",
            ),
            Self::AliasNotFound => ApiError::new(
                StatusCode::BAD_REQUEST,
                "alias_not_found",
                "model alias not found",
            ),
            Self::VersionNotFound => ApiError::new(
                StatusCode::BAD_REQUEST,
                "version_not_found",
                "model version not found",
            ),
            Self::PriceBookNotFound => ApiError::new(
                StatusCode::BAD_REQUEST,
                "price_book_not_found",
                "price book not found for alias",
            ),
            Self::InvalidPriceBook(_) => ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_price_book",
                "invalid price book",
            ),
            Self::InvalidMapping(_) => ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_mapping",
                "invalid usage mapping",
            ),
            Self::MissingFx(_) => ApiError::new(
                StatusCode::BAD_REQUEST,
                "fx_missing",
                "fx rate missing for pricing currency",
            ),
            Self::GroupNotFound => ApiError::new(
                StatusCode::BAD_REQUEST,
                "group_not_found",
                "group not found",
            ),
            Self::Overflow => ApiError::new(
                StatusCode::BAD_REQUEST,
                "calculation_overflow",
                "billing calculation overflow",
            ),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "billing preview failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}
