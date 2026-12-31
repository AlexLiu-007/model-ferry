//! Google Service Account 认证：解析 JSON/PEM 私钥，签发 RS256 JWT 断言，
//! 向 OAuth2 token 端点换取 access token，并按渠道密钥/配置缓存至过期前。

use crate::snapshot::{ChannelCfg, ChannelKeyCfg};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

pub const DEFAULT_SERVICE_ACCOUNT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
pub const DEFAULT_SERVICE_ACCOUNT_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
const JWT_LIFETIME_SECONDS: i64 = 3600;
const TOKEN_EXPIRY_MARGIN_SECONDS: i64 = 60;
const TOKEN_EXCHANGE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_CACHE_ENTRIES: usize = 1024;

#[derive(Clone, Debug)]
pub struct ServiceAccountCredential {
    pub client_email: String,
    pub private_key: String,
    pub token_uri: Option<String>,
}

#[derive(Serialize)]
struct JwtClaims {
    iss: String,
    scope: String,
    aud: String,
    iat: i64,
    exp: i64,
}

#[derive(Deserialize)]
struct ServiceAccountJson {
    #[serde(default)]
    client_email: Option<String>,
    #[serde(default)]
    private_key: Option<String>,
    #[serde(default)]
    token_uri: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Clone, Debug)]
struct CachedToken {
    access_token: String,
    expires_at: i64,
}

/// 按渠道密钥 id + 密文 + Service Account 配置缓存 access token（进程内）。
#[derive(Default)]
pub struct ServiceAccountTokenCache {
    inner: Mutex<HashMap<String, CachedToken>>,
}

impl ServiceAccountTokenCache {
    pub async fn resolve(
        &self,
        http: &reqwest::Client,
        channel: &ChannelCfg,
        channel_key: &ChannelKeyCfg,
        secret: &str,
    ) -> Result<String, String> {
        let cache_key = cache_key(channel, channel_key);
        let now = chrono::Utc::now().timestamp();
        if let Ok(guard) = self.inner.lock() {
            if let Some(cached) = guard.get(&cache_key) {
                if cached.expires_at > now {
                    return Ok(cached.access_token.clone());
                }
            }
        }
        let credential = parse_credential(secret, &channel.service_account_email)?;
        let token_uri = resolve_token_uri(&credential, &channel.service_account_token_uri);
        validate_token_uri(&token_uri)?;
        let scope = resolve_scope(&channel.service_account_scope);
        let assertion = build_assertion(&credential, &scope, &token_uri, now)?;
        let (access_token, expires_in) =
            exchange_token(http, &token_uri, &assertion, TOKEN_EXCHANGE_TIMEOUT).await?;
        let expires_at = cache_expiry(now, expires_in);
        if let Ok(mut guard) = self.inner.lock() {
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.retain(|_, item| item.expires_at > now);
            }
            guard.insert(
                cache_key,
                CachedToken {
                    access_token: access_token.clone(),
                    expires_at,
                },
            );
        }
        Ok(access_token)
    }
}

fn cache_key(channel: &ChannelCfg, channel_key: &ChannelKeyCfg) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}",
        channel.id,
        channel_key.id,
        channel_key.secret_ciphertext,
        channel.service_account_email,
        channel.service_account_token_uri,
        channel.service_account_scope
    )
}

fn cache_expiry(now: i64, expires_in: i64) -> i64 {
    let expires_in = expires_in.max(1);
    let ttl = if expires_in > TOKEN_EXPIRY_MARGIN_SECONDS {
        expires_in - TOKEN_EXPIRY_MARGIN_SECONDS
    } else {
        (expires_in / 2).max(1)
    };
    now + ttl
}

fn normalize_private_key(value: &str) -> String {
    value.replace("\\n", "\n").trim().to_owned()
}

pub fn parse_credential(
    secret: &str,
    configured_email: &str,
) -> Result<ServiceAccountCredential, String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Err("service account secret is empty".to_owned());
    }
    let configured_email = configured_email.trim();
    if trimmed.starts_with('{') {
        let parsed: ServiceAccountJson = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid service account JSON: {err}"))?;
        let email = parsed
            .client_email
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(configured_email)
            .to_owned();
        if email.is_empty() {
            return Err("service account client_email is missing".to_owned());
        }
        let private_key = parsed
            .private_key
            .as_deref()
            .map(normalize_private_key)
            .unwrap_or_default();
        if private_key.is_empty() {
            return Err("service account private_key is missing".to_owned());
        }
        let token_uri = parsed
            .token_uri
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        return Ok(ServiceAccountCredential {
            client_email: email,
            private_key,
            token_uri,
        });
    }
    if trimmed.contains("PRIVATE KEY") {
        if configured_email.is_empty() {
            return Err(
                "service account email is required when the channel secret is a PEM private key"
                    .to_owned(),
            );
        }
        return Ok(ServiceAccountCredential {
            client_email: configured_email.to_owned(),
            private_key: normalize_private_key(trimmed),
            token_uri: None,
        });
    }
    Err("service account secret must be a Service Account JSON key or PEM private key".to_owned())
}

