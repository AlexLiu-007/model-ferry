//! REQ-035 服务层集成测试（CRUD/校验/审计/单位换算），需要 PostgreSQL：
//! 设置 `MF_TEST_DATABASE_URL` 指向可建库的维护库；未设置时跳过。

use chrono::Utc;
use mf_admin::modules::auth::repository::AdminUser;
use mf_admin::modules::auth::service::AuthenticatedAdmin;
use mf_admin::modules::billing_items::dto::{
    CreateBillingItemRequest, ListBillingItemsQuery, UpdateBillingItemRequest,
};
use mf_admin::modules::billing_items::service::BillingItemsService;
use mf_admin::modules::billing_schedules::dto::CreateBillingScheduleRequest;
use mf_admin::modules::billing_schedules::service::BillingSchedulesService;
use mf_admin::modules::common::DomainError;
use mf_admin::modules::fx::service::FxService;
use mf_admin::modules::holidays::dto::CreateHolidayRequest;
use mf_admin::modules::holidays::service::HolidaysService;
use mf_admin::modules::portal_auth::dto::AuthenticatedPortalUser;
use mf_admin::modules::portal_auth::error::PortalError;
use mf_admin::modules::prices::dto::{CreateModelPriceRequest, UpdateModelPriceRequest};
use mf_admin::modules::prices::service::PricesService;
use mf_admin::modules::recharge::dto::{
    AdjustWalletRequest, CreateRechargeOrderRequest, RejectOrderRequest,
};
use mf_admin::modules::recharge::service::RechargeService;
use mf_admin::modules::settings::dto::UpdateSettingsRequest;
use mf_admin::modules::settings::service::SettingsService;
use mf_admin::modules::tenants::dto::UpdateTenantRequest;
use mf_admin::modules::tenants::service::TenantsService;
use mf_admin::modules::usage_mappings::dto::{
    ApplyTemplateRequest, ListUsageMappingsQuery, UpdateUsageMappingRequest,
    UpsertUsageMappingRequest,
};
use mf_admin::modules::usage_mappings::service::UsageMappingsService;
use mf_admin::modules::wallets::service::WalletsService;
use mf_admin::state::AppState;
use mf_store::DbPools;
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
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

async fn setup() -> (PgPool, AppState, String, String) {
    let maintenance = maintenance_url().expect("MF_TEST_DATABASE_URL");
    let db_name = format!("mf_req035_svc_{}", Uuid::new_v4().simple());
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
    let setup_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&isolated)
        .await
        .expect("connect isolated");
    let config = mf_config::Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(isolated.clone()),
        "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
        _ => None,
    })
    .expect("config");
    let pools = DbPools::connect(&isolated, None, Some(4)).expect("pools");
    mf_store::run_migrations(pools.writer())
        .await
        .expect("migrations");
    let state = AppState::new(pools, config).expect("state");
    (setup_pool, state, maintenance, db_name)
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

fn ip() -> Option<std::net::IpAddr> {
    Some("127.0.0.1".parse().expect("ip"))
}

async fn audit_count(pool: &PgPool, action: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = $1 AND ip_address IS NOT NULL",
    )
    .bind(action)
    .fetch_one(pool)
    .await
    .expect("audit count")
}

