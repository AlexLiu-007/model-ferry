use crate::modules::holidays::repository::HolidayItem;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct ListHolidaysQuery {
    pub year: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateHolidayRequest {
    pub date: String,
    pub name: String,
    #[serde(default)]
    pub timezone: Option<String>,
}

#[derive(Serialize)]
pub struct HolidayListResponse {
    pub items: Vec<HolidayItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
