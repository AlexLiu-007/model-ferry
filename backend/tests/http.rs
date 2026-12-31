use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use mf_admin::{build_app, AppState, DbPools};
use mf_config::Config;
use serde_json::Value;
use tower::ServiceExt;

const UNREACHABLE_DATABASE: &str = "postgres://user:secret@127.0.0.1:1/mf_primary";

fn test_app() -> axum::Router {
    let config = Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(UNREACHABLE_DATABASE.to_owned()),
        "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
        _ => None,
    })
    .expect("load test config");
    let pools = DbPools::connect(UNREACHABLE_DATABASE, None, Some(2)).expect("build pools");
    build_app(AppState::new(pools, config).expect("build state"))
}

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), 4096)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

fn response_request_id(response: &axum::response::Response) -> String {
    response
        .headers()
        .get("x-request-id")
        .expect("request id header")
        .to_str()
        .expect("ascii request id")
        .to_owned()
}

fn assert_mf_request_id(value: &str) {
    assert!(
        mf_obs::request_id::is_valid(value),
        "expected mf-xxxxxxx-xxxxxx request id, got {value}"
    );
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .body(Body::empty())
        .expect("build request")
}

#[tokio::test]
async fn livez_ok_and_readyz_unavailable_without_database() {
    let app = test_app();

    let response = app
        .clone()
        .oneshot(get("/livez"))
        .await
        .expect("livez response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await["status"], "ok");

    let started = std::time::Instant::now();
    let response = app.oneshot(get("/readyz")).await.expect("readyz response");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    let request_id = response_request_id(&response);
    assert_mf_request_id(&request_id);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "service_unavailable");
    assert_eq!(body["error"]["request_id"], request_id);
}

#[tokio::test]
async fn error_envelope_and_request_id_propagation() {
    let app = test_app();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/no-such-route")
                .header("x-request-id", "mf-test001-a1b2c3")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("not found response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response_request_id(&response), "mf-test001-a1b2c3");
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "not_found");
    assert_eq!(body["error"]["request_id"], "mf-test001-a1b2c3");
    assert!(!body["error"]["message"]
        .as_str()
        .expect("message")
        .is_empty());

    let response = app
        .clone()
        .oneshot(get("/no-such-route"))
        .await
        .expect("generated request id response");
    let generated = response_request_id(&response);
    assert_mf_request_id(&generated);
    assert_eq!(body_json(response).await["error"]["request_id"], generated);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/no-such-route")
                .header("x-request-id", "test-123")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("legacy request id response");
    let replaced_legacy = response_request_id(&response);
    assert_mf_request_id(&replaced_legacy);
    assert_eq!(
        body_json(response).await["error"]["request_id"],
        replaced_legacy
    );

    let oversized = "a".repeat(1024);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/no-such-route")
                .header("x-request-id", oversized)
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("oversized request id response");
    let replaced = response_request_id(&response);
    assert_mf_request_id(&replaced);
    assert_eq!(body_json(response).await["error"]["request_id"], replaced);

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/livez")
                .header("x-request-id", "mf-live001-a1b2c3")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("method not allowed response");
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response_request_id(&response), "mf-live001-a1b2c3");
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "method_not_allowed");
    assert_eq!(body["error"]["request_id"], "mf-live001-a1b2c3");
}

#[tokio::test]
async fn generated_request_ids_are_unique_and_mf_formatted() {
    let app = test_app();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..64 {
        let response = app
            .clone()
            .oneshot(get("/no-such-route"))
            .await
            .expect("not found response");
        let request_id = response_request_id(&response);
        assert_mf_request_id(&request_id);
        assert!(seen.insert(request_id), "duplicate request id generated");
    }
}

