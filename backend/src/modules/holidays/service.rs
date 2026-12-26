use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::holidays::dto::{CreateHolidayRequest, HolidayListResponse};
use crate::modules::holidays::repository::{self, HolidayItem};
use crate::modules::holidays::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;

pub struct HolidaysService {
    pool: PgPool,
}

impl HolidaysService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        year: Option<i32>,
        page: i64,
        page_size: i64,
    ) -> Result<HolidayListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(year) = year {
            if !validation::year_is_valid(year) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_holidays(&mut transaction, year)
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list_holidays(&mut transaction, year, page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(HolidayListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn create(
        &self,
        actor_id: uuid::Uuid,
        request: CreateHolidayRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<HolidayItem, DomainError> {
        let Some(date) = validation::parse_date(&request.date) else {
            return Err(DomainError::InvalidRequest);
        };
        let name = request.name.trim().to_owned();
        let timezone = request
            .timezone
            .unwrap_or_else(|| validation::DEFAULT_TIMEZONE.to_owned());
        if !validation::name_is_valid(&name) || !validation::timezone_is_valid(&timezone) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::date_exists(&mut transaction, date)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created =
            match repository::insert_holiday(&mut transaction, date, &name, &timezone).await {
                Ok(created) => created,
                Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
                Err(error) => return Err(DomainError::internal(error)),
            };
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "holiday.create",
            target_type: "holiday",
            target_id: Some(date.format("%Y-%m-%d").to_string()),
            detail: json!({
                "date": date.format("%Y-%m-%d").to_string(),
                "name": &created.name,
                "timezone": &created.timezone,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(created)
    }

    pub async fn delete(
        &self,
        actor_id: uuid::Uuid,
        date_raw: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let Some(date) = validation::parse_date(date_raw) else {
            return Err(DomainError::InvalidRequest);
        };
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let existing = repository::find_holiday(&mut transaction, date)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_holiday(&mut transaction, date)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "holiday.delete",
            target_type: "holiday",
            target_id: Some(date.format("%Y-%m-%d").to_string()),
            detail: json!({
                "date": date.format("%Y-%m-%d").to_string(),
                "name": &existing.name,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }
}

/// 解析 `?year=`：缺省/空串 -> `Some(None)`，合法年份 -> `Some(Some(year))`，非法 -> `None`。
pub fn parse_year(raw: Option<&str>) -> Option<Option<i32>> {
    match raw {
        None | Some("") => Some(None),
        Some(value) => value.trim().parse::<i32>().ok().map(Some),
    }
}
