//! 门户邮箱验证码登录集成测试，需要 PostgreSQL：
//! 设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use mf_admin::modules::auth::password::hash_password;
use mf_admin::modules::email_verification::dto::SendEmailCodeRequest;
use mf_admin::modules::email_verification::service::EmailVerificationService;
use mf_admin::modules::portal_auth::error::PortalError;
use mf_admin::modules::portal_auth::service::PortalAuthService;
use mf_admin::state::AppState;
use mf_store::DbPools;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

fn maintenance_url() -> Option<String> {
    std::env::var("MF_TEST_DATABASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn with_database(url: &str, db: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    let suffix = &url[base.len()..];
    let index = base.rfind('/').expect("url has database path");
    format!("{}/{}{}", &base[..index], db, suffix)
}

fn ip() -> Option<std::net::IpAddr> {
    Some("127.0.0.1".parse().expect("ip"))
}

async fn cleanup(maintenance: &str, db_name: &str) {
    if let Ok(admin) = PgPoolOptions::new()
        .max_connections(1)
        .connect(maintenance)
        .await
    {
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS \"{db_name}\" WITH (FORCE)"
        ))
        .execute(&admin)
        .await;
        admin.close().await;
    }
}

#[tokio::test]
async fn portal_login_email_code_flow_issues_consumes_and_audits() {
    if maintenance_url().is_none() {
        eprintln!("skipping portal login email code test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let db_name = format!("mf_portal_login_code_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&maintenance)
        .await
        .expect("connect maintenance");
    sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
        .execute(&admin)
        .await
        .expect("create database");
    admin.close().await;

    let isolated = with_database(&maintenance, &db_name);
    let config = mf_config::Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(isolated.clone()),
        "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&isolated, None, Some(2)).expect("pools");
    mf_store::run_migrations(pools.writer())
        .await
        .expect("migrations");
    let state = AppState::new(pools, config).expect("state");
    let pool = state.db.writer().clone();

    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('Login Tenant', 'login-tenant') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert tenant");
    let password_hash = hash_password("Secret#2026").expect("hash password");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role, password_hash) \
         VALUES ($1, 'owner@login.test', 'Owner', 'owner', $2) RETURNING id",
    )
    .bind(tenant_id)
    .bind(&password_hash)
    .fetch_one(&pool)
    .await
    .expect("insert portal user");

    let email_service = EmailVerificationService::new(&state);
    let auth_service = PortalAuthService::new(&state);

    let sent = email_service
        .send(
            SendEmailCodeRequest {
                purpose: "portal_login".into(),
                email: Some("owner@login.test".into()),
                token: None,
            },
            "req-login-code-send",
            ip(),
        )
        .await
        .expect("send login code");
    assert_eq!(sent.expires_in, 600);
    let code = sent.dev_code.expect("dev code");

    let unknown = email_service
        .send(
            SendEmailCodeRequest {
                purpose: "portal_login".into(),
                email: Some("missing@login.test".into()),
                token: None,
            },
            "req-login-code-unknown",
            ip(),
        )
        .await
        .expect("unknown account is generic");
    assert_eq!(unknown.expires_in, 600);
    assert!(unknown.dev_code.is_none());
    let unknown_codes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_verification_codes WHERE email = 'missing@login.test'",
    )
    .fetch_one(&pool)
    .await
    .expect("unknown code count");
    assert_eq!(unknown_codes, 0);

    assert!(matches!(
        auth_service
            .login_with_email_code("owner@login.test", "000000", "req-login-code-bad", ip())
            .await,
        Err(PortalError::InvalidVerificationCode)
    ));
    let failed_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs \
         WHERE action = 'portal_login_failed' \
           AND detail->>'reason' = 'bad_email_code'",
    )
    .fetch_one(&pool)
    .await
    .expect("failed audit count");
    assert_eq!(failed_audit, 1);

    let login = auth_service
        .login_with_email_code("owner@login.test", &code, "req-login-code-ok", ip())
        .await
        .expect("login with email code");
    assert_eq!(login.user.id, user_id);
    assert_eq!(login.user.email, "owner@login.test");
    assert_eq!(login.user.role, "owner");
    assert_eq!(login.user.tenant_name, "Login Tenant");

    let consumed: bool = sqlx::query_scalar(
        "SELECT consumed_at IS NOT NULL FROM email_verification_codes \
         WHERE purpose = 'portal_login' AND email = 'owner@login.test' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("consumed flag");
    assert!(consumed);

    let session_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM portal_sessions WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&pool)
    .await
    .expect("session count");
    assert_eq!(session_count, 1);

    let login_audit: String = sqlx::query_scalar(
        "SELECT detail->>'login_method' FROM audit_logs \
         WHERE action = 'portal_login_success' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("login audit method");
    assert_eq!(login_audit, "email_code");

    assert!(matches!(
        auth_service
            .login_with_email_code("owner@login.test", &code, "req-login-code-reuse", ip())
            .await,
        Err(PortalError::InvalidVerificationCode)
    ));

    drop(auth_service);
    drop(email_service);
    drop(state);
    drop(pool);
    cleanup(&maintenance, &db_name).await;
}
