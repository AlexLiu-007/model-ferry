use crate::modules::common::DomainError;
use crate::modules::wallets::dto::{LedgerListResponse, WalletListResponse};
use crate::modules::wallets::ledger;
use crate::modules::wallets::repository::{self, WalletSummary};
use crate::modules::wallets::validation;
use crate::state::AppState;
use sqlx::PgPool;
use uuid::Uuid;

pub struct WalletsService {
    pool: PgPool,
}

impl WalletsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        page: i64,
        page_size: i64,
        tenant_id: Option<Uuid>,
        currency: Option<String>,
    ) -> Result<WalletListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(value) = currency.as_deref() {
            if !validation::currency_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_wallets(&mut transaction, tenant_id, currency.as_deref())
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list_wallets(
            &mut transaction,
            tenant_id,
            currency.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(WalletListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find_by_tenant(&self, tenant_id: Uuid) -> Result<WalletSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        if !repository::tenant_exists(&mut connection, tenant_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::find_wallet_by_tenant(&mut connection, tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn ledger(
        &self,
        tenant_id: Uuid,
        page: i64,
        page_size: i64,
    ) -> Result<LedgerListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let wallet = repository::find_wallet_by_tenant(&mut transaction, tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let total = ledger::count_entries(&mut transaction, wallet.id)
            .await
            .map_err(DomainError::internal)?;
        let items = ledger::list_entries(&mut transaction, wallet.id, page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(LedgerListResponse {
            items,
            total,
            page,
            page_size,
        })
    }
}
