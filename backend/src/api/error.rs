use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use std::borrow::Cow;

#[derive(Debug, Serialize)]
struct ErrorEnvelope<'a> {
    error: ErrorDetail<'a>,
}

#[derive(Debug, Serialize)]
struct ErrorDetail<'a> {
    code: &'static str,
    message: &'a str,
    request_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: Cow<'static, str>,
}

impl ApiError {
    pub fn new(
        status: StatusCode,
        code: &'static str,
        message: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "resource not found")
    }

    pub fn method_not_allowed() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "method not allowed",
        )
    }

    pub fn service_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "service_unavailable",
            "database unavailable",
        )
    }

    pub fn invalid_request() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "invalid request",
        )
    }

    pub fn invalid_request_with_message(message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_request", message)
    }

    pub fn invalid_currency() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_currency",
            "currency must be CNY or USD",
        )
    }

    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden", "forbidden")
    }

    pub fn key_assign_forbidden() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "key_assign_forbidden",
            "成员创建的 Key 不支持分配",
        )
    }

    pub fn model_alias_name_immutable() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "model_alias_name_immutable",
            "模型别名创建后不可修改，请重新创建",
        )
    }

    pub fn conflict() -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", "conflict")
    }

    pub fn key_secret_unavailable() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "key_secret_unavailable",
            "该 Key 创建于密文存储启用前，无法查看完整值，请重新创建",
        )
    }

    pub fn model_version_required() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "model_version_required",
            "该模型暂无版本，请先在版本管理中创建版本",
        )
    }

    pub fn provider_not_found() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "provider_not_found",
            "provider not found",
        )
    }

    pub fn too_many_requests() -> Self {
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "too many requests",
        )
    }

    pub fn cannot_modify_self() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "cannot_modify_self",
            "cannot modify own role or status",
        )
    }

    pub fn invalid_credentials() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "invalid credentials",
        )
    }

    pub fn account_disabled() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "account_disabled",
            "account is disabled",
        )
    }

    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "authentication required",
        )
    }

    pub fn internal_error() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "internal server error",
        )
    }

    pub fn into_response(self, request_id: &str) -> Response {
        let body = ErrorEnvelope {
            error: ErrorDetail {
                code: self.code,
                message: &self.message,
                request_id: request_id.to_owned(),
            },
        };
        (self.status, Json(body)).into_response()
    }
}
