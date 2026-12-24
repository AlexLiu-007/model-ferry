use crate::modules::config_revisions::dto::{ConfigRevisionItem, LatestRevisionRow};
use chrono::{DateTime, Utc};
use sqlx::PgPool;

const FILTER_SQL: &str = "WHERE ($1::text IS NULL OR table_name = $1) \
     AND ($2::timestamptz IS NULL OR created_at >= $2) \
     AND ($3::timestamptz IS NULL OR created_at <= $3)";

pub async fn count(
    pool: &PgPool,
    table_name: Option<&str>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT count(*) FROM config_revisions {FILTER_SQL}");
    sqlx::query_scalar::<_, i64>(&sql)
        .bind(table_name)
        .bind(from)
        .bind(to)
        .fetch_one(pool)
        .await
}

pub async fn list(
    pool: &PgPool,
    table_name: Option<&str>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ConfigRevisionItem>, sqlx::Error> {
    let sql = format!(
        "SELECT id, table_name, op, row_id, summary, author_type, detail, created_at \
         FROM config_revisions {FILTER_SQL} \
         ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, ConfigRevisionItem>(&sql)
        .bind(table_name)
        .bind(from)
        .bind(to)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

pub async fn latest(pool: &PgPool) -> Result<Option<LatestRevisionRow>, sqlx::Error> {
    sqlx::query_as::<_, LatestRevisionRow>(
        "SELECT id, table_name, op, summary, created_at \
         FROM config_revisions ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
}
