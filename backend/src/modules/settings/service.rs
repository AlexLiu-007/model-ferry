use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::DomainError;
use crate::modules::settings::dto::{self, SettingsResponse, UpdateSettingsRequest};
use crate::modules::settings::repository;
use crate::state::AppState;
use serde_json::{json, Map};
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub const SETTINGS_AUDIT_TARGET_TYPE: &str = "settings";
pub const SETTINGS_AUDIT_TARGET_ID: &str = "platform";

pub struct SettingsService {
    pool: PgPool,
}

impl SettingsService {
    /// 设置读写固定使用 primary（读己之写）。
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(&self) -> Result<SettingsResponse, DomainError> {
        let rows = repository::list_from_pool(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        Ok(dto::build_response(&rows))
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        request: UpdateSettingsRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<SettingsResponse, DomainError> {
        let changes = dto::validate_patch(&request.values).ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let existing = repository::list_on(&mut transaction)
            .await
            .map_err(DomainError::internal)?;
        let mut changed = Vec::with_capacity(changes.len());
        let mut before = Map::new();
        let mut after = Map::new();
        for (key, value) in changes {
            let before_value = existing
                .iter()
                .find(|row| row.key == key)
                .map(|row| row.value.clone())
                .or_else(|| dto::default_value(key))
                .unwrap_or(serde_json::Value::Null);
            let after_value = value.to_json();
            repository::upsert_on(&mut transaction, key, &after_value, actor_id)
                .await
                .map_err(DomainError::internal)?;
            changed.push(key);
            before.insert(key.to_owned(), before_value);
            after.insert(key.to_owned(), after_value);
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "settings.update",
            target_type: SETTINGS_AUDIT_TARGET_TYPE,
            target_id: Some(SETTINGS_AUDIT_TARGET_ID.to_owned()),
            detail: json!({
                "changed": changed,
                "before": before,
                "after": after,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        let rows = repository::list_on(&mut transaction)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(dto::build_response(&rows))
    }
}

/// 行为开关读取：固定 primary、无缓存；行缺失或值非法时回退 `default`。
pub async fn get_bool(pool: &PgPool, key: &str, default: bool) -> Result<bool, sqlx::Error> {
    Ok(repository::fetch_bool(pool, key).await?.unwrap_or(default))
}
