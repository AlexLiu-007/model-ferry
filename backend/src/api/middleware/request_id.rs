use crate::api::middleware::client_ip::ClientIp;
use axum::extract::Request;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use std::fmt;
use std::net::IpAddr;
use std::time::Instant;
use tracing::Instrument;
use uuid::Uuid;

pub const REQUEST_ID_HEADER: &str = "x-request-id";

const MAX_REQUEST_ID_LEN: usize = 128;

const QUIET_REQUEST_PATHS: &[&str] = &[
    "/livez",
    "/readyz",
    "/healthz",
    "/metrics",
    "/internal/gateway/v1/snapshot",
    "/internal/gateway/v1/nodes/heartbeat",
];

fn should_log_request(path: &str) -> bool {
    !QUIET_REQUEST_PATHS.contains(&path)
}

#[derive(Clone, Debug)]
pub struct RequestId(pub String);

fn is_valid_request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_REQUEST_ID_LEN
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
        })
}

fn resolve_request_id(request: &Request) -> String {
    request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| is_valid_request_id(value))
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string())
}

struct ClientIpField(Option<IpAddr>);

impl fmt::Display for ClientIpField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(ip) => write!(f, "{ip}"),
            None => f.write_str("-"),
        }
    }
}

pub async fn request_id_middleware(mut request: Request, next: Next) -> Response {
    let request_id = resolve_request_id(&request);
    let client_ip = request
        .extensions()
        .get::<ClientIp>()
        .and_then(|client_ip| client_ip.0);
    request
        .extensions_mut()
        .insert(RequestId(request_id.clone()));
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let started = Instant::now();
    let log_request = should_log_request(&path);
    let span = if log_request {
        tracing::info_span!(
            "request",
            request_id = %request_id,
            method = %method,
            path = %path,
            client_ip = %ClientIpField(client_ip)
        )
    } else {
        tracing::debug_span!(
            "request",
            request_id = %request_id,
            method = %method,
            path = %path,
            client_ip = %ClientIpField(client_ip)
        )
    };
    let mut response = next.run(request).instrument(span.clone()).await;
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response
            .headers_mut()
            .insert(HeaderName::from_static(REQUEST_ID_HEADER), value);
    }
    if log_request {
        tracing::info!(
            parent: &span,
            status = response.status().as_u16(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            "request completed"
        );
    } else {
        tracing::debug!(
            parent: &span,
            status = response.status().as_u16(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            "request completed"
        );
    }
    response
}
