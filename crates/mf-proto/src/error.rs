//! 协议错误类型：库内错误 `ProtoError` 与可渲染的 `ProtocolError`。

use serde_json::{json, Value};

/// 已映射为 HTTP 语义的协议错误（入口适配器负责按自身格式渲染）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    pub http_status: u16,
    pub code: String,
    pub error_type: String,
    pub message: String,
    pub param: Option<String>,
}

impl ProtocolError {
    pub fn new(
        http_status: u16,
        code: impl Into<String>,
        error_type: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            http_status,
            code: code.into(),
            error_type: error_type.into(),
            message: message.into(),
            param: None,
        }
    }

    pub fn bad_request(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(400, code, "invalid_request_error", message)
    }

    pub fn with_param(mut self, param: impl Into<String>) -> Self {
        self.param = Some(param.into());
        self
    }

    pub fn unsupported_capability(field: &str, protocol: &str) -> Self {
        Self::new(
            400,
            "unsupported_capability",
            "invalid_request_error",
            format!(
                "unsupported_capability: `{field}` is not supported for protocol `{protocol}`."
            ),
        )
        .with_param(field)
    }

    /// OpenAI 风格（通用）错误体。
    pub fn to_openai_json(&self) -> Value {
        json!({
            "error": {
                "message": self.message,
                "type": self.error_type,
                "param": self.param,
                "code": self.code
            }
        })
    }
}

/// 协议库内部错误（解析/构建/校验失败）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtoError {
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("missing required parameter: {0}")]
    MissingField(String),
    #[error("unsupported_capability: `{field}` is not supported for protocol `{protocol}`")]
    UnsupportedCapability { field: String, protocol: String },
    #[error("unknown protocol: {0}")]
    UnknownProtocol(String),
    #[error("invalid upstream response: {0}")]
    InvalidResponse(String),
    #[error("invalid SSE event: {0}")]
    InvalidEvent(String),
}

impl ProtoError {
    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::InvalidRequest(message.into())
    }

    pub fn missing_field(field: impl Into<String>) -> Self {
        Self::MissingField(field.into())
    }

    pub fn unsupported_capability(field: impl Into<String>, protocol: impl Into<String>) -> Self {
        Self::UnsupportedCapability {
            field: field.into(),
            protocol: protocol.into(),
        }
    }

    /// 转换为可渲染的协议错误（入口按自身格式输出）。
    pub fn to_protocol_error(&self) -> ProtocolError {
        match self {
            ProtoError::UnsupportedCapability { field, protocol } => {
                ProtocolError::unsupported_capability(field, protocol)
            }
            ProtoError::InvalidRequest(message) => {
                ProtocolError::bad_request("invalid_request_error", message.clone())
            }
            ProtoError::MissingField(field) => ProtocolError::bad_request(
                "invalid_request_error",
                format!("Missing required parameter: {field}."),
            )
            .with_param(field.clone()),
            ProtoError::UnknownProtocol(protocol) => ProtocolError::new(
                501,
                "protocol_not_supported",
                "invalid_request_error",
                format!("Protocol `{protocol}` is not supported."),
            ),
            ProtoError::InvalidResponse(message) | ProtoError::InvalidEvent(message) => {
                ProtocolError::new(502, "upstream_error", "upstream_error", message.clone())
            }
        }
    }
}

impl From<ProtoError> for ProtocolError {
    fn from(error: ProtoError) -> Self {
        error.to_protocol_error()
    }
}
