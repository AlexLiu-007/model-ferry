use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct BillingSchedule {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub timezone: String,
    pub holiday_calendar: String,
    pub rules: Value,
    pub used_by_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct BillingScheduleUpdate<'a> {
    pub name: Option<&'a str>,
    pub description: Option<&'a str>,
    pub timezone: Option<&'a str>,
    pub holiday_calendar: Option<&'a str>,
    pub rules: Option<&'a Value>,
}

const SELECT_SQL: &str = "SELECT s.id, s.name, s.description, s.timezone, s.holiday_calendar, \
     s.rules, \
     (SELECT count(*) FROM model_prices p WHERE p.schedule_id = s.id)::bigint AS used_by_count, \
     s.created_at, s.updated_at \
     FROM billing_schedules s";

pub async fn list_schedules(
    connection: &mut PgConnection,
) -> Result<Vec<BillingSchedule>, sqlx::Error> {
    let query = format!("{SELECT_SQL} ORDER BY s.name ASC, s.id ASC");
    sqlx::query_as::<_, BillingSchedule>(&query)
        .fetch_all(connection)
        .await
}

pub async fn find_schedule(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<BillingSchedule>, sqlx::Error> {
    let query = format!("{SELECT_SQL} WHERE s.id = $1");
    sqlx::query_as::<_, BillingSchedule>(&query)
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_schedule(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM billing_schedules WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map(|row| row.is_some())
}

pub async fn name_exists(
    connection: &mut PgConnection,
    name: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM billing_schedules \
         WHERE lower(name) = lower($1) AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_schedule(
    connection: &mut PgConnection,
    name: &str,
    description: &str,
    timezone: &str,
    holiday_calendar: &str,
    rules: &Value,
    actor_id: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO billing_schedules \
         (name, description, timezone, holiday_calendar, rules, created_by, updated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $6) RETURNING id",
    )
    .bind(name)
    .bind(description)
    .bind(timezone)
    .bind(holiday_calendar)
    .bind(rules)
    .bind(actor_id)
    .fetch_one(connection)
    .await
}

pub async fn update_schedule(
    connection: &mut PgConnection,
    id: Uuid,
    update: &BillingScheduleUpdate<'_>,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE billing_schedules SET \
            name = COALESCE($2, name), \
            description = COALESCE($3, description), \
            timezone = COALESCE($4, timezone), \
            holiday_calendar = COALESCE($5, holiday_calendar), \
            rules = COALESCE($6, rules), \
            updated_by = $7, \
            updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(update.name)
    .bind(update.description)
    .bind(update.timezone)
    .bind(update.holiday_calendar)
    .bind(update.rules)
    .bind(actor_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn count_references(connection: &mut PgConnection, id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM model_prices WHERE schedule_id = $1")
        .bind(id)
        .fetch_one(connection)
        .await
}

pub async fn delete_schedule(connection: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM billing_schedules WHERE id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