#[tokio::test]
async fn credential_endpoints_reject_plaintext_and_invalid_purpose() {
    let app = test_app();
    for (uri, body) in [
        (
            "/api/admin/v1/auth/login",
            r#"{"identifier":"admin","password":"Plain#2026"}"#,
        ),
        (
            "/api/admin/v1/auth/login",
            r#"{"identifier":"admin","password":"Plain#2026","credential":{"challenge_id":"x","key_id":"v1","encrypted_key":"x","iv":"x","ciphertext":"x"}}"#,
        ),
        (
            "/api/portal/v1/auth/login",
            r#"{"email":"owner@acme.test","password":"Plain#2026"}"#,
        ),
        (
            "/api/portal/v1/auth/register/tenant",
            r#"{"name":"Acme","email":"owner@acme.test","display_name":"Owner","password":"Plain#2026"}"#,
        ),
        (
            "/api/portal/v1/auth/register/member",
            r#"{"token":"token","email":"new@acme.test","display_name":"New","password":"Plain#2026"}"#,
        ),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .expect("build plaintext request"),
            )
            .await
            .expect("plaintext response");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            body_json(response).await["error"]["code"],
            "invalid_request"
        );
    }

    let response = app
        .clone()
        .oneshot(get(
            "/api/admin/v1/auth/credential-challenge?purpose=not-a-purpose",
        ))
        .await
        .expect("invalid purpose response");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );

    let response = app
        .oneshot(get("/api/admin/v1/auth/credential-challenge"))
        .await
        .expect("missing purpose response");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "invalid_request"
    );
}

#[tokio::test]
async fn admin_self_registration_routes_return_not_found_envelope() {
    let app = test_app();
    for (uri, request_id) in [
        ("/api/admin/v1/auth/register", "mf-reg0001-a1b2c3"),
        ("/api/admin/v1/auth/signup", "mf-sign001-a1b2c3"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .header("x-request-id", request_id)
                    .body(Body::from(
                        r#"{"username":"selfreg","password":"Whatever#123"}"#,
                    ))
                    .expect("build registration request"),
            )
            .await
            .expect("registration response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_request_id(&response), request_id);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "not_found");
        assert_eq!(body["error"]["request_id"], request_id);
        assert!(!body["error"]["message"]
            .as_str()
            .expect("message")
            .is_empty());
    }
}

#[tokio::test]
async fn tenant_user_wallet_routes_require_active_admin() {
    let app = test_app();
    for (method, uri) in [
        ("GET", "/api/admin/v1/tenants"),
        (
            "GET",
            "/api/admin/v1/tenants/00000000-0000-0000-0000-000000000000",
        ),
        (
            "GET",
            "/api/admin/v1/tenants/00000000-0000-0000-0000-000000000000/wallet",
        ),
        (
            "GET",
            "/api/admin/v1/tenants/00000000-0000-0000-0000-000000000000/wallet/ledger",
        ),
        ("GET", "/api/admin/v1/users"),
        ("GET", "/api/admin/v1/wallets"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .expect("build request");
        let response = app.clone().oneshot(request).await.expect("auth response");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {uri}"
        );
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "unauthorized");
    }

    for (method, uri) in [
        ("POST", "/api/admin/v1/tenants"),
        ("POST", "/api/admin/v1/users"),
        ("POST", "/api/admin/v1/wallets"),
        (
            "PATCH",
            "/api/admin/v1/tenants/00000000-0000-0000-0000-000000000000/wallet",
        ),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .expect("build request");
        let response = app
            .clone()
            .oneshot(request)
            .await
            .expect("write route response");
        assert_ne!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            [StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED].contains(&response.status()),
            "{method} {uri} returned {}",
            response.status()
        );
    }
}

