use crate::modules::common::DomainError;
use crate::modules::config_revisions::dto::{
    ConfigRevisionListResponse, ConfigRevisionsQuery, LatestRevisionResponse, CONFIG_TABLE_NAMES,
};
use crate::modules::config_revisions::repository;
use crate::state::AppState;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

pub const MAX_PAGE_SIZE: i64 = 100;

pub struct ConfigRevisionsService {
    pool: PgPool,
}

impl ConfigRevisionsService {
    /// 配置版本查询固定使用 reader 池。
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.reader().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ConfigRevisionsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ConfigRevisionListResponse, DomainError> {
        let offset = pagination_offset(page, page_size).ok_or(DomainError::InvalidRequest)?;
        let table_name = parse_table_name(query.table_name)?;
        let from = parse_time(query.from)?;
        let to = parse_time(query.to)?;
        if let (Some(start), Some(end)) = (from, to) {
            if start > end {
                return Err(DomainError::InvalidRequest);
            }
        }
        let total = repository::count(&self.pool, table_name, from, to)
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list(&self.pool, table_name, from, to, page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        Ok(ConfigRevisionListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn latest(&self) -> Result<LatestRevisionResponse, DomainError> {
        let row = repository::latest(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        Ok(row.into())
    }
}

pub fn pagination_offset(page: i64, page_size: i64) -> Option<i64> {
    if page < 1 || !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return None;
    }
    (page - 1).checked_mul(page_size)
}

/// `table_name` 缺省/空白表示不过滤；白名单外的值返回 400。
pub fn parse_table_name(raw: Option<String>) -> Result<Option<&'static str>, DomainError> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    CONFIG_TABLE_NAMES
        .into_iter()
        .find(|name| *name == trimmed)
        .map(Some)
        .ok_or(DomainError::InvalidRequest)
}

fn parse_time(raw: Option<String>) -> Result<Option<DateTime<Utc>>, DomainError> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    DateTime::parse_from_rfc3339(trimmed)
        .map(|parsed| Some(parsed.with_timezone(&Utc)))
        .map_err(|_| DomainError::InvalidRequest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::config_revisions::dto::LatestRevisionRow;

    #[test]
    fn table_name_whitelist() {
        assert_eq!(parse_table_name(None).unwrap(), None);
        assert_eq!(parse_table_name(Some("  ".to_owned())).unwrap(), None);
        assert_eq!(
            parse_table_name(Some(" channel_keys ".to_owned())).unwrap(),
            Some("channel_keys")
        );
        for name in CONFIG_TABLE_NAMES {
            assert_eq!(parse_table_name(Some(name.to_owned())).unwrap(), Some(name));
        }
        assert!(parse_table_name(Some("usage_requests".to_owned())).is_err());
        assert!(parse_table_name(Some("CHANNELS".to_owned())).is_err());
    }

    #[test]
    fn latest_revision_mapping() {
        let empty = LatestRevisionResponse::from(None);
        assert_eq!(empty.revision, 0);
        assert_eq!(empty.table_name, None);
        assert_eq!(empty.op, None);
        assert_eq!(empty.summary, None);
        assert_eq!(empty.created_at, None);

        let created_at = DateTime::parse_from_rfc3339("2026-12-25T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mapped = LatestRevisionResponse::from(Some(LatestRevisionRow {
            id: 42,
            table_name: "channels".to_owned(),
            op: "update".to_owned(),
            summary: "channels updated 7".to_owned(),
            created_at,
        }));
        assert_eq!(mapped.revision, 42);
        assert_eq!(mapped.table_name.as_deref(), Some("channels"));
        assert_eq!(mapped.op.as_deref(), Some("update"));
        assert_eq!(mapped.summary.as_deref(), Some("channels updated 7"));
        assert_eq!(mapped.created_at, Some(created_at));
    }
}
