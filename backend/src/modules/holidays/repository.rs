use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct HolidayItem {
    pub date: NaiveDate,
    pub name: String,
    pub timezone: String,
    pub created_at: DateTime<Utc>,
}

fn year_bounds(year: Option<i32>) -> (Option<NaiveDate>, Option<NaiveDate>) {
    match year {
        Some(year) => (
            NaiveDate::from_ymd_opt(year, 1, 1),
            NaiveDate::from_ymd_opt(year + 1, 1, 1),
        ),
        None => (None, None),
    }
}

pub async fn count_holidays(
    connection: &mut PgConnection,
    year: Option<i32>,
) -> Result<i64, sqlx::Error> {
    let (start, end) = year_bounds(year);
    sqlx::query_scalar(
        "SELECT count(*) FROM holiday_calendar \
         WHERE ($1::date IS NULL OR date >= $1) AND ($2::date IS NULL OR date < $2)",
    )
    .bind(start)
    .bind(end)
    .fetch_one(connection)
    .await
}

pub async fn list_holidays(
    connection: &mut PgConnection,
    year: Option<i32>,
    limit: i64,
    offset: i64,
) -> Result<Vec<HolidayItem>, sqlx::Error> {
    let (start, end) = year_bounds(year);
    sqlx::query_as::<_, HolidayItem>(
        "SELECT date, name, timezone, created_at FROM holiday_calendar \
         WHERE ($1::date IS NULL OR date >= $1) AND ($2::date IS NULL OR date < $2) \
         ORDER BY date ASC LIMIT $3 OFFSET $4",
    )
    .bind(start)
    .bind(end)
    .bind(limit)
    .bind(offset)
    .fetch_all(connection)
    .await
}

pub async fn date_exists(
    connection: &mut PgConnection,
    date: NaiveDate,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM holiday_calendar WHERE date = $1)")
        .bind(date)
        .fetch_one(connection)
        .await
}

pub async fn insert_holiday(
    connection: &mut PgConnection,
    date: NaiveDate,
    name: &str,
    timezone: &str,
) -> Result<HolidayItem, sqlx::Error> {
    sqlx::query_as::<_, HolidayItem>(
        "INSERT INTO holiday_calendar (date, name, timezone) VALUES ($1, $2, $3) \
         RETURNING date, name, timezone, created_at",
    )
    .bind(date)
    .bind(name)
    .bind(timezone)
    .fetch_one(connection)
    .await
}

pub async fn find_holiday(
    connection: &mut PgConnection,
    date: NaiveDate,
) -> Result<Option<HolidayItem>, sqlx::Error> {
    sqlx::query_as::<_, HolidayItem>(
        "SELECT date, name, timezone, created_at FROM holiday_calendar WHERE date = $1",
    )
    .bind(date)
    .fetch_optional(connection)
    .await
}

pub async fn delete_holiday(
    connection: &mut PgConnection,
    date: NaiveDate,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM holiday_calendar WHERE date = $1")
        .bind(date)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}
