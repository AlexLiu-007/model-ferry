use crate::modules::email_verification::code::VerifyOutcome;
use chrono::{Duration as ChronoDuration, Utc};
use sqlx::{FromRow, PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

pub const CODE_TTL_SECS: i64 = 600;
pub const RESEND_COOLDOWN_SECS: i64 = 60;
pub const MAX_CODES_PER_HOUR: i64 = 5;
pub const MAX_ATTEMPTS: i32 = 5;
const ADVISORY_LOCK_NAMESPACE: &str = "model-ferry:email-code";

#[derive(FromRow)]
struct CodeRow {
    id: Uuid,
    code: String,
    attempts: i32,
}

/// 发码前在事务内按邮箱串行化，保证并发请求也遵守冷却窗口与小时上限。
pub async fn issue_code(
    pool: &PgPool,
    purpose: &str,
    email: &str,
    context_id: Option<Uuid>,
    code: &str,
    request_ip: Option<IpAddr>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let lock_key = format!(
        "{ADVISORY_LOCK_NAMESPACE}:{}:{}",
        purpose,
        email.trim().to_ascii_lowercase()
    );
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1)::bigint)")
        .bind(lock_key)
        .execute(&mut *transaction)
        .await?;

    let cooldown: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM email_verification_codes \
         WHERE lower(email) = lower($1) AND purpose = $2 \
           AND created_at > now() - ($3::bigint * interval '1 second'))",
    )
    .bind(email)
    .bind(purpose)
    .bind(RESEND_COOLDOWN_SECS)
    .fetch_one(&mut *transaction)
    .await?;
    if cooldown {
        transaction.rollback().await?;
        return Ok(None);
    }

    let recent_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_verification_codes \
         WHERE lower(email) = lower($1) AND purpose = $2 \
           AND created_at > now() - ($3::bigint * interval '1 second')",
    )
    .bind(email)
    .bind(purpose)
    .bind(3600_i64)
    .fetch_one(&mut *transaction)
    .await?;
    if recent_count >= MAX_CODES_PER_HOUR {
        transaction.rollback().await?;
        return Ok(None);
    }

    sqlx::query(
        "UPDATE email_verification_codes SET consumed_at = now() \
         WHERE lower(email) = lower($1) AND purpose = $2 AND consumed_at IS NULL",
    )
    .bind(email)
    .bind(purpose)
    .execute(&mut *transaction)
    .await?;

    let id = Uuid::new_v4();
    let expires_at = Utc::now() + ChronoDuration::seconds(CODE_TTL_SECS);
    sqlx::query(
        "INSERT INTO email_verification_codes \
            (id, purpose, email, context_id, code, attempts, expires_at, request_ip) \
         VALUES ($1, $2, $3, $4, $5, 0, $6, $7)",
    )
    .bind(id)
    .bind(purpose)
    .bind(email)
    .bind(context_id)
    .bind(code)
    .bind(expires_at)
    .bind(request_ip.map(|ip| ip.to_string()))
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Some(id))
}

pub async fn delete_code(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM email_verification_codes WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// 在调用方事务内消费验证码；不匹配时只累加尝试次数，由调用方提交该计数。
pub async fn verify_code(
    connection: &mut PgConnection,
    purpose: &str,
    email: &str,
    context_id: Option<Uuid>,
    code: &str,
) -> Result<VerifyOutcome, sqlx::Error> {
    let row = sqlx::query_as::<_, CodeRow>(
        "SELECT id, code, attempts \
         FROM email_verification_codes \
         WHERE lower(email) = lower($1) AND purpose = $2 \
           AND context_id IS NOT DISTINCT FROM $3::uuid \
           AND consumed_at IS NULL AND expires_at > now() \
         ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
    )
    .bind(email)
    .bind(purpose)
    .bind(context_id)
    .fetch_optional(&mut *connection)
    .await?;
    let Some(row) = row else {
        return Ok(VerifyOutcome::Missing);
    };
    if row.attempts >= MAX_ATTEMPTS {
        return Ok(VerifyOutcome::Missing);
    }
    if row.code == code {
        sqlx::query("UPDATE email_verification_codes SET consumed_at = now() WHERE id = $1")
            .bind(row.id)
            .execute(&mut *connection)
            .await?;
        return Ok(VerifyOutcome::Matched);
    }
    let next_attempts = row.attempts + 1;
    if next_attempts >= MAX_ATTEMPTS {
        sqlx::query(
            "UPDATE email_verification_codes SET attempts = $2, consumed_at = now() WHERE id = $1",
        )
        .bind(row.id)
        .bind(next_attempts)
        .execute(&mut *connection)
        .await?;
    } else {
        sqlx::query("UPDATE email_verification_codes SET attempts = $2 WHERE id = $1")
            .bind(row.id)
            .bind(next_attempts)
            .execute(&mut *connection)
            .await?;
    }
    Ok(VerifyOutcome::Mismatch)
}
