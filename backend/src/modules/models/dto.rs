use crate::modules::models::repository::{ModelAliasSummary, PortalModelSummary};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

/// 将显式 `null` 反序列化为 `Some(None)`，字段缺省保持 `None`（用于 PATCH 区分「清空」与「不修改」）。
fn deserialize_some_i32<'de, D>(deserializer: D) -> Result<Option<Option<i32>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<i32>::deserialize(deserializer).map(Some)
}

/// 与 `deserialize_some_i32` 同理：字段缺省保持 `None`，显式 `null` 为 `Some(None)`（PATCH 需拒绝清空），
/// 数组为 `Some(Some(values))`。
fn deserialize_some_string_vec<'de, D>(
    deserializer: D,
) -> Result<Option<Option<Vec<String>>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Vec<String>>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelAliasRequest {
    pub name: String,
    pub provider_id: Uuid,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub input_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub output_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub supports_structured_output: bool,
    #[serde(default)]
    pub supports_tools: bool,
    #[serde(default)]
    pub max_context_tokens: Option<i32>,
    #[serde(default)]
    pub max_output_tokens: Option<i32>,
    #[serde(default)]
    pub thinking_enabled: Option<bool>,
    #[serde(default)]
    pub reasoning_efforts: Option<Vec<String>>,
    #[serde(default)]
    pub entry_protocols: Option<Vec<String>>,
    #[serde(default)]
    pub discount_bp: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelAliasRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub provider_id: Option<Uuid>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub input_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub output_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub supports_structured_output: Option<bool>,
    #[serde(default)]
    pub supports_tools: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some_i32")]
    pub max_context_tokens: Option<Option<i32>>,
    #[serde(default, deserialize_with = "deserialize_some_i32")]
    pub max_output_tokens: Option<Option<i32>>,
    #[serde(default)]
    pub thinking_enabled: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some_string_vec")]
    pub reasoning_efforts: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "deserialize_some_string_vec")]
    pub entry_protocols: Option<Option<Vec<String>>>,
    #[serde(default)]
    pub discount_bp: Option<i64>,
}

impl UpdateModelAliasRequest {
    pub fn has_non_discount_fields(&self) -> bool {
        self.name.is_some()
            || self.provider_id.is_some()
            || self.description.is_some()
            || self.status.is_some()
            || self.input_modalities.is_some()
            || self.output_modalities.is_some()
            || self.supports_structured_output.is_some()
            || self.supports_tools.is_some()
            || self.max_context_tokens.is_some()
            || self.max_output_tokens.is_some()
            || self.thinking_enabled.is_some()
            || self.reasoning_efforts.is_some()
            || self.entry_protocols.is_some()
    }

    pub fn has_fields(&self) -> bool {
        self.name.is_some()
            || self.provider_id.is_some()
            || self.description.is_some()
            || self.status.is_some()
            || self.input_modalities.is_some()
            || self.output_modalities.is_some()
            || self.supports_structured_output.is_some()
            || self.supports_tools.is_some()
            || self.max_context_tokens.is_some()
            || self.max_output_tokens.is_some()
            || self.thinking_enabled.is_some()
            || self.reasoning_efforts.is_some()
            || self.entry_protocols.is_some()
            || self.discount_bp.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListModelAliasesQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct ModelAliasListResponse {
    pub items: Vec<ModelAliasSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Deserialize)]
pub struct PortalModelListQuery {
    pub provider_id: Option<Uuid>,
}

#[derive(Serialize)]
pub struct PortalModelListResponse {
    pub items: Vec<PortalModelSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_requests_require_provider_and_reject_owned_by() {
        let provider_id = Uuid::nil();
        let create: CreateModelAliasRequest = serde_json::from_str(&format!(
            r#"{{"name":"gpt-4o","provider_id":"{provider_id}"}}"#
        ))
        .expect("create model alias");
        assert_eq!(create.provider_id, provider_id);

        assert!(serde_json::from_str::<CreateModelAliasRequest>(r#"{"name":"gpt-4o"}"#).is_err());
        assert!(serde_json::from_str::<CreateModelAliasRequest>(&format!(
            r#"{{"name":"gpt-4o","provider_id":"{provider_id}","owned_by":"OpenAI"}}"#
        ))
        .is_err());
        assert!(
            serde_json::from_str::<UpdateModelAliasRequest>(r#"{"owned_by":"OpenAI"}"#).is_err()
        );
    }

    #[test]
    fn update_model_request_distinguishes_missing_null_and_values_for_reasoning_efforts() {
        let missing: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"description":"x"}"#).expect("missing field");
        assert!(missing.has_fields());
        assert!(missing.reasoning_efforts.is_none());

        let explicit_null: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"reasoning_efforts":null}"#).expect("explicit null");
        assert_eq!(explicit_null.reasoning_efforts, Some(None));
        assert!(explicit_null.has_fields());

        let values: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"reasoning_efforts":["low","high"]}"#).expect("values");
        assert_eq!(
            values.reasoning_efforts,
            Some(Some(vec!["low".to_owned(), "high".to_owned()]))
        );

        assert!(
            serde_json::from_str::<UpdateModelAliasRequest>(r#"{"reasoning_efforts":"low"}"#)
                .is_err()
        );
    }

    #[test]
    fn update_model_request_distinguishes_missing_null_and_values_for_entry_protocols() {
        let missing: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"description":"x"}"#).expect("missing field");
        assert!(missing.entry_protocols.is_none());

        let explicit_null: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"entry_protocols":null}"#).expect("explicit null");
        assert_eq!(explicit_null.entry_protocols, Some(None));
        assert!(explicit_null.has_fields());

        let values: UpdateModelAliasRequest =
            serde_json::from_str(r#"{"entry_protocols":["openai_chat"]}"#).expect("values");
        assert_eq!(
            values.entry_protocols,
            Some(Some(vec!["openai_chat".to_owned()]))
        );

        assert!(serde_json::from_str::<UpdateModelAliasRequest>(
            r#"{"entry_protocols":"openai_chat"}"#
        )
        .is_err());
    }
}
