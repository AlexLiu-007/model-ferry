use crate::modules::route_targets::repository::RouteTargetSummary;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRouteTargetRequest {
    pub channel_id: Uuid,
    pub upstream_model: String,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub transform: Option<String>,
    #[serde(default)]
    pub capabilities: Option<Vec<String>>,
    #[serde(default)]
    pub protocols: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRouteTargetRequest {
    #[serde(default)]
    pub channel_id: Option<Uuid>,
    #[serde(default)]
    pub upstream_model: Option<String>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub transform: Option<String>,
    #[serde(default)]
    pub capabilities: Option<Vec<String>>,
    #[serde(default)]
    pub protocols: Option<Vec<String>>,
}

impl UpdateRouteTargetRequest {
    pub fn has_fields(&self) -> bool {
        self.channel_id.is_some()
            || self.upstream_model.is_some()
            || self.priority.is_some()
            || self.weight.is_some()
            || self.transform.is_some()
            || self.capabilities.is_some()
            || self.protocols.is_some()
    }
}

#[derive(Serialize)]
pub struct RouteTargetListResponse {
    pub items: Vec<RouteTargetSummary>,
}
