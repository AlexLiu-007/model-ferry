use crate::state::AppState;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use mf_config::{normalize_ip, TrustedProxies};
use std::net::{IpAddr, SocketAddr};

const FORWARDED_FOR: &str = "x-forwarded-for";
const REAL_IP: &str = "x-real-ip";
const MAX_FORWARDED_ENTRIES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

pub async fn client_ip_middleware(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect_info| normalize_ip(connect_info.0.ip()));
    let client_ip = resolve_client_ip(peer, request.headers(), &state.config.trusted_proxies);
    request.extensions_mut().insert(ClientIp(client_ip));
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
        assert_eq!(
            resolve_client_ip(
                Some(peer),
                &headers(&[(FORWARDED_FOR, "203.0.113.9")]),
                &trusted("10.0.0.0/8")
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
                    (FORWARDED_FOR, "198.51.100.7, 10.0.0.5"),
                    (REAL_IP, "192.0.2.10")
                ]),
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
                Some(peer),
                &headers(&[(REAL_IP, "192.0.2.10")]),
                &proxy_trusted
            ),
            ip("192.0.2.10")
        );
        assert_eq!(
            resolve_client_ip(
                Some("::1".parse().expect("peer v6")),
                &headers(&[(FORWARDED_FOR, "2001:db8::1, ::1")]),
                &trusted("::1/128")
            ),
            ip("2001:db8::1")
        );
        assert_eq!(
            resolve_client_ip(
                Some("::ffff:127.0.0.1".parse().expect("mapped peer")),
                &headers(&[]),
                &trusted("127.0.0.0/8")
            ),
            ip("127.0.0.1")
        );
        assert_eq!(resolve_client_ip(None, &headers(&[]), &trusted("")), None);
    }
}