#[tokio::test]
async fn req035_services_crud_validation_audit_and_units() {
    if maintenance_url().is_none() {
        eprintln!("skipping REQ-035 service test: MF_TEST_DATABASE_URL not set");
        return;
    }
    let (pool, state, maintenance, db_name) = setup().await;
    let admin_id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (username, email, password_hash, display_name, role) \
         VALUES ('testadmin', 'testadmin@example.local', 'phc', 'Test', 'super_admin') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("admin");

    // ---------- billing_items ----------
    let billing = BillingItemsService::new(&state);
    let seeded = billing
        .list(
            ListBillingItemsQuery {
                page: None,
                page_size: None,
                keyword: None,
                status: None,
            },
            1,
            100,
        )
        .await
        .expect("list billing items");
    assert_eq!(seeded.total, 19);

    let created = billing
        .create(
            admin_id,
            CreateBillingItemRequest {
                code: "video_cache_read".into(),
                name: "视频缓存读取".into(),
                unit: "token".into(),
                category: "cache".into(),
                description: None,
                status: None,
            },
            "req-bi-1",
            ip(),
        )
        .await
        .expect("create billing item");
    assert_eq!(created.status, "active");
    assert!(matches!(
        billing
            .create(
                admin_id,
                CreateBillingItemRequest {
                    code: "video_cache_read".into(),
                    name: "dup".into(),
                    unit: "token".into(),
                    category: "cache".into(),
                    description: None,
                    status: None,
                },
                "req-bi-2",
                ip(),
            )
            .await,
        Err(DomainError::Conflict)
    ));
    assert!(matches!(
        billing
            .create(
                admin_id,
                CreateBillingItemRequest {
                    code: "Bad-Code".into(),
                    name: "x".into(),
                    unit: "token".into(),
                    category: "input".into(),
                    description: None,
                    status: None,
                },
                "req-bi-3",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        billing
            .create(
                admin_id,
                CreateBillingItemRequest {
                    code: "bad_unit".into(),
                    name: "x".into(),
                    unit: "word".into(),
                    category: "input".into(),
                    description: None,
                    status: None,
                },
                "req-bi-4",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    let updated = billing
        .update(
            admin_id,
            created.id,
            UpdateBillingItemRequest {
                name: Some("视频缓存".into()),
                unit: None,
                category: None,
                description: Some("说明".into()),
                status: Some("disabled".into()),
            },
            "req-bi-5",
            ip(),
        )
        .await
        .expect("update billing item");
    assert_eq!(updated.status, "disabled");
    assert_eq!(updated.name, "视频缓存");
    let found = billing.find(created.id).await.expect("find billing item");
    assert_eq!(found.code, "video_cache_read");
    assert_eq!(audit_count(&pool, "billing_item.create").await, 1);
    assert_eq!(audit_count(&pool, "billing_item.update").await, 1);

    // ---------- aliases for mappings & prices ----------
    let alias_id: Uuid =
        sqlx::query_scalar("INSERT INTO model_aliases (name) VALUES ('gpt-4o') RETURNING id")
            .fetch_one(&pool)
            .await
            .expect("alias");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(alias_id)
    .execute(&pool)
    .await
    .expect("alias v1");

    // ---------- usage_mappings ----------
    let mappings = UsageMappingsService::new(&state);
    let templates = mappings.templates();
    assert_eq!(templates.protocols.len(), 7);
    let openai_template = templates
        .protocols
        .iter()
        .find(|template| template.protocol_code == "openai_chat")
        .expect("openai_chat template");
    assert_eq!(openai_template.items.len(), 11);
    assert_eq!(openai_template.label, "OpenAI Chat");
    assert!(templates
        .protocols
        .iter()
        .any(|template| template.protocol_code == "openai_responses"));

    // 协议模板行已由迁移 0031 种子：upsert 已存在项返回新建=false 并更新配置。
    let (mapping, is_new) = mappings
        .upsert(
            admin_id,
            UpsertUsageMappingRequest {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
                item_code: "text_input".into(),
                config: json!({"sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]}),
                status: None,
            },
            "req-um-1",
            ip(),
        )
        .await
        .expect("upsert mapping");
    assert!(!is_new);
    assert_eq!(mapping.protocol_code.as_deref(), Some("openai_chat"));
    assert!(mapping.alias_id.is_none());
    assert!(mapping.alias_name.is_none());

    let (mapping2, is_new2) = mappings
        .upsert(
            admin_id,
            UpsertUsageMappingRequest {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
                item_code: "text_input".into(),
                config: json!("usage.prompt_tokens"),
                status: Some("disabled".into()),
            },
            "req-um-2",
            ip(),
        )
        .await
        .expect("upsert existing mapping");
    assert!(!is_new2);
    assert_eq!(mapping2.id, mapping.id);
    assert_eq!(mapping2.status, "disabled");

    // 协议模板新增非种子计量项：created。
    let (extra_protocol_row, is_new_protocol_item) = mappings
        .upsert(
            admin_id,
            UpsertUsageMappingRequest {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
                item_code: "video_output_tokens".into(),
                config: json!({"constant": 1}),
                status: None,
            },
            "req-um-2b",
            ip(),
        )
        .await
        .expect("upsert extra protocol item");
    assert!(is_new_protocol_item);
    assert_eq!(
        extra_protocol_row.protocol_code.as_deref(),
        Some("openai_chat")
    );

    // alias 覆盖。
    let (alias_mapping, alias_is_new) = mappings
        .upsert(
            admin_id,
            UpsertUsageMappingRequest {
                protocol_code: None,
                alias_id: Some(alias_id),
                item_code: "text_input".into(),
                config: json!("usage.prompt_tokens"),
                status: None,
            },
            "req-um-2c",
            ip(),
        )
        .await
        .expect("upsert alias mapping");
    assert!(alias_is_new);
    assert!(alias_mapping.protocol_code.is_none());
    assert_eq!(alias_mapping.alias_id, Some(alias_id));
    assert_eq!(alias_mapping.alias_name.as_deref(), Some("gpt-4o"));

    // 作用域与协议校验。
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: Some("openai_chat".into()),
                    alias_id: Some(alias_id),
                    item_code: "text_input".into(),
                    config: json!("usage.prompt_tokens"),
                    status: None,
                },
                "req-um-3",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: None,
                    alias_id: None,
                    item_code: "text_input".into(),
                    config: json!("usage.prompt_tokens"),
                    status: None,
                },
                "req-um-3b",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: Some("unknown_protocol".into()),
                    alias_id: None,
                    item_code: "text_input".into(),
                    config: json!("usage.prompt_tokens"),
                    status: None,
                },
                "req-um-3c",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: Some("openai_chat".into()),
                    alias_id: None,
                    item_code: "no_such_item".into(),
                    config: json!("usage.prompt_tokens"),
                    status: None,
                },
                "req-um-4",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: Some("openai_chat".into()),
                    alias_id: None,
                    item_code: "text_output".into(),
                    config: json!({"sources": []}),
                    status: None,
                },
                "req-um-5",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .upsert(
                admin_id,
                UpsertUsageMappingRequest {
                    protocol_code: None,
                    alias_id: Some(Uuid::new_v4()),
                    item_code: "text_input".into(),
                    config: json!("usage.prompt_tokens"),
                    status: None,
                },
                "req-um-5b",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));

    // 按协议应用内置模板（幂等）。
    let applied = mappings
        .apply_template(
            admin_id,
            ApplyTemplateRequest {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
            },
            "req-um-6",
            ip(),
        )
        .await
        .expect("apply template");
    assert_eq!(applied.applied, 11);
    assert_eq!(applied.protocol_code, "openai_chat");
    let applied_again = mappings
        .apply_template(
            admin_id,
            ApplyTemplateRequest {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
            },
            "req-um-6b",
            ip(),
        )
        .await
        .expect("re-apply protocol template");
    assert_eq!(applied_again.applied, 11);
    assert_eq!(applied_again.protocol_code, "openai_chat");

    // 从协议模板生成 alias 覆盖（幂等）。
    let applied_alias = mappings
        .apply_template(
            admin_id,
            ApplyTemplateRequest {
                protocol_code: Some("deepseek_chat".into()),
                alias_id: Some(alias_id),
            },
            "req-um-7",
            ip(),
        )
        .await
        .expect("apply alias template");
    assert_eq!(applied_alias.applied, 11);
    assert_eq!(applied_alias.protocol_code, "openai_chat");
    let applied_alias_again = mappings
        .apply_template(
            admin_id,
            ApplyTemplateRequest {
                protocol_code: Some("deepseek_chat".into()),
                alias_id: Some(alias_id),
            },
            "req-um-7b",
            ip(),
        )
        .await
        .expect("re-apply alias template");
    assert_eq!(applied_alias_again.applied, 11);

    // 未知协议 / 缺少协议 / 未知 alias → 400。
    assert!(matches!(
        mappings
            .apply_template(
                admin_id,
                ApplyTemplateRequest {
                    protocol_code: None,
                    alias_id: None,
                },
                "req-um-6c",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .apply_template(
                admin_id,
                ApplyTemplateRequest {
                    protocol_code: Some("custom_vendor".into()),
                    alias_id: None,
                },
                "req-um-6d",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    assert!(matches!(
        mappings
            .apply_template(
                admin_id,
                ApplyTemplateRequest {
                    protocol_code: Some("openai_chat".into()),
                    alias_id: Some(Uuid::new_v4()),
                },
                "req-um-6e",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));

    let protocol_list = mappings
        .list(
            ListUsageMappingsQuery {
                protocol_code: Some("openai_chat".into()),
                alias_id: None,
                item_code: None,
                page: None,
                page_size: None,
            },
            None,
            1,
            100,
        )
        .await
        .expect("list protocol mappings");
    // 11 个模板项 + 额外 video_output_tokens 项
    assert_eq!(protocol_list.total, 12);
    assert!(protocol_list
        .items
        .iter()
        .all(|item| item.protocol_code.as_deref() == Some("openai_chat")));
    let alias_list = mappings
        .list(
            ListUsageMappingsQuery {
                protocol_code: None,
                alias_id: Some(alias_id.to_string()),
                item_code: None,
                page: None,
                page_size: None,
            },
            Some(alias_id),
            1,
            100,
        )
        .await
        .expect("list alias mappings");
    assert_eq!(alias_list.total, 11);
    assert!(alias_list
        .items
        .iter()
        .all(|item| item.alias_id == Some(alias_id) && item.protocol_code.is_none()));
    // 未知协议过滤 → 400。
    assert!(matches!(
        mappings
            .list(
                ListUsageMappingsQuery {
                    protocol_code: Some("unknown_protocol".into()),
                    alias_id: None,
                    item_code: None,
                    page: None,
                    page_size: None,
                },
                None,
                1,
                100,
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));

    let patched = mappings
        .update(
            admin_id,
            mapping.id,
            UpdateUsageMappingRequest {
                config: Some(json!("usage.prompt_tokens")),
                status: Some("active".into()),
            },
            "req-um-8",
            ip(),
        )
        .await
        .expect("patch mapping");
    assert_eq!(patched.status, "active");
    mappings
        .delete(admin_id, extra_protocol_row.id, "req-um-9", ip())
        .await
        .expect("delete extra protocol row");
    mappings
        .delete(admin_id, alias_mapping.id, "req-um-9b", ip())
        .await
        .expect("delete alias mapping");
    assert!(matches!(
        mappings
            .delete(admin_id, alias_mapping.id, "req-um-10", ip())
            .await,
        Err(DomainError::NotFound)
    ));
    assert_eq!(audit_count(&pool, "usage_mapping.upsert").await, 5);
    assert_eq!(audit_count(&pool, "usage_mapping.apply_template").await, 4);
    assert_eq!(audit_count(&pool, "usage_mapping.delete").await, 2);

    // ---------- prices ----------
    let schedules = BillingSchedulesService::new(&state);
    let schedule_a = schedules
        .create(
            admin_id,
            serde_json::from_value::<CreateBillingScheduleRequest>(json!({
                "name": "REQ-035 时段规则 A",
                "description": "测试时段规则",
                "timezone": "Asia/Shanghai",
                "holiday_calendar": "CN",
                "rules": [
                    {"key": "peak", "when": {"days": "mon-fri", "time": "09:00-18:00"}, "multiplier_bp": 10000},
                    {"key": "offpeak", "when": {}, "multiplier_bp": 5000}
                ]
            }))
            .expect("schedule a request"),
            "req-sc-1",
            ip(),
        )
        .await
        .expect("create schedule a");
    let schedule_b = schedules
        .create(
            admin_id,
            serde_json::from_value::<CreateBillingScheduleRequest>(json!({
                "name": "REQ-035 时段规则 B",
                "timezone": "Asia/Shanghai",
                "rules": [
                    {"key": "all-day", "when": {}, "multiplier_bp": 8000}
                ]
            }))
            .expect("schedule b request"),
            "req-sc-2",
            ip(),
        )
        .await
        .expect("create schedule b");
    let prices = PricesService::new(&state);
    let create_request: CreateModelPriceRequest = serde_json::from_value(json!({
        "alias_id": alias_id,
        "currency": "USD",
        "tier_scheme": {"levels": [
            {"key": "base", "when": {"context": "<=200000"}},
            {"key": "long", "when": {}}
        ]},
        "schedule_id": schedule_a.id,
        "items": [
            {"item_code": "text_input", "per_units": 1000000,
             "prices": {"base": 1000000, "long": 2000000},
             "cost_prices": {"default": 500000}},
            {"item_code": "request", "per_units": 1,
             "prices": {"default": 100}, "cost_prices": {"default": 0}}
        ]
    }))
    .expect("price create request");
    let created_price = prices
        .create(admin_id, create_request, "req-pr-1", ip())
        .await
        .expect("create price");
    assert_eq!(created_price.items.len(), 2);
    assert_eq!(created_price.schedule_id, Some(schedule_a.id));
    assert_eq!(
        created_price.schedule_name.as_deref(),
        Some("REQ-035 时段规则 A")
    );
    assert_eq!(created_price.schedule["timezone"], "Asia/Shanghai");
    assert_eq!(created_price.schedule["holiday_calendar"], "CN");
    assert_eq!(created_price.schedule["rules"][0]["key"], json!("peak"));
    assert_eq!(created_price.schedule["rules"].as_array().unwrap().len(), 2);
    assert_eq!(
        created_price.tier_scheme["levels"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let text_input_item = created_price
        .items
        .iter()
        .find(|item| item.item_code == "text_input")
        .expect("text_input item");
    assert_eq!(
        text_input_item.prices,
        json!({"base": 1000000, "long": 2000000})
    );
    let found_price = prices.find(created_price.id).await.expect("find price");
    assert_eq!(found_price.items.len(), 2);
    let listed = prices
        .list(
            mf_admin::modules::prices::dto::ListModelPricesQuery {
                page: None,
                page_size: None,
                keyword: Some("gpt-4o".into()),
                alias_id: None,
                version_id: None,
            },
            1,
            20,
        )
        .await
        .expect("list prices");
    assert_eq!(listed.total, 1);
    assert_eq!(listed.items[0].items.len(), 2);

    // duplicate alias -> 409
    let duplicate: CreateModelPriceRequest = serde_json::from_value(json!({
        "alias_id": alias_id,
        "items": [{"item_code": "text_input", "prices": {"default": 1}}]
    }))
    .expect("dup request");
    assert!(matches!(
        prices.create(admin_id, duplicate, "req-pr-2", ip()).await,
        Err(DomainError::Conflict)
    ));
    // 计价币种白名单仅 CNY/USD，其他（含小写/空串）返回 invalid_currency
    for currency in ["usd", "EUR", "JPY", ""] {
        let request: CreateModelPriceRequest = serde_json::from_value(json!({
            "alias_id": alias_id,
            "currency": currency,
            "items": [{"item_code": "text_input", "prices": {"default": 1}}]
        }))
        .expect("currency validation request");
        assert!(matches!(
            prices
                .create(admin_id, request, "req-pr-bad-currency", ip())
                .await,
            Err(DomainError::InvalidCurrency)
        ));
    }
    // validation failures
    for (label, payload) in [
        (
            "tier_default",
            json!({"alias_id": alias_id, "tier_scheme": {"levels": [{"key": "base", "when": {"context": "<=1"}}]}, "items": [{"item_code": "text_input", "prices": {"default": 1}}]}),
        ),
        (
            "unknown_item",
            json!({"alias_id": alias_id, "items": [{"item_code": "nope", "prices": {"default": 1}}]}),
        ),
        (
            "dup_item",
            json!({"alias_id": alias_id, "items": [{"item_code": "text_input", "prices": {"default": 1}}, {"item_code": "text_input", "prices": {"default": 1}}]}),
        ),
        (
            "missing_level",
            json!({"alias_id": alias_id, "tier_scheme": {"levels": [{"key": "a", "when": {"context": "<=1"}}, {"key": "b", "when": {}}]}, "items": [{"item_code": "text_input", "prices": {"a": 1}}]}),
        ),
        (
            "per_units",
            json!({"alias_id": alias_id, "items": [{"item_code": "text_input", "per_units": 0, "prices": {"default": 1}}]}),
        ),
        (
            "negative",
            json!({"alias_id": alias_id, "items": [{"item_code": "text_input", "prices": {"default": -1}}]}),
        ),
        (
            "mapped",
            json!({"alias_id": alias_id, "items": [{"item_code": "text_input", "prices": {"default": 1}, "cost_mode": "mapped"}]}),
        ),
        ("empty_items", json!({"alias_id": alias_id, "items": []})),
    ] {
        let request: CreateModelPriceRequest =
            serde_json::from_value(payload).unwrap_or_else(|error| panic!("{label}: {error}"));
        match prices.create(admin_id, request, "req-pr-bad", ip()).await {
            Err(DomainError::InvalidRequest) => {}
            other => panic!("{label} should be invalid: {other:?}"),
        }
    }
    // 内嵌 schedule 请求体被拒绝（invalid_request + 提示 migration）
    let embedded_schedule: CreateModelPriceRequest = serde_json::from_value(json!({
        "alias_id": alias_id,
        "schedule": {"rules": [{"when": {}, "multiplier_bp": 5000}]},
        "items": [{"item_code": "text_input", "prices": {"default": 1}}]
    }))
    .expect("embedded schedule request");
    assert!(matches!(
        prices
            .create(admin_id, embedded_schedule, "req-pr-embedded", ip())
            .await,
        Err(DomainError::InvalidRequestMessage(_))
    ));
    // 引用的时段规则不存在 → schedule_not_found
    let other_alias: Uuid = sqlx::query_scalar(
        "INSERT INTO model_aliases (name) VALUES ('gpt-4o-missing-schedule') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("other alias");
    sqlx::query(
        "INSERT INTO model_versions (alias_id, version, status, activated_at) \
         VALUES ($1, 'v1', 'active', now())",
    )
    .bind(other_alias)
    .execute(&pool)
    .await
    .expect("other alias v1");
    let missing_schedule: CreateModelPriceRequest = serde_json::from_value(json!({
        "alias_id": other_alias,
        "schedule_id": Uuid::new_v4(),
        "items": [{"item_code": "text_input", "prices": {"default": 1}}]
    }))
    .expect("missing schedule request");
    assert!(matches!(
        prices
            .create(admin_id, missing_schedule, "req-pr-missing", ip())
            .await,
        Err(DomainError::ScheduleNotFound)
    ));
    // BUG-037：PATCH 仅改 tier_scheme 移除 levels 时，现有 prices 仅含 base/long -> 400 且原数据不变
    let orphan_tier: UpdateModelPriceRequest =
        serde_json::from_value(json!({"tier_scheme": {"levels": []}})).expect("orphan tier patch");
    assert!(matches!(
        prices
            .update(admin_id, created_price.id, orphan_tier, "req-pr-2a", ip())
            .await,
        Err(DomainError::InvalidRequest)
    ));
    let unchanged = prices
        .find(created_price.id)
        .await
        .expect("unchanged price");
    assert_eq!(unchanged.tier_scheme["levels"].as_array().unwrap().len(), 2);
    assert_eq!(unchanged.items.len(), 2);
    let unchanged_input = unchanged
        .items
        .iter()
        .find(|item| item.item_code == "text_input")
        .expect("text_input unchanged");
    assert_eq!(
        unchanged_input.prices,
        json!({"base": 1000000, "long": 2000000})
    );
    // 同事务带新 items（default 价）时允许移除 levels
    let tier_with_items: UpdateModelPriceRequest = serde_json::from_value(json!({
        "tier_scheme": {"levels": []},
        "items": [{"item_code": "text_input", "prices": {"default": 100}, "cost_prices": {"default": 0}}]
    }))
    .expect("tier + items patch");
    let replaced = prices
        .update(
            admin_id,
            created_price.id,
            tier_with_items,
            "req-pr-2b",
            ip(),
        )
        .await
        .expect("replace tier with matching items");
    assert!(replaced.tier_scheme["levels"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(replaced.items.len(), 1);
    assert_eq!(replaced.items[0].item_code, "text_input");
    assert_eq!(replaced.items[0].prices, json!({"default": 100}));

    // 切换到规则 B
    let switch_schedule: UpdateModelPriceRequest =
        serde_json::from_value(json!({"schedule_id": schedule_b.id})).expect("switch schedule");
    let switched = prices
        .update(
            admin_id,
            created_price.id,
            switch_schedule,
            "req-pr-2c",
            ip(),
        )
        .await
        .expect("switch schedule");
    assert_eq!(switched.schedule_id, Some(schedule_b.id));
    assert_eq!(
        switched.schedule_name.as_deref(),
        Some("REQ-035 时段规则 B")
    );
    assert_eq!(switched.schedule["rules"][0]["key"], json!("all-day"));
    // 不存在的规则 → 400 schedule_not_found
    let missing_patch: UpdateModelPriceRequest =
        serde_json::from_value(json!({"schedule_id": Uuid::new_v4()}))
            .expect("missing schedule patch");
    assert!(matches!(
        prices
            .update(admin_id, created_price.id, missing_patch, "req-pr-2d", ip())
            .await,
        Err(DomainError::ScheduleNotFound)
    ));
    // 内嵌 schedule PATCH → 400
    let embedded_patch: UpdateModelPriceRequest =
        serde_json::from_value(json!({"schedule": {}})).expect("embedded patch");
    assert!(matches!(
        prices
            .update(
                admin_id,
                created_price.id,
                embedded_patch,
                "req-pr-2e",
                ip()
            )
            .await,
        Err(DomainError::InvalidRequestMessage(_))
    ));
    let patch: UpdateModelPriceRequest = serde_json::from_value(json!({
        "items": [{"item_code": "request", "per_units": 1, "prices": {"default": 200}, "cost_prices": {"default": 0}}],
        "schedule_id": null
    }))
    .expect("patch price");
    let updated_price = prices
        .update(admin_id, created_price.id, patch, "req-pr-3", ip())
        .await
        .expect("update price");
    assert_eq!(updated_price.items.len(), 1);
    assert_eq!(updated_price.items[0].item_code, "request");
    assert_eq!(updated_price.schedule_id, None);
    assert_eq!(updated_price.schedule_name, None);
    assert_eq!(updated_price.schedule, json!({}));
    for currency in ["EUR", "JPY", "usd", ""] {
        let invalid_currency: UpdateModelPriceRequest =
            serde_json::from_value(json!({"currency": currency})).expect("invalid currency patch");
        assert!(matches!(
            prices
                .update(
                    admin_id,
                    created_price.id,
                    invalid_currency,
                    "req-pr-bad-currency-patch",
                    ip()
                )
                .await,
            Err(DomainError::InvalidCurrency)
        ));
    }
    let keep_items: UpdateModelPriceRequest =
        serde_json::from_value(json!({"currency": "CNY"})).expect("patch currency");
    let kept = prices
        .update(admin_id, created_price.id, keep_items, "req-pr-4", ip())
        .await
        .expect("update currency only");
    assert_eq!(kept.currency, "CNY");
    assert_eq!(kept.items.len(), 1);
    assert_eq!(kept.schedule_id, None);
    assert_eq!(audit_count(&pool, "model_price_created").await, 1);
    assert_eq!(audit_count(&pool, "model_price_updated").await, 4);

    // 被价格明细引用的计量项不能删除（request 仍在当前价格明细中）
    let referenced = billing
        .list(
            ListBillingItemsQuery {
                page: None,
                page_size: None,
                keyword: Some("request".into()),
                status: None,
            },
            1,
            20,
        )
        .await
        .expect("find referenced item");
    let referenced_id = referenced
        .items
        .iter()
        .find(|item| item.code == "request")
        .expect("request item")
        .id;
    assert!(matches!(
        billing
            .delete(admin_id, referenced_id, "req-bi-6", ip())
            .await,
        Err(DomainError::Conflict)
    ));
    let deletable = billing
        .create(
            admin_id,
            CreateBillingItemRequest {
                code: "unused_item".into(),
                name: "Unused".into(),
                unit: "custom".into(),
                category: "fixed".into(),
                description: None,
                status: None,
            },
            "req-bi-7",
            ip(),
        )
        .await
        .expect("create deletable item");
    billing
        .delete(admin_id, deletable.id, "req-bi-8", ip())
        .await
        .expect("delete unreferenced item");
    assert_eq!(audit_count(&pool, "billing_item.delete").await, 1);

    prices
        .delete(admin_id, created_price.id, "req-pr-5", ip())
        .await
        .expect("delete price");
    assert!(matches!(
        prices.find(created_price.id).await,
        Err(DomainError::NotFound)
    ));
    let alias_still: i64 = sqlx::query_scalar("SELECT count(*) FROM model_aliases WHERE id = $1")
        .bind(alias_id)
        .fetch_one(&pool)
        .await
        .expect("alias kept");
    assert_eq!(alias_still, 1);
    assert_eq!(audit_count(&pool, "model_price_deleted").await, 1);

    // ---------- settings ----------
    let settings = SettingsService::new(&state);
    let initial = settings.list().await.expect("settings list");
    assert_eq!(initial.items.len(), 8);
    assert_eq!(initial.items[3].key, "fx_markup");
    assert_eq!(
        initial.items[3].value,
        json!({"default_bp": 200, "by_currency": {}})
    );
    assert_eq!(
        initial.items[4].value,
        json!("https://open.er-api.com/v6/latest/USD")
    );
    assert_eq!(initial.items[5].value, json!(600));
    assert_eq!(initial.items[6].value, json!(3600));
    let revisions_before: i64 = sqlx::query_scalar("SELECT count(*) FROM config_revisions")
        .fetch_one(&pool)
        .await
        .expect("revisions before");
    let patch_values: UpdateSettingsRequest = serde_json::from_value(json!({"values": {
        "fx_markup": {"default_bp": 200, "by_currency": {"USD": 300}},
        "fx_provider_url": "https://fx.example.com/rates",
        "fx_refresh_seconds": 300,
        "fx_stale_seconds": 900,
        "fx_manual_rates": {"USD": 7.1}
    }}))
    .expect("settings patch");
    let saved = settings
        .update(admin_id, patch_values, "req-set-1", ip())
        .await
        .expect("update settings");
    assert_eq!(
        saved.items[3].value,
        json!({"default_bp": 200, "by_currency": {"USD": 300}})
    );
    assert_eq!(saved.items[4].value, json!("https://fx.example.com/rates"));
    assert_eq!(saved.items[7].value, json!({"USD": 7.1}));
    let revisions_after: i64 = sqlx::query_scalar("SELECT count(*) FROM config_revisions")
        .fetch_one(&pool)
        .await
        .expect("revisions after");
    assert_eq!(
        revisions_before, revisions_after,
        "settings must not bump config_revisions"
    );
    assert_eq!(audit_count(&pool, "settings.update").await, 1);
    for (label, payload) in [
        (
            "bp",
            json!({"values": {"fx_markup": {"default_bp": 100001}}}),
        ),
        ("url", json!({"values": {"fx_provider_url": "ftp://x"}})),
        ("refresh", json!({"values": {"fx_refresh_seconds": 59}})),
        (
            "stale",
            json!({"values": {"fx_refresh_seconds": 1800, "fx_stale_seconds": 900}}),
        ),
        (
            "manual",
            json!({"values": {"fx_manual_rates": {"USD": -1}}}),
        ),
    ] {
        let request: UpdateSettingsRequest =
            serde_json::from_value(payload).unwrap_or_else(|error| panic!("{label}: {error}"));
        match settings
            .update(admin_id, request, "req-set-bad", ip())
            .await
        {
            Err(DomainError::InvalidRequest) => {}
            other => panic!("{label} should be invalid: {other:?}"),
        }
    }

    // ---------- holidays ----------
    let holidays = HolidaysService::new(&state);
    let holiday = holidays
        .create(
            admin_id,
            CreateHolidayRequest {
                date: "2026-10-01".into(),
                name: "国庆节".into(),
                timezone: None,
            },
            "req-hol-1",
            ip(),
        )
        .await
        .expect("create holiday");
    assert_eq!(holiday.timezone, "Asia/Shanghai");
    assert!(matches!(
        holidays
            .create(
                admin_id,
                CreateHolidayRequest {
                    date: "2026-10-01".into(),
                    name: "重复".into(),
                    timezone: None,
                },
                "req-hol-2",
                ip(),
            )
            .await,
        Err(DomainError::Conflict)
    ));
    assert!(matches!(
        holidays
            .create(
                admin_id,
                CreateHolidayRequest {
                    date: "2026-02-30".into(),
                    name: "非法".into(),
                    timezone: None,
                },
                "req-hol-3",
                ip(),
            )
            .await,
        Err(DomainError::InvalidRequest)
    ));
    let year_list = holidays.list(Some(2026), 1, 20).await.expect("list 2026");
    assert_eq!(year_list.total, 1);
    let other_year = holidays.list(Some(2025), 1, 20).await.expect("list 2025");
    assert_eq!(other_year.total, 0);
    holidays
        .delete(admin_id, "2026-10-01", "req-hol-4", ip())
        .await
        .expect("delete holiday");
    assert!(matches!(
        holidays
            .delete(admin_id, "2026-10-01", "req-hol-5", ip())
            .await,
        Err(DomainError::NotFound)
    ));
    assert_eq!(audit_count(&pool, "holiday.create").await, 1);
    assert_eq!(audit_count(&pool, "holiday.delete").await, 1);

    // ---------- fx ----------
    let fx = FxService::new(&state);
    let empty = fx.rates(1, 20).await.expect("empty fx");
    assert!(empty.current.is_empty());
    assert!(empty.history.is_empty());
    assert_eq!(empty.total, 0);
    sqlx::query(
        "INSERT INTO fx_rates (base_currency, quote_currency, market_rate, markup_bp, effective_rate, source, fetched_at) \
         VALUES ('USD', 'CNY', 7.1000000000, 0, 7.1000000000, 'provider', now() - interval '1 hour'), \
                ('USD', 'CNY', 7.2000000000, 200, 7.3440000000, 'settings-recalc', now()), \
                ('EUR', 'CNY', 7.8000000000, 0, 7.8000000000, 'provider', now() - interval '2 hours')",
    )
    .execute(&pool)
    .await
    .expect("seed fx");
    let rates = fx.rates(1, 20).await.expect("fx rates");
    assert_eq!(rates.current.len(), 2);
    assert_eq!(rates.total, 3);
    assert_eq!(rates.history.len(), 3);
    let usd = rates
        .current
        .iter()
        .find(|rate| rate.base_currency == "USD")
        .expect("usd current");
    assert!((usd.market_rate - 7.2).abs() < 1e-9);
    assert!((usd.effective_rate - 7.344).abs() < 1e-9);
    assert_eq!(usd.markup_bp, 200);
    assert_eq!(usd.source, "settings-recalc");

    // ---------- tenants group_id ----------
    let active_group: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, multiplier_bp, status) VALUES ('vip', 9000, 'active') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("active group");
    let disabled_group: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, multiplier_bp, status) VALUES ('old', 10000, 'disabled') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("disabled group");
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('Grouped', 'grouped') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("tenant");
    let tenants = TenantsService::new(&state);
    let request: UpdateTenantRequest =
        serde_json::from_value(json!({"group_id": active_group})).expect("group update");
    let tenant = tenants
        .update(admin_id, tenant_id, request, "req-ten-1", ip())
        .await
        .expect("assign group");
    assert_eq!(tenant.group_id, Some(active_group));
    assert_eq!(tenant.group_name.as_deref(), Some("vip"));
    let disabled_request: UpdateTenantRequest =
        serde_json::from_value(json!({"group_id": disabled_group})).expect("disabled group update");
    assert!(matches!(
        tenants
            .update(admin_id, tenant_id, disabled_request, "req-ten-2", ip())
            .await,
        Err(DomainError::InvalidRequest)
    ));
    let clear_request: UpdateTenantRequest =
        serde_json::from_value(json!({"group_id": null})).expect("clear group");
    let cleared = tenants
        .update(admin_id, tenant_id, clear_request, "req-ten-3", ip())
        .await
        .expect("clear group");
    assert_eq!(cleared.group_id, None);
    assert_eq!(cleared.group_name, None);

    // ---------- wallets / recharge micro-CNY ----------
    let admin = AuthenticatedAdmin {
        user: AdminUser {
            id: admin_id,
            username: "testadmin".into(),
            email: "testadmin@example.local".into(),
            display_name: "Test".into(),
            role: "super_admin".into(),
            status: "active".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            password_hash: "phc".into(),
        },
        session_id: Uuid::new_v4(),
        token_jti: "jti".into(),
    };
    let tenant2: Uuid = sqlx::query_scalar(
        "INSERT INTO tenants (name, slug) VALUES ('Wallet', 'wallet') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("wallet tenant");
    sqlx::query("INSERT INTO wallets (tenant_id, currency) VALUES ($1, 'CNY')")
        .bind(tenant2)
        .execute(&pool)
        .await
        .expect("wallet");
    let user2: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, display_name, role) \
         VALUES ($1, 'owner@wallet.local', 'Owner', 'owner') RETURNING id",
    )
    .bind(tenant2)
    .fetch_one(&pool)
    .await
    .expect("user");

    let wallets = WalletsService::new(&state);
    let wallet = wallets.find_by_tenant(tenant2).await.expect("find wallet");
    assert_eq!(wallet.balance, 0);
    assert_eq!(wallet.frozen, 0);
    assert_eq!(wallet.currency, "CNY");

    let recharge = RechargeService::new(&state);
    let portal_user = AuthenticatedPortalUser {
        user_id: user2,
        tenant_id: tenant2,
        email: "owner@wallet.local".into(),
        display_name: "Owner".into(),
        role: "owner".into(),
        user_status: "active".into(),
        tenant_name: "Wallet".into(),
        tenant_slug: "wallet".into(),
        tenant_status: "active".into(),
        tenant_contact_email: None,
        tenant_contact_phone: None,
        session_id: Uuid::new_v4(),
        token_jti: "jti".into(),
    };
    // 0.01 元以下拒绝，0.01 元恰好合法
    assert!(matches!(
        recharge
            .submit(
                &portal_user,
                CreateRechargeOrderRequest {
                    amount: 9_999,
                    transfer_ref: "TR-0".into(),
                    remark: None,
                    attachments: vec![],
                },
                "req-rc-0",
                ip(),
            )
            .await,
        Err(PortalError::InvalidRequest)
    ));
    let order = recharge
        .submit(
            &portal_user,
            CreateRechargeOrderRequest {
                amount: 100_500_000,
                transfer_ref: "TR-1".into(),
                remark: Some("充值".into()),
                attachments: vec![],
            },
            "req-rc-1",
            ip(),
        )
        .await
        .expect("submit recharge");
    assert_eq!(order.amount, 100_500_000);
    let approved = recharge
        .approve(
            &admin,
            order.id,
            mf_admin::modules::recharge::dto::ApproveOrderRequest {
                review_remark: None,
            },
            "req-rc-2",
            ip(),
        )
        .await
        .expect("approve recharge");
    assert_eq!(approved.wallet.balance, 100_500_000);
    assert_eq!(approved.wallet.version, 1);
    let ledger = wallets.ledger(tenant2, 1, 20).await.expect("wallet ledger");
    assert_eq!(ledger.total, 1);
    assert_eq!(ledger.items[0].amount, 100_500_000);
    assert_eq!(ledger.items[0].frozen_delta, 0);
    assert_eq!(ledger.items[0].frozen_after, 0);

    // 调账：正数、负数、0、超上限、越界
    let adjusted = recharge
        .adjust(
            &admin,
            tenant2,
            AdjustWalletRequest {
                amount: 12_340_000,
                reason: "补偿".into(),
                idempotency_key: Some("adj-0001".into()),
            },
            "req-rc-3",
            ip(),
        )
        .await
        .expect("adjust positive");
    assert_eq!(adjusted.wallet.balance, 112_840_000);
    let adjusted_neg = recharge
        .adjust(
            &admin,
            tenant2,
            AdjustWalletRequest {
                amount: -5_000_000,
                reason: "扣回".into(),
                idempotency_key: Some("adj-0002".into()),
            },
            "req-rc-4",
            ip(),
        )
        .await
        .expect("adjust negative");
    assert_eq!(adjusted_neg.wallet.balance, 107_840_000);
    assert_eq!(adjusted_neg.ledger.frozen_delta, 0);
    for (label, amount) in [
        ("zero", 0_i64),
        ("over_max", 1_000_000_000_000_001),
        ("overdraw", -200_000_000),
    ] {
        let result = recharge
            .adjust(
                &admin,
                tenant2,
                AdjustWalletRequest {
                    amount,
                    reason: "bad".into(),
                    idempotency_key: None,
                },
                "req-rc-bad",
                ip(),
            )
            .await;
        match (label, result) {
            ("overdraw", Err(DomainError::Conflict)) => {}
            (_, Err(DomainError::InvalidRequest)) => {}
            (_, Err(other)) => panic!("{label} unexpected error: {other}"),
            (_, Ok(_)) => panic!("{label} should not succeed"),
        }
    }
    let reject_order = recharge
        .submit(
            &portal_user,
            CreateRechargeOrderRequest {
                amount: 10_000,
                transfer_ref: "TR-2".into(),
                remark: None,
                attachments: vec![],
            },
            "req-rc-5",
            ip(),
        )
        .await
        .expect("submit rejectable");
    let rejected = recharge
        .reject(
            &admin,
            reject_order.id,
            RejectOrderRequest {
                review_remark: "未到账".into(),
            },
            "req-rc-6",
            ip(),
        )
        .await
        .expect("reject order");
    assert_eq!(rejected.order.status, "rejected");

    // 租户列表带分组字段（此时已清空）
    let tenant_list = tenants
        .list(1, 20, Some("Grouped".into()), None)
        .await
        .expect("tenant list");
    assert_eq!(tenant_list.items[0].group_id, None);

    drop(state);
    cleanup(&maintenance, &db_name).await;
    drop(pool);
}
