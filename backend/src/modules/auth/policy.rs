//! 密码/登录安全策略：读取 `password_policy` 单行配置，校验历史密码复用。

use crate::modules::auth::password::verify_password;
use mf_config::Config;
use sqlx::{FromRow, PgPool};
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Debug, FromRow)]
pub struct PasswordPolicy {
    pub password_validity_days: i32,
    pub password_reminder_days: i32,
    pub temporary_password_length: i32,
    pub max_failed_login_attempts: i32,
    pub lockout_seconds: i32,
    pub password_history_count: i32,
}

impl Default for PasswordPolicy {
    fn default() -> Self {
        Self {
            password_validity_days: 30,
            password_reminder_days: 5,
            temporary_password_length: 16,
            max_failed_login_attempts: 5,
            lockout_seconds: 900,
            password_history_count: 3,
        }
    }
}

pub async fn load(pool: &PgPool) -> Result<PasswordPolicy, sqlx::Error> {
    sqlx::query_as::<_, PasswordPolicy>(
        "SELECT password_validity_days, password_reminder_days, temporary_password_length, \
                max_failed_login_attempts, lockout_seconds, password_history_count \
         FROM password_policy WHERE id = true",
    )
    .fetch_optional(pool)
    .await
    .map(|row| row.unwrap_or_default())
}

/// 把环境变量配置写入数据库策略行，供密码生命周期触发器使用。
pub async fn sync_from_config(pool: &PgPool, config: &Config) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE password_policy SET \
            password_validity_days = $1, \
            password_reminder_days = $2, \
            temporary_password_length = $3, \
            max_failed_login_attempts = $4, \
            lockout_seconds = $5, \
            password_history_count = $6, \
            updated_at = now() \
         WHERE id = true",
    )
    .bind(config.password_validity_days as i32)
    .bind(config.password_reminder_days as i32)
    .bind(config.temporary_password_length as i32)
    .bind(config.login_max_failed_attempts as i32)
    .bind(config.login_lockout_seconds as i32)
    .bind(config.password_history_count as i32)
    .execute(pool)
    .await
    .map(|_| ())
}

/// 返回新密码是否与最近 `history_count` 条历史密码重复。
pub async fn password_reused(
    pool: &PgPool,
    user_type: &str,
    user_id: Uuid,
    new_password: String,
    history_count: i32,
) -> Result<bool, sqlx::Error> {
    if history_count <= 0 {
        return Ok(false);
    }
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT password_hash FROM password_history \
         WHERE user_type = $1 AND user_id = $2 \
         ORDER BY created_at DESC, id DESC LIMIT $3",
    )
    .bind(user_type)
    .bind(user_id)
    .bind(history_count as i64)
    .fetch_all(pool)
    .await?;
    if hashes.is_empty() {
        return Ok(false);
    }
    let reused = tokio::task::spawn_blocking(move || {
        hashes
            .iter()
            .any(|encoded| verify_password(&new_password, encoded).unwrap_or(false))
    })
    .await
    .unwrap_or(false);
    Ok(reused)
}

/// 管理端登录失败锁定策略（失败时回退默认值，避免策略表异常阻断登录）。
pub async fn login_policy(pool: &PgPool) -> PasswordPolicy {
    tokio::time::timeout(Duration::from_secs(2), load(pool))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}
