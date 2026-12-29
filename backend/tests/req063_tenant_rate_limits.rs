//! REQ-063 租户限流规则：CRUD、作用域唯一、租户/模型校验、审计与门户读取。
//! 需要 PostgreSQL：设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use mf_admin::modules::common::DomainError;
use mf_admin::modules::tenant_rate_limits::dto::{
    CreateTenantRateLimitRequest, UpdateTenantRateLimitRequest,
};
use mf_admin::modules::tenant_rate_limits::service::TenantRateLimitsService;
use mf_admin::state::AppState;
use mf_config::Config;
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
async fn tenant_rate_limit_crud_scope_uniqueness_and_audit() {
    let Some(maintenance) = maintenance_url() else {
        eprintln!("skipping REQ-063 tenant rate limits test: MF_TEST_DATABASE_URL not set");
        return;
    };
    let db_name = format!("mf_req063_rate_limits_{}", Uuid::new_v4().simple());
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
    let config = Config::from_lookup(|name| match name {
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
        "INSERT INTO tenants (name, slug) VALUES ('Rate Tenant', 'rate-tenant') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert tenant");
    let other_tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('Other Tenant', 'other-tenant') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert other tenant");
    let alias_a: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, owned_by) VALUES ('alias-a', 'Test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert alias a");
    let alias_b: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name, owned_by) VALUES ('alias-b', 'Test') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("insert alias b");

    let actor = Uuid::new_v4();
    let service = TenantRateLimitsService::new(&state);

    // 租户级规则：租户必填、模型可空。
    let tenant_rule = service
        .create(
            actor,
            CreateTenantRateLimitRequest {
                tenant_id,
                alias_id: None,
                rpm_limit: Some(60),
                tpm_limit: Some(100_000),
            },
            "req-rate-tenant",
            None,
        )
        .await
        .expect("create tenant rule");
    assert_eq!(tenant_rule.tenant_name, "Rate Tenant");
    assert!(tenant_rule.alias_id.is_none());
    assert!(tenant_rule.model_name.is_none());
    assert_eq!(tenant_rule.rpm_limit, Some(60));
    assert_eq!(tenant_rule.tpm_limit, Some(100_000));

    assert!(matches!(
        service
            .create(
                actor,
                CreateTenantRateLimitRequest {
                    tenant_id,
                    alias_id: None,
                    rpm_limit: Some(1),
                    tpm_limit: None,
                },
                "req-rate-tenant-dup",
                None,
            )
            .await,
        Err(DomainError::Conflict)
    ));

    // 租户+模型规则可共存；同租户+模型重复冲突。
    let model_rule = service
        .create(
            actor,
            CreateTenantRateLimitRequest {
                tenant_id,
                alias_id: Some(alias_a),
                rpm_limit: Some(10),
                tpm_limit: None,
            },
            "req-rate-model",
            None,
        )
        .await
        .expect("create model rule");
    assert_eq!(model_rule.model_name.as_deref(), Some("alias-a"));
    assert!(matches!(
        service
            .create(
                actor,
                CreateTenantRateLimitRequest {
                    tenant_id,
                    alias_id: Some(alias_a),
                    rpm_limit: Some(20),
                    tpm_limit: None,
                },
                "req-rate-model-dup",
                None,
            )
            .await,
        Err(DomainError::Conflict)
    ));

    // 不能配置空规则；租户/模型必须存在。
    assert!(matches!(
        service
            .create(
                actor,
                CreateTenantRateLimitRequest {
                    tenant_id,
                    alias_id: None,
                    rpm_limit: None,
                    tpm_limit: None,
                },
                "req-rate-empty",
                None,
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        service
            .create(
                actor,
                CreateTenantRateLimitRequest {
                    tenant_id: Uuid::new_v4(),
                    alias_id: None,
                    rpm_limit: Some(1),
                    tpm_limit: None,
                },
                "req-rate-missing-tenant",
                None,
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        service
            .create(
                actor,
                CreateTenantRateLimitRequest {
                    tenant_id,
                    alias_id: Some(Uuid::new_v4()),
                    rpm_limit: Some(1),
                    tpm_limit: None,
                },
                "req-rate-missing-model",
                None,
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));

    // 更新模型作用域与限额；清空 TPM / 仅保留 TPM 均合法，两项都为空拒绝。
    let updated = service
        .update(
            actor,
            model_rule.id,
            UpdateTenantRateLimitRequest {
                tenant_id: None,
                alias_id: Some(Some(alias_b)),
                rpm_limit: Some(None),
                tpm_limit: Some(Some(5_000)),
            },
            "req-rate-update",
            None,
        )
        .await
        .expect("update model rule");
    assert_eq!(updated.model_name.as_deref(), Some("alias-b"));
    assert_eq!(updated.rpm_limit, None);
    assert_eq!(updated.tpm_limit, Some(5_000));

    assert!(matches!(
        service
            .update(
                actor,
                model_rule.id,
                UpdateTenantRateLimitRequest {
                    tenant_id: None,
                    alias_id: None,
                    rpm_limit: Some(None),
                    tpm_limit: Some(None),
                },
                "req-rate-update-empty",
                None,
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));

    // 列表支持关键字筛选租户/模型。
    let listed = service
        .list(
            mf_admin::modules::tenant_rate_limits::dto::ListTenantRateLimitsQuery {
                page: Some("1".into()),
                page_size: Some("20".into()),
                keyword: Some("alias-b".into()),
            },
            1,
            20,
        )
        .await
        .expect("list rules");
    assert_eq!(listed.total, 1);
    assert_eq!(listed.items[0].id, model_rule.id);

    // 其他租户可以单独配置租户级规则。
    let other_rule = service
        .create(
            actor,
            CreateTenantRateLimitRequest {
                tenant_id: other_tenant_id,
                alias_id: None,
                rpm_limit: Some(5),
                tpm_limit: None,
            },
            "req-rate-other",
            None,
        )
        .await
        .expect("create other tenant rule");
    assert_eq!(other_rule.tenant_id, other_tenant_id);

    service
        .delete(actor, model_rule.id, "req-rate-delete", None)
        .await
        .expect("delete model rule");
    assert!(matches!(
        service
            .delete(actor, model_rule.id, "req-rate-delete-again", None)
            .await,
        Err(DomainError::NotFound)
    ));

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE target_type = 'tenant_rate_limit'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit count");
    assert!(audit_count >= 5, "expected create/update/delete audits");

    let remaining: Vec<(Option<Uuid>, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT alias_id, rpm_limit, tpm_limit FROM tenant_rate_limits ORDER BY tenant_id",
    )
    .fetch_all(&pool)
    .await
    .expect("remaining rules");
    assert_eq!(remaining.len(), 2);
    assert!(remaining
        .iter()
        .any(|row| row.0.is_none() && row.1 == Some(60)));
    assert!(remaining
        .iter()
        .any(|row| row.0.is_none() && row.1 == Some(5)));

    cleanup(&maintenance, &db_name).await;
}
