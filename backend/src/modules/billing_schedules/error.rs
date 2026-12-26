use crate::api::error::ApiError;
use axum::http::StatusCode;
use axum::response::Response;
use std::error::Error;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BillingScheduleError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("invalid schedule")]
    InvalidSchedule,
    #[error("schedule name exists")]
    NameExists,
    #[error("schedule is in use by {0} model price(s)")]
    InUse(i64),
    #[error("resource not found")]
    NotFound,
    #[error("operation failed")]
    Internal(#[source] Box<dyn Error + Send + Sync>),
}

impl BillingScheduleError {
    pub fn internal(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    pub fn api_error(&self) -> ApiError {
        match self {
            Self::InvalidRequest => ApiError::invalid_request(),
            Self::InvalidSchedule => ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_schedule",
                "invalid schedule",
            ),
            Self::NameExists => ApiError::new(
                StatusCode::CONFLICT,
                "schedule_name_exists",
                "schedule name already exists",
            ),
            Self::InUse(count) => ApiError::new(
                StatusCode::CONFLICT,
                "schedule_in_use",
                format!("该时段规则正被 {count} 个模型价格使用，无法删除"),
            ),
            Self::NotFound => ApiError::not_found(),
            Self::Internal(_) => ApiError::internal_error(),
        }
    }

    pub fn into_response(self, request_id: &str) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(
                error = %mf_obs::redact_credentials(&source.to_string()),
                "billing schedule operation failed"
            );
        }
        self.api_error().into_response(request_id)
    }
}
