//! OpenAI 兼容错误体。

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use serde_json::json;

#[derive(Clone, Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    pub error_type: String,
    pub param: Option<String>,
    pub retry_after: Option<u64>,
    /// 响应附加头（限流作用域等；不参与协议 JSON 主体）。
    pub extra_headers: Vec<(&'static str, String)>,
    /// 上游原始错误体（用于 4xx 透传）
    pub passthrough_body: Option<Bytes>,
    pub passthrough_content_type: Option<String>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        let error_type = match status.as_u16() {
            401 => "invalid_request_error",
            403 => "invalid_request_error",
            402 => "insufficient_quota",
            404 => "invalid_request_error",
            429 => "rate_limit_error",
            500..=599 => "server_error",
            _ => "invalid_request_error",
        };
        Self {
            status,
            code: code.to_owned(),
            message: message.into(),
            error_type: error_type.to_owned(),
            param: None,
            retry_after: None,
            extra_headers: Vec::new(),
            passthrough_body: None,
            passthrough_content_type: None,
        }
    }

    pub fn with_type(mut self, error_type: &str) -> Self {
        self.error_type = error_type.to_owned();
        self
    }

    pub fn with_param(mut self, param: &str) -> Self {
        self.param = Some(param.to_owned());
        self
    }

    pub fn with_retry_after(mut self, seconds: u64) -> Self {
        self.retry_after = Some(seconds);
        self
    }

    pub fn with_header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.extra_headers.push((name, value.into()));
        self
    }

    fn append_headers(extra_headers: &[(&'static str, String)], response: &mut Response) {
        let headers = response.headers_mut();
        for (name, value) in extra_headers {
            if let Ok(parsed) = HeaderValue::from_str(value) {
                headers.insert(*name, parsed);
            }
        }
    }

    pub fn invalid_api_key() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_api_key",
            "Incorrect API key provided.",
        )
    }

    pub fn forbidden(code: &str, message: &str) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_request_error", message)
    }

    pub fn rate_limit(code: &str, message: &str) -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, code, message)
            .with_type("rate_limit_error")
            .with_retry_after(60)
    }

    pub fn unavailable(code: &str, message: &str) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, code, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", message)
    }

    pub fn upstream(status: StatusCode, message: &str) -> Self {
        Self::new(status, "upstream_error", message)
    }

    pub fn to_protocol_error(&self) -> mf_proto::ProtocolError {
        mf_proto::ProtocolError {
            http_status: self.status.as_u16(),
            code: self.code.clone(),
            error_type: self.error_type.clone(),
            message: self.message.clone(),
            param: self.param.clone(),
        }
    }

    /// 按入口协议格式输出错误（OpenAI `{error:{...}}` / Anthropic `{type:"error",error:{...}}`）。
    /// 同协议透传的上游原始错误体（`passthrough_body`）保持原样输出。
    pub fn into_protocol_response(self, entry_protocol: &str) -> Response {
        if self.passthrough_body.is_some() {
            return self.into_response();
        }
        let retry_after = self.retry_after;
        let protocol_error = self.to_protocol_error();
        let (status, body) = mf_proto::entry::render_error(entry_protocol, &protocol_error);
        let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, Json(body)).into_response();
        if let Some(seconds) = retry_after {
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
        }
        Self::append_headers(&self.extra_headers, &mut response);
        response
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} ({}): {}",
            self.code,
            self.status.as_u16(),
            self.message
        )
    }
}

impl std::error::Error for ApiError {}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let retry_after = self.retry_after;
        let extra_headers = self.extra_headers;
        if let Some(body) = self.passthrough_body {
            let content_type = self
                .passthrough_content_type
                .unwrap_or_else(|| "application/json".to_owned());
            let mut response = Response::new(axum::body::Body::from(body));
            *response.status_mut() = self.status;
            if let Ok(value) = HeaderValue::from_str(&content_type) {
                response.headers_mut().insert(header::CONTENT_TYPE, value);
            }
            if let Some(seconds) = retry_after {
                if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                    response.headers_mut().insert(header::RETRY_AFTER, value);
                }
            }
            Self::append_headers(&extra_headers, &mut response);
            return response;
        }
        let body = json!({
            "error": {
                "message": self.message,
                "type": self.error_type,
                "param": self.param,
                "code": self.code,
            }
        });
        let mut response = (self.status, Json(body)).into_response();
        if let Some(seconds) = retry_after {
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
        }
        Self::append_headers(&extra_headers, &mut response);
        response
    }
}
