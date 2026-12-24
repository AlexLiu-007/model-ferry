use crate::modules::audit::dto::{AuditFilter, AuditListQuery, AuditListResponse};
use crate::modules::audit::repository;
use crate::modules::common::DomainError;
use crate::state::AppState;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

pub const MAX_PAGE_SIZE: i64 = 100;

pub struct AuditService {
    pool: PgPool,
}

impl AuditService {
    /// 审计查询固定使用 reader 池（未配置副本时回退 primary 并告警）。
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.reader().clone(),
        }
    }

    pub async fn list(
        &self,
        query: AuditListQuery,
        page: i64,
        page_size: i64,
    ) -> Result<AuditListResponse, DomainError> {
        let offset = pagination_offset(page, page_size).ok_or(DomainError::InvalidRequest)?;
        let filter = build_filter(query)?;
        let total = repository::count(&self.pool, &filter)
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list(&self.pool, &filter, page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        Ok(AuditListResponse {
            items,
            total,
            page,
            page_size,
        })
    }
}

pub fn pagination_offset(page: i64, page_size: i64) -> Option<i64> {
    if page < 1 || !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return None;
    }
    (page - 1).checked_mul(page_size)
}

/// 把 HTTP 查询参数收敛为参数化筛选条件：空白串不参与过滤，非法 UUID/时间与倒置区间返回 400。
pub fn build_filter(query: AuditListQuery) -> Result<AuditFilter, DomainError> {
    let actor_id = match non_empty(query.actor_id) {
        Some(raw) => Some(Uuid::parse_str(&raw).map_err(|_| DomainError::InvalidRequest)?),
        None => None,
    };
    let from = parse_time(query.from)?;
    let to = parse_time(query.to)?;
    if let (Some(start), Some(end)) = (from, to) {
        if start > end {
            return Err(DomainError::InvalidRequest);
        }
    }
    Ok(AuditFilter {
        action: non_empty(query.action),
        target_type: non_empty(query.target_type),
        target_id: non_empty(query.target_id),
        actor_type: non_empty(query.actor_type),
        actor_id,
        from,
        to,
    })
}

fn non_empty(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_time(raw: Option<String>) -> Result<Option<DateTime<Utc>>, DomainError> {
    match non_empty(raw) {
        None => Ok(None),
        Some(value) => DateTime::parse_from_rfc3339(&value)
            .map(|parsed| Some(parsed.with_timezone(&Utc)))
            .map_err(|_| DomainError::InvalidRequest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query() -> AuditListQuery {
        AuditListQuery {
            action: None,
            target_type: None,
            target_id: None,
            actor_type: None,
            actor_id: None,
            from: None,
            to: None,
            page: None,
            page_size: None,
        }
    }

    #[test]
    fn pagination_bounds() {
        assert_eq!(pagination_offset(1, 20), Some(0));
        assert_eq!(pagination_offset(3, 100), Some(200));
        assert_eq!(pagination_offset(0, 20), None);
        assert_eq!(pagination_offset(1, 0), None);
        assert_eq!(pagination_offset(1, 101), None);
        assert_eq!(pagination_offset(i64::MAX, 100), None);
    }

    #[test]
    fn filter_normalizes_blank_and_rejects_invalid() {
        let filter = build_filter(AuditListQuery {
            action: Some(" auth.login ".to_owned()),
            target_type: Some("   ".to_owned()),
            actor_type: Some("admin".to_owned()),
            actor_id: Some("2f1c0a3e-5b5b-4e2f-9d6d-4d4f4d4f4d4f".to_owned()),
            from: Some("2026-12-01T00:00:00Z".to_owned()),
            to: Some("2026-12-02T00:00:00+08:00".to_owned()),
            ..query()
        })
        .unwrap();
        assert_eq!(filter.action.as_deref(), Some("auth.login"));
        assert_eq!(filter.target_type, None);
        assert_eq!(filter.actor_type.as_deref(), Some("admin"));
        assert!(filter.actor_id.is_some());
        assert!(filter.from.is_some());
        assert!(filter.to.is_some());

        assert!(build_filter(AuditListQuery {
            actor_id: Some("not-a-uuid".to_owned()),
            ..query()
        })
        .is_err());
        assert!(build_filter(AuditListQuery {
            from: Some("2026-12-25".to_owned()),
            ..query()
        })
        .is_err());
        assert!(build_filter(AuditListQuery {
            from: Some("2026-12-02T00:00:00Z".to_owned()),
            to: Some("2026-12-01T00:00:00Z".to_owned()),
            ..query()
        })
        .is_err());
    }
}
