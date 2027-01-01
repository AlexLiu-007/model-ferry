use crate::modules::route_targets::repository::{RouteTargetGlobalItem, RouteTargetSummary};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use uuid::Uuid;

/// `normalize_targets` 反序列化：允许省略/`null`，拒绝重复 key 与非字符串值。
fn deserialize_normalize_targets<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error>
where
    D: Deserializer<'de>,
{
    struct NormalizeTargetsVisitor;

    impl<'de> Visitor<'de> for NormalizeTargetsVisitor {
        type Value = Option<BTreeMap<String, String>>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object mapping entry protocol to target protocol or null")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Ok(None)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Ok(None)
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: Deserializer<'de>,
        {
            deserializer
                .deserialize_map(NormalizeTargetsMapVisitor)
                .map(Some)
        }

        fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            NormalizeTargetsMapVisitor.visit_map(map).map(Some)
        }
    }

    struct NormalizeTargetsMapVisitor;

    impl<'de> Visitor<'de> for NormalizeTargetsMapVisitor {
        type Value = BTreeMap<String, String>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object mapping entry protocol to target protocol")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut out = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, String>()? {
                if out.insert(key.clone(), value).is_some() {
                    return Err(de::Error::custom(format!(
                        "duplicate normalize_targets key `{key}`"
                    )));
                }
            }
            Ok(out)
        }
    }

    deserializer.deserialize_option(NormalizeTargetsVisitor)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRouteTargetRequest {
    pub channel_id: Uuid,
    pub upstream_model: String,
    #[serde(default)]
    pub version_id: Option<Uuid>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub is_canary: Option<bool>,
    #[serde(default)]
    pub protocols: Option<Vec<String>>,
    #[serde(default, deserialize_with = "deserialize_normalize_targets")]
    pub normalize_targets: Option<BTreeMap<String, String>>,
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
    pub is_canary: Option<bool>,
    #[serde(default)]
    pub protocols: Option<Vec<String>>,
    #[serde(default, deserialize_with = "deserialize_normalize_targets")]
    pub normalize_targets: Option<BTreeMap<String, String>>,
}

impl UpdateRouteTargetRequest {
    pub fn has_fields(&self) -> bool {
        self.channel_id.is_some()
            || self.upstream_model.is_some()
            || self.priority.is_some()
            || self.weight.is_some()
            || self.is_canary.is_some()
            || self.protocols.is_some()
            || self.normalize_targets.is_some()
    }
}

#[derive(Serialize)]
pub struct RouteTargetListResponse {
    pub items: Vec<RouteTargetSummary>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchRouteTargetInput {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub channel_id: Uuid,
    pub upstream_model: String,
    pub priority: i64,
    pub weight: i64,
    #[serde(default)]
    pub is_canary: bool,
    pub protocols: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_normalize_targets")]
    pub normalize_targets: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchReplaceRouteTargetsRequest {
    #[serde(default)]
    pub version_id: Option<Uuid>,
    pub targets: Vec<BatchRouteTargetInput>,
}

#[derive(Deserialize)]
pub struct ListRouteTargetsQuery {
    pub alias_id: Option<String>,
    pub channel_id: Option<String>,
    pub version_id: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
pub struct ListAliasRouteTargetsQuery {
    pub version_id: Option<String>,
}

#[derive(Serialize)]
pub struct RouteTargetGlobalListResponse {
    pub items: Vec<RouteTargetGlobalItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}