fn resolve_token_uri(credential: &ServiceAccountCredential, configured: &str) -> String {
    let configured = configured.trim();
    if !configured.is_empty() {
        return configured.to_owned();
    }
    if let Some(uri) = credential
        .token_uri
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return uri.to_owned();
    }
    DEFAULT_SERVICE_ACCOUNT_TOKEN_URI.to_owned()
}

fn resolve_scope(configured: &str) -> String {
    let configured = configured.trim();
    if configured.is_empty() {
        DEFAULT_SERVICE_ACCOUNT_SCOPE.to_owned()
    } else {
        configured.to_owned()
    }
}

fn validate_token_uri(token_uri: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(token_uri)
        .map_err(|_| "service account token_uri is not a valid URL".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("service account token_uri must use http or https".to_owned());
    }
    Ok(())
}

pub fn build_assertion(
    credential: &ServiceAccountCredential,
    scope: &str,
    token_uri: &str,
    now: i64,
) -> Result<String, String> {
    let claims = JwtClaims {
        iss: credential.client_email.clone(),
        scope: scope.to_owned(),
        aud: token_uri.to_owned(),
        iat: now,
        exp: now + JWT_LIFETIME_SECONDS,
    };
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("JWT".to_owned());
    let key = EncodingKey::from_rsa_pem(credential.private_key.as_bytes())
        .map_err(|err| format!("invalid service account private key: {err}"))?;
    encode(&header, &claims, &key)
        .map_err(|err| format!("failed to sign service account JWT: {err}"))
}

async fn exchange_token(
    http: &reqwest::Client,
    token_uri: &str,
    assertion: &str,
    timeout: Duration,
) -> Result<(String, i64), String> {
    let request = http
        .post(token_uri)
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", assertion),
        ]);
    let response = tokio::time::timeout(timeout, request.send())
        .await
        .map_err(|_| "service account token exchange timed out".to_owned())?
        .map_err(|err| format!("service account token exchange failed: {err}"))?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let summary = token_error_summary(&body);
        return Err(format!(
            "service account token exchange failed ({}): {summary}",
            status.as_u16()
        ));
    }
    let parsed: TokenResponse = serde_json::from_str(&body)
        .map_err(|_| "invalid service account token response".to_owned())?;
    if parsed.access_token.trim().is_empty() {
        return Err("service account token response has empty access_token".to_owned());
    }
    Ok((
        parsed.access_token,
        parsed.expires_in.unwrap_or(JWT_LIFETIME_SECONDS),
    ))
}

