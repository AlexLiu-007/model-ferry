use crate::modules::common::DomainError;
use crate::modules::fx::dto::FxRatesResponse;
use crate::modules::fx::repository;
use crate::state::AppState;
use sqlx::PgPool;

pub struct FxService {
    pool: PgPool,
}

impl FxService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn rates(&self, page: i64, page_size: i64) -> Result<FxRatesResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let current = repository::list_current(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        let total = repository::count_history(&self.pool)
            .await
            .map_err(DomainError::internal)?;
        let history = repository::list_history(&self.pool, page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        Ok(FxRatesResponse {
            current,
            history,
            total,
            page,
            page_size,
        })
    }
}
