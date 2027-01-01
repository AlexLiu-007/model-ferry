//! 门户修改密码服务测试，需要 PostgreSQL：
//! 设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use mf_admin::modules::auth::credential::CredentialPurpose;
use mf_admin::modules::auth::password::{hash_password, verify_password};
use mf_admin::modules::portal_auth::dto::AuthenticatedPortalUser;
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
async fn portal_password_change_updates_hash_revokes_all_sessions_and_audits() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-062 portal password test: MF_TEST_DATABASE_URL not set");
        return;
    }
    assert_eq!(
        CredentialPurpose::parse_portal("change_password"),
        Some(CredentialPurpose::ChangePassword)
    );
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let db_name = format!("mf_req062_portal_pw_{}", Uuid::new_v4().simple());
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
        "INSERT INTO tenants (name, slug) VALUES ('Password Tenant', 'password-tenant') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert tenant");
    let old_hash = hash_password("Old#2026").expect("hash old password");
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role, password_hash) \
         VALUES ($1, 'owner@password.test', 'Owner', 'owner', $2) RETURNING id",
    )
    .bind(tenant_id)
    .bind(&old_hash)
    .fetch_one(&pool)
    .await
    .expect("insert portal user");

    let current_session_id = Uuid::new_v4();
    let other_session_id = Uuid::new_v4();
    for (session_id, jti) in [
        (current_session_id, "jti-current"),
        (other_session_id, "jti-other"),
    ] {
        sqlx::query(
            "INSERT INTO portal_sessions (id, user_id, token_jti, expires_at) \
             VALUES ($1, $2, $3, now() + interval '1 day')",
        )
        .bind(session_id)
        .bind(user_id)
        .bind(jti)
        .execute(&pool)
        .await
        .expect("insert session");
    }

    let portal_user = AuthenticatedPortalUser {
        user_id,
        tenant_id,
        email: "owner@password.test".into(),
        display_name: "Owner".into(),
        role: "owner".into(),
        user_status: "active".into(),
        tenant_name: "Password Tenant".into(),
        tenant_slug: "password-tenant".into(),
        tenant_status: "active".into(),
        tenant_contact_email: None,
        tenant_contact_phone: None,
        tenant_rpm_limit: None,
        tenant_tpm_limit: None,
        password_expires_at: None,
        password_must_change: false,
        session_id: current_session_id,
        token_jti: "jti-current".into(),
    };
    let service = PortalAuthService::new(&state);

    assert!(matches!(
        service
            .change_password(
                &portal_user,
                "Wrong#2026".into(),
                "New#2026".into(),
                "req-pw-wrong",
                ip(),
            )
            .await,
        Err(PortalError::InvalidRequest)
    ));
    assert!(matches!(
        service
            .change_password(
                &portal_user,
                "Old#2026".into(),
                "short".into(),
                "req-pw-short",
                ip(),
            )
            .await,
        Err(PortalError::InvalidRequest)
    ));
    assert!(matches!(
        service
            .change_password(
                &portal_user,
                "Old#2026".into(),
                "Old#2026".into(),
                "req-pw-same",
                ip(),
            )
            .await,
        Err(PortalError::InvalidRequest)
    ));

    service
        .change_password(
            &portal_user,
            "Old#2026".into(),
            "New#2026".into(),
            "req-pw-ok",
            ip(),
        )
        .await
        .expect("change password");

    let stored_hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .expect("load password hash");
    let stored_hash = stored_hash.expect("password hash");
    assert!(verify_password("New#2026", &stored_hash).expect("verify new password"));
    assert!(!verify_password("Old#2026", &stored_hash).expect("reject old password"));

    let current_revoked: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT revoked_at FROM portal_sessions WHERE id = $1")
            .bind(current_session_id)
            .fetch_one(&pool)
            .await
            .expect("current session");
    assert!(
        current_revoked.is_some(),
        "current session must be revoked after password change"
    );
    let other_revoked: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT revoked_at FROM portal_sessions WHERE id = $1")
            .bind(other_session_id)
            .fetch_one(&pool)
            .await
            .expect("other session");
    assert!(other_revoked.is_some(), "other sessions must be revoked");

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'portal_password_changed' AND ip_address IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .expect("audit count");
    assert_eq!(audit_count, 1);

    drop(service);
    drop(state);
    drop(pool);
    cleanup(&maintenance, &db_name).await;
}