fn token_error_summary(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        let error = value
            .get("error")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let description = value
            .get("error_description")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let summary = match (error.is_empty(), description.is_empty()) {
            (false, false) => format!("{error}: {description}"),
            (false, true) => error.to_owned(),
            (true, false) => description.to_owned(),
            (true, true) => String::new(),
        };
        if !summary.is_empty() {
            return crate::upstream::truncate_utf8(&summary, 256);
        }
    }
    crate::upstream::truncate_utf8(body.trim(), 256)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Form, State};
    use axum::routing::post;
    use axum::{Json, Router};
    use rand::rngs::OsRng;
    use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
    use rsa::RsaPrivateKey;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tokio::net::TcpListener;

    fn test_service_account_json() -> (String, String) {
        let private_key = RsaPrivateKey::new(&mut OsRng, 2048).expect("generate key");
        let private_pem = private_key
            .to_pkcs8_pem(LineEnding::LF)
            .expect("encode private pem")
            .to_string();
        let public_pem = private_key
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .expect("encode public pem");
        let secret = json!({
            "type": "service_account",
            "client_email": "bot@example.iam.gserviceaccount.com",
            "private_key": private_pem,
            "token_uri": "https://oauth2.googleapis.com/token"
        })
        .to_string();
        (secret, public_pem)
    }

    fn test_channel(service_account_token_uri: &str) -> ChannelCfg {
        ChannelCfg {
            id: "channel-1".to_owned(),
            name: "vertex".to_owned(),
            base_url:
                "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1"
                    .to_owned(),
            protocol_base_urls: Default::default(),
            cost_discount_bp: 10_000,
            status: "active".to_owned(),
            auth_type: "service_account".to_owned(),
            auth_header_name: "Authorization".to_owned(),
            auth_value_prefix: "Bearer ".to_owned(),
            auth_query_name: String::new(),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            service_account_email: String::new(),
            service_account_token_uri: service_account_token_uri.to_owned(),
            service_account_scope: String::new(),
            keys: Vec::new(),
        }
    }

    fn test_channel_key(secret_ciphertext: &str) -> ChannelKeyCfg {
        ChannelKeyCfg {
            id: "key-1".to_owned(),
            channel_id: "channel-1".to_owned(),
            label: "default".to_owned(),
            secret_ciphertext: secret_ciphertext.to_owned(),
            status: "active".to_owned(),
            weight: 1,
            expires_at: None,
        }
    }

    #[test]
    fn builds_signed_jwt_with_expected_claims() {
        let (secret, public_pem) = test_service_account_json();
        let credential = parse_credential(&secret, "").expect("parse credential");
        let token_uri = resolve_token_uri(&credential, "");
        assert_eq!(token_uri, DEFAULT_SERVICE_ACCOUNT_TOKEN_URI);
        let scope = resolve_scope("");
        assert_eq!(scope, DEFAULT_SERVICE_ACCOUNT_SCOPE);
        let assertion = build_assertion(&credential, &scope, &token_uri, 1_700_000_000)
            .expect("build assertion");
        assert_eq!(assertion.split('.').count(), 3);
        let decoding_key =
            jsonwebtoken::DecodingKey::from_rsa_pem(public_pem.as_bytes()).expect("decoding key");
        let mut validation = jsonwebtoken::Validation::new(Algorithm::RS256);
        validation.validate_exp = false;
        validation.set_audience(&[token_uri.as_str()]);
        let decoded =
            jsonwebtoken::decode::<serde_json::Value>(&assertion, &decoding_key, &validation)
                .expect("verify signature");
        assert_eq!(decoded.claims["iss"], "bot@example.iam.gserviceaccount.com");
        assert_eq!(decoded.claims["scope"], scope);
        assert_eq!(decoded.claims["aud"], token_uri);
        assert_eq!(decoded.claims["iat"], 1_700_000_000);
        assert_eq!(decoded.claims["exp"], 1_700_003_600);
        assert_eq!(decoded.header.alg, Algorithm::RS256);
    }

    #[test]
    fn parses_pem_private_key_with_configured_email_and_rejects_invalid_secret() {
        let private_key = RsaPrivateKey::new(&mut OsRng, 2048).expect("generate key");
        let private_pem = private_key
            .to_pkcs8_pem(LineEnding::LF)
            .expect("encode private pem")
            .to_string();
        let credential = parse_credential(&private_pem, "bot@example.com").expect("pem credential");
        assert_eq!(credential.client_email, "bot@example.com");
        assert!(credential.token_uri.is_none());
        assert!(parse_credential(&private_pem, "").is_err());
        assert!(parse_credential("not-a-key", "bot@example.com").is_err());
        assert!(parse_credential("{}", "bot@example.com").is_err());
    }

    #[tokio::test]
    async fn exchanges_token_and_caches_until_expiry() {
        #[derive(Clone, Default)]
        struct MockState {
            calls: Arc<Mutex<Vec<HashMap<String, String>>>>,
        }
        async fn token_handler(
            State(state): State<MockState>,
            Form(form): Form<HashMap<String, String>>,
        ) -> Json<serde_json::Value> {
            state.calls.lock().expect("lock").push(form);
            Json(json!({
                "access_token": "mock-access-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            }))
        }
        let state = MockState::default();
        let app = Router::new()
            .route("/token", post(token_handler))
            .with_state(state.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let token_uri = format!("http://{addr}/token");
        let (secret, _) = test_service_account_json();
        let channel = test_channel(&token_uri);
        let channel_key = test_channel_key("v1:ciphertext");
        let http = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client");
        let cache = ServiceAccountTokenCache::default();

        let first = cache
            .resolve(&http, &channel, &channel_key, &secret)
            .await
            .expect("first token");
        let second = cache
            .resolve(&http, &channel, &channel_key, &secret)
            .await
            .expect("cached token");
        assert_eq!(first, "mock-access-token");
        assert_eq!(second, "mock-access-token");
        let calls = state.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1, "token must be cached");
        assert_eq!(
            calls[0].get("grant_type").map(String::as_str),
            Some("urn:ietf:params:oauth:grant-type:jwt-bearer")
        );
        let assertion = calls[0].get("assertion").expect("assertion");
        assert_eq!(assertion.split('.').count(), 3);
    }

    #[tokio::test]
    async fn token_exchange_error_is_reported_without_leaking_assertion() {
        async fn error_handler() -> (axum::http::StatusCode, Json<serde_json::Value>) {
            (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(json!({
                    "error": "invalid_grant",
                    "error_description": "Invalid JWT Signature."
                })),
            )
        }
        let app = Router::new().route("/token", post(error_handler));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let token_uri = format!("http://{addr}/token");
        let (secret, _) = test_service_account_json();
        let channel = test_channel(&token_uri);
        let channel_key = test_channel_key("v1:ciphertext");
        let http = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client");
        let cache = ServiceAccountTokenCache::default();
        let error = cache
            .resolve(&http, &channel, &channel_key, &secret)
            .await
            .expect_err("exchange error");
        assert!(error.contains("invalid_grant"), "{error}");
        assert!(!error.contains("eyJ"), "{error}");
    }
}