#[tokio::test]
async fn req035_routes_require_admin_and_are_mounted() {
    let app = test_app();
    for (method, uri, body) in [
        ("GET", "/api/admin/v1/billing-items", ""),
        ("POST", "/api/admin/v1/billing-items", "{}"),
        (
            "GET",
            "/api/admin/v1/billing-items/00000000-0000-0000-0000-000000000000",
            "",
        ),
        (
            "PATCH",
            "/api/admin/v1/billing-items/00000000-0000-0000-0000-000000000000",
            "{}",
        ),
        (
            "DELETE",
            "/api/admin/v1/billing-items/00000000-0000-0000-0000-000000000000",
            "",
        ),
        ("GET", "/api/admin/v1/usage-mappings", ""),
        ("POST", "/api/admin/v1/usage-mappings", "{}"),
        (
            "PATCH",
            "/api/admin/v1/usage-mappings/00000000-0000-0000-0000-000000000000",
            "{}",
        ),
        (
            "DELETE",
            "/api/admin/v1/usage-mappings/00000000-0000-0000-0000-000000000000",
            "",
        ),
        ("GET", "/api/admin/v1/usage-mappings/templates", ""),
        ("POST", "/api/admin/v1/usage-mappings/apply-template", "{}"),
        ("GET", "/api/admin/v1/models", ""),
        ("POST", "/api/admin/v1/models", "{}"),
        ("GET", "/api/admin/v1/route-targets", ""),
        ("GET", "/api/admin/v1/models/prices", ""),
        ("POST", "/api/admin/v1/models/prices", "{}"),
        (
            "GET",
            "/api/admin/v1/models/prices/00000000-0000-0000-0000-000000000000",
            "",
        ),
        (
            "PATCH",
            "/api/admin/v1/models/prices/00000000-0000-0000-0000-000000000000",
            "{}",
        ),
        (
            "DELETE",
            "/api/admin/v1/models/prices/00000000-0000-0000-0000-000000000000",
            "",
        ),
        ("GET", "/api/admin/v1/prices", ""),
        ("GET", "/api/admin/v1/holidays", ""),
        ("POST", "/api/admin/v1/holidays", "{}"),
        ("DELETE", "/api/admin/v1/holidays/2026-10-01", ""),
        ("GET", "/api/admin/v1/fx/rates", ""),
        ("GET", "/api/admin/v1/settings", ""),
        ("PATCH", "/api/admin/v1/settings", "{}"),
    ] {
        let mut builder = Request::builder().method(method).uri(uri);
        if !body.is_empty() {
            builder = builder.header("content-type", "application/json");
        }
        let request = builder.body(Body::from(body)).expect("build request");
        let response = app.clone().oneshot(request).await.expect("route response");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {uri}"
        );
        assert_eq!(body_json(response).await["error"]["code"], "unauthorized");
    }
}

#[tokio::test]
async fn portal_routes_reject_missing_or_invalid_tokens_with_unauthorized() {
    let app = test_app();
    for (method, uri) in [
        ("GET", "/api/portal/v1/recharge-orders"),
        ("POST", "/api/portal/v1/recharge-orders"),
        (
            "GET",
            "/api/portal/v1/recharge-orders/00000000-0000-0000-0000-000000000000",
        ),
        ("POST", "/api/portal/v1/auth/logout"),
        ("GET", "/api/portal/v1/auth/me"),
    ] {
        for authorization in [None, Some("Bearer not-a-valid-token")] {
            let mut builder = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json");
            if let Some(value) = authorization {
                builder = builder.header("authorization", value);
            }
            let request = builder
                .body(Body::from("{}"))
                .expect("build portal request");
            let response = app.clone().oneshot(request).await.expect("portal response");
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {uri} {authorization:?}"
            );
            assert_eq!(body_json(response).await["error"]["code"], "unauthorized");
        }
    }
}

#[tokio::test]
async fn responses_include_security_headers_and_no_store_cache() {
    let app = test_app();
    let response = app.oneshot(get("/livez")).await.expect("livez response");
    assert_eq!(response.status(), StatusCode::OK);
    for (name, expected) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        ),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        ("cache-control", "no-store"),
    ] {
        assert_eq!(
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok()),
            Some(expected),
            "missing or wrong {name}"
        );
    }
}

#[tokio::test]
async fn admin_login_is_rate_limited_per_client() {
    let app = test_app();
    let body = r#"{"identifier":"admin","password":"Plain#2026"}"#;
    for attempt in 1..=10 {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .expect("build login request"),
            )
            .await
            .expect("login response");
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "attempt {attempt} should reach validation"
        );
    }
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .expect("build rate limited request"),
        )
        .await
        .expect("rate limited response");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "too_many_requests");
}
