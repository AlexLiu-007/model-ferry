use crate::modules::wallets::ledger::LedgerEntrySummary;
use crate::modules::wallets::repository::WalletSummary;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct ListWalletsQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub tenant_id: Option<String>,
    pub currency: Option<String>,
}

#[derive(Deserialize)]
pub struct ListLedgerQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize)]
pub struct WalletListResponse {
    pub items: Vec<WalletSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Serialize)]
pub struct LedgerListResponse {
    pub items: Vec<LedgerEntrySummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
