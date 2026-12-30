use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow)]
pub struct DueKey {
    pub id: Uuid,
    pub channel_name: String,
    pub label: String,
    pub secret_last4: String,
    pub expires_at: DateTime<Utc>,
}

pub async fn list_due_keys(
    pool: &PgPool,
    now: DateTime<Utc>,
    remind_days: u32,
) -> Result<Vec<DueKey>, sqlx::Error> {
    sqlx::query_as::<_, DueKey>(
        "SELECT k.id, c.name AS channel_name, k.label, k.secret_last4, k.expires_at \
         FROM channel_keys k \
         JOIN channels c ON c.id = k.channel_id \
         WHERE k.status = 'active' \
           AND c.status = 'active' \
           AND k.expires_at IS NOT NULL \
           AND k.expires_at > $1 \
           AND k.expires_at <= $1 + ($2::bigint * interval '1 day') \
           AND NOT EXISTS ( \
               SELECT 1 FROM channel_key_expiry_reminders r \
               WHERE r.key_id = k.id AND r.expires_at = k.expires_at \
           ) \
         ORDER BY k.expires_at ASC, k.id ASC",
    )
    .bind(now)
    .bind(i64::from(remind_days))
    .fetch_all(pool)
    .await
}

pub async fn list_admin_recipients(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT lower(email) FROM admin_users \
         WHERE status = 'active' AND username <> 'admin' AND btrim(email) <> '' \
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
}

pub async fn record_reminders(pool: &PgPool, keys: &[DueKey]) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    for key in keys {
        sqlx::query(
            "INSERT INTO channel_key_expiry_reminders (key_id, expires_at) \
             VALUES ($1, $2) \
             ON CONFLICT (key_id, expires_at) DO NOTHING",
        )
        .bind(key.id)
        .bind(key.expires_at)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await
}
