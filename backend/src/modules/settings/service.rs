use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::DomainError;
use crate::modules::settings::dto::{self, SettingsResponse, UpdateSettingsRequest};
use crate::modules::settings::repository;
use crate::state::AppState;
use serde_json::{json, Map, Value};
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
        if !fx_thresholds_allow(&existing, &changes) {
            return Err(DomainError::InvalidRequest);
        }
        let diff = build_diff(&existing, changes);
        for key in &diff.changed {
            if let Some(value) = diff.after.get(*key) {
                repository::upsert_on(&mut transaction, key, value, actor_id)
                    .await
                    .map_err(DomainError::internal)?;
            }
        }
        if !diff.changed.is_empty() {
            let audit = AuditEntry {
                actor_type: "admin",
                actor_id: Some(actor_id),
                action: "settings.update",
                target_type: SETTINGS_AUDIT_TARGET_TYPE,
                target_id: Some(SETTINGS_AUDIT_TARGET_ID.to_owned()),
                detail: json!({
                    "changed": diff.changed,
                    "before": diff.before,
                    "after": diff.after,
                }),
                request_id: Some(request_id),
                ip_address: client_ip,
            };
            insert_audit_on(&mut transaction, &audit)
                .await
                .map_err(DomainError::internal)?;
        }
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

/// 校验 `fx_stale_seconds >= fx_refresh_seconds`：以本次提交值优先，否则取已有行/默认值。
fn fx_thresholds_allow(
    existing: &[dto::SettingRow],
    changes: &[(&'static str, dto::SettingValue)],
) -> bool {
    let effective = |key: &str| -> Option<i64> {
        changes
            .iter()
            .find(|(change_key, _)| *change_key == key)
            .map(|(_, value)| value.to_json())
            .or_else(|| {
                existing
                    .iter()
                    .find(|row| row.key == key)
                    .map(|row| row.value.clone())
            })
            .or_else(|| dto::default_value(key))
            .and_then(|value| value.as_i64())
    };
    let refresh = effective(dto::KEY_FX_REFRESH_SECONDS).unwrap_or(dto::DEFAULT_FX_REFRESH_SECONDS);
    let stale = effective(dto::KEY_FX_STALE_SECONDS).unwrap_or(dto::DEFAULT_FX_STALE_SECONDS);
    stale >= refresh
}

/// 提交值与当前有效值（数据库行或默认值）的差异；无变化的键不进入任何集合。
#[derive(Debug, Default, PartialEq)]
struct SettingDiff {
    changed: Vec<&'static str>,
    before: Map<String, Value>,
    after: Map<String, Value>,
}

fn build_diff(
    existing: &[dto::SettingRow],
    changes: Vec<(&'static str, dto::SettingValue)>,
) -> SettingDiff {
    let mut diff = SettingDiff::default();
    for (key, value) in changes {
        let before_value = existing
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.value.clone())
            .or_else(|| dto::default_value(key))
            .unwrap_or(Value::Null);
        let after_value = value.to_json();
        if before_value == after_value {
            continue;
        }
        diff.changed.push(key);
        diff.before.insert(key.to_owned(), before_value);
        diff.after.insert(key.to_owned(), after_value);
    }
    diff
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::settings::dto::{
        SettingRow, SettingValue, KEY_FX_REFRESH_SECONDS, KEY_FX_STALE_SECONDS, KEY_PLATFORM_NAME,
        KEY_PORTAL_INVITE_ENABLED, KEY_PORTAL_REGISTRATION_ENABLED,
    };
    use chrono::{TimeZone, Utc};

    fn row(key: &str, value: Value) -> SettingRow {
        SettingRow {
            key: key.to_owned(),
            value,
            updated_by: None,
            updated_at: Utc.timestamp_opt(0, 0).unwrap(),
        }
    }

    #[test]
    fn stale_must_not_be_below_refresh() {
        let existing = vec![row(KEY_FX_REFRESH_SECONDS, json!(600))];
        assert!(!fx_thresholds_allow(
            &existing,
            &[(KEY_FX_STALE_SECONDS, SettingValue::Int(599))]
        ));
        assert!(fx_thresholds_allow(
            &existing,
            &[(KEY_FX_STALE_SECONDS, SettingValue::Int(600))]
        ));
        assert!(!fx_thresholds_allow(
            &existing,
            &[(KEY_FX_REFRESH_SECONDS, SettingValue::Int(3601))]
        ));
        assert!(fx_thresholds_allow(
            &existing,
            &[
                (KEY_FX_REFRESH_SECONDS, SettingValue::Int(1200)),
                (KEY_FX_STALE_SECONDS, SettingValue::Int(1200)),
            ]
        ));
        assert!(fx_thresholds_allow(
            &existing,
            &[(KEY_FX_REFRESH_SECONDS, SettingValue::Int(120))]
        ));
        assert!(fx_thresholds_allow(&[], &[]));
    }

    #[test]
    fn diff_only_contains_actual_changes() {
        let existing = vec![
            row(KEY_PLATFORM_NAME, json!("模渡")),
            row(KEY_PORTAL_REGISTRATION_ENABLED, json!(true)),
        ];

        let unchanged = build_diff(
            &existing,
            vec![
                (KEY_PLATFORM_NAME, SettingValue::Text("模渡".to_owned())),
                (KEY_PORTAL_REGISTRATION_ENABLED, SettingValue::Bool(true)),
            ],
        );
        assert!(unchanged.changed.is_empty());
        assert!(unchanged.before.is_empty());
        assert!(unchanged.after.is_empty());

        let defaults_unchanged = build_diff(
            &[],
            vec![
                (KEY_PLATFORM_NAME, SettingValue::Text("模渡".to_owned())),
                (KEY_PORTAL_INVITE_ENABLED, SettingValue::Bool(true)),
            ],
        );
        assert!(defaults_unchanged.changed.is_empty());

        let changed = build_diff(
            &existing,
            vec![
                (KEY_PLATFORM_NAME, SettingValue::Text("模渡运营".to_owned())),
                (KEY_PORTAL_INVITE_ENABLED, SettingValue::Bool(false)),
            ],
        );
        assert_eq!(
            changed.changed,
            vec![KEY_PLATFORM_NAME, KEY_PORTAL_INVITE_ENABLED]
        );
        assert_eq!(
            Value::Object(changed.before.clone()),
            json!({"platform_name": "模渡", "portal_invite_enabled": true})
        );
        assert_eq!(
            Value::Object(changed.after.clone()),
            json!({"platform_name": "模渡运营", "portal_invite_enabled": false})
        );
    }
}
