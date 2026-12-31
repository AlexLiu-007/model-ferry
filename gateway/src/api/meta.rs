//! 请求来源元信息：TCP peer / 可信代理转发头解析出的客户端 IP 与 User-Agent。
//! 通过 extension 注入管线，并随 usage 事件落库到 `usage_requests` 详情。

use crate::state::AppState;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;
use mf_config::{normalize_ip, TrustedProxies};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

const FORWARDED_FOR: &str = "x-forwarded-for";
const REAL_IP: &str = "x-real-ip";
const MAX_FORWARDED_ENTRIES: usize = 64;
const MAX_USER_AGENT_CHARS: usize = 512;
const TRACE_ID_HEADER: &str = "x-trace-id";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestMeta {
    pub client_ip: Option<IpAddr>,
    pub user_agent: String,
}

/// 从请求头读取合法 `x-trace-id`，缺失/非法时生成新的 `mf-xxxxxxx-xxxxxx` 请求标识。
pub fn trace_id_from_headers(headers: &HeaderMap) -> String {
    headers
        .get(TRACE_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 128
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        })
        .map(str::to_owned)
        .unwrap_or_else(mf_obs::request_id::generate_candidate)
}

pub async fn request_meta_middleware(
    State(state): State<Arc<AppState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect_info| normalize_ip(connect_info.0.ip()));
    let client_ip = resolve_client_ip(peer, request.headers(), &state.config.trusted_proxies);
    let user_agent = user_agent_from_headers(request.headers());
    request.extensions_mut().insert(RequestMeta {
        client_ip,
        user_agent,
    });
    next.run(request).await
}

pub fn resolve_client_ip(
    peer: Option<IpAddr>,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let peer = peer.map(normalize_ip)?;
    if trusted.is_empty() || !trusted.is_trusted(peer) {
        return Some(peer);
    }
    if let Some(forwarded) = resolve_forwarded_for(headers, trusted) {
        return Some(forwarded);
    }
    if let Some(real_ip) = resolve_header_ip(headers, REAL_IP) {
        return Some(real_ip);
    }
    Some(peer)
}

fn resolve_forwarded_for(headers: &HeaderMap, trusted: &TrustedProxies) -> Option<IpAddr> {
    let value = headers.get(FORWARDED_FOR)?.to_str().ok()?;
    let entries: Vec<&str> = value.split(',').map(str::trim).collect();
    if entries.is_empty() || entries.len() > MAX_FORWARDED_ENTRIES {
        return None;
    }
    for entry in entries.iter().rev() {
        let candidate = parse_ip(entry)?;
        if !trusted.is_trusted(candidate) {
            return Some(candidate);
        }
    }
    None
}

fn resolve_header_ip(headers: &HeaderMap, name: &str) -> Option<IpAddr> {
    let value = headers.get(name)?.to_str().ok()?.trim();
    if value.is_empty() || value.len() > 64 {
        return None;
    }
    parse_ip(value)
}

fn parse_ip(value: &str) -> Option<IpAddr> {
    let value = value.trim();
    let value = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(value);
    value.parse::<IpAddr>().ok().map(normalize_ip)
}

pub fn user_agent_from_headers(headers: &HeaderMap) -> String {
    let Some(raw) = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
    else {
        return String::new();
    };
    raw.chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_USER_AGENT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderName, HeaderValue};

    fn trusted(raw: &str) -> TrustedProxies {
        TrustedProxies::parse(Some(raw)).expect("trusted proxies")
    }

    fn headers(entries: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in entries {
            headers.insert(
                HeaderName::from_bytes(name.as_bytes()).expect("header name"),
                HeaderValue::from_str(value).expect("header value"),
            );
        }
        headers
    }

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().expect("ip address"))
    }

    #[test]
    fn resolves_peer_forwarded_and_real_ip_with_trust_rules() {
        let peer = "127.0.0.1".parse().expect("peer");
        assert_eq!(
            resolve_client_ip(
                Some(peer),
                &headers(&[(FORWARDED_FOR, "203.0.113.9")]),
                &trusted("")
            ),
            Some(peer)
        );
        let proxy_trusted = trusted("10.0.0.0/8,127.0.0.1");
        assert_eq!(
            resolve_client_ip(
                Some(peer),
                &headers(&[(FORWARDED_FOR, "198.51.100.7, 10.0.0.5, 10.0.0.6")]),
                &proxy_trusted
            ),
            ip("198.51.100.7")
        );
        assert_eq!(
            resolve_client_ip(
                Some(peer),
                &headers(&[
                    (FORWARDED_FOR, "10.0.0.5, 10.0.0.6"),
                    (REAL_IP, "192.0.2.10")
                ]),
                &proxy_trusted
            ),
            ip("192.0.2.10")
        );
        assert_eq!(
            resolve_client_ip(
                Some(peer),
                &headers(&[(FORWARDED_FOR, "not-an-ip, 10.0.0.5")]),
                &proxy_trusted
            ),
            Some(peer)
        );
        assert_eq!(
            resolve_client_ip(
                Some("::1".parse().expect("peer v6")),
                &headers(&[(FORWARDED_FOR, "2001:db8::1, ::1")]),
                &trusted("::1/128")
            ),
            ip("2001:db8::1")
        );
        assert_eq!(resolve_client_ip(None, &headers(&[]), &trusted("")), None);
    }

    #[test]
    fn sanitizes_and_truncates_user_agent() {
        assert_eq!(user_agent_from_headers(&HeaderMap::new()), "");
        assert_eq!(
            user_agent_from_headers(&headers(&[("user-agent", "  codex_cli_rs/0.1  ")])),
            "codex_cli_rs/0.1"
        );
        let long = "a".repeat(MAX_USER_AGENT_CHARS + 20);
        assert_eq!(
            user_agent_from_headers(&headers(&[("user-agent", &long)]))
                .chars()
                .count(),
            MAX_USER_AGENT_CHARS
        );
    }
}
