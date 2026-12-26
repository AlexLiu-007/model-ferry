use crate::modules::fx::repository::FxRateItem;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct ListFxRatesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Serialize)]
pub struct FxRatesResponse {
    pub current: Vec<FxRateItem>,
    pub history: Vec<FxRateItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
