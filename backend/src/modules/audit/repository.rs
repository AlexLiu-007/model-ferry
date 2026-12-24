use crate::modules::audit::dto::{AuditFilter, AuditListItem};
use sqlx::PgPool;

const FILTER_SQL: &str = "WHERE ($1::text IS NULL OR a.action = $1) \
     AND ($2::text IS NULL OR a.target_type = $2) \
     AND ($3::text IS NULL OR a.target_id = $3) \
     AND ($4::text IS NULL OR a.actor_type = $4) \
     AND ($5::uuid IS NULL OR a.actor_id = $5) \
     AND ($6::timestamptz IS NULL OR a.created_at >= $6) \
     AND ($7::timestamptz IS NULL OR a.created_at <= $7)";

macro_rules! bind_filter {
    ($query:expr, $filter:expr) => {
        $query
            .bind($filter.action.as_deref())
            .bind($filter.target_type.as_deref())
            .bind($filter.target_id.as_deref())
            .bind($filter.actor_type.as_deref())
            .bind($filter.actor_id)
            .bind($filter.from)
            .bind($filter.to)
    };
}

pub async fn count(pool: &PgPool, filter: &AuditFilter) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT count(*) FROM audit_logs a {FILTER_SQL}");
    bind_filter!(sqlx::query_scalar::<_, i64>(&sql), filter)
        .fetch_one(pool)
        .await
}

pub async fn list(
    pool: &PgPool,
    filter: &AuditFilter,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditListItem>, sqlx::Error> {
    let sql = format!(
        "SELECT a.id, a.actor_type, a.actor_id, u.username AS actor_name, a.action, \
             a.target_type, a.target_id, a.detail, a.request_id, \
             a.ip_address::text AS ip_address, a.created_at \
         FROM audit_logs a \
         LEFT JOIN admin_users u ON a.actor_type = 'admin' AND u.id = a.actor_id \
         {FILTER_SQL} \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $8 OFFSET $9"
    );
    bind_filter!(sqlx::query_as::<_, AuditListItem>(&sql), filter)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}
