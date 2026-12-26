use crate::modules::model_versions::repository::ModelVersionSummary;
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

/// 将显式 `null` 反序列化为 `Some(None)`，字段缺省保持 `None`
/// （用于区分「未传 copy_from_version_id = 默认复制 active」与「显式 null = 不复制」）。
fn deserialize_some_uuid<'de, D>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Uuid>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateModelVersionRequest {
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some_uuid")]
    pub copy_from_version_id: Option<Option<Uuid>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModelVersionRequest {
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

impl UpdateModelVersionRequest {
    pub fn has_fields(&self) -> bool {
        self.version.is_some() || self.description.is_some()
    }
}

#[derive(Serialize)]
pub struct ModelVersionListResponse {
    pub items: Vec<ModelVersionSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_from_version_id_distinguishes_omitted_null_and_value() {
        let id = Uuid::nil();
        let omitted: CreateModelVersionRequest =
            serde_json::from_str(r#"{"version":"v2"}"#).expect("omitted");
        assert_eq!(omitted.copy_from_version_id, None);

        let explicit_null: CreateModelVersionRequest =
            serde_json::from_str(r#"{"version":"v2","copy_from_version_id":null}"#)
                .expect("explicit null");
        assert_eq!(explicit_null.copy_from_version_id, Some(None));

        let explicit_id: CreateModelVersionRequest = serde_json::from_str(&format!(
            r#"{{"version":"v2","copy_from_version_id":"{id}"}}"#
        ))
        .expect("explicit id");
        assert_eq!(explicit_id.copy_from_version_id, Some(Some(id)));

        assert!(serde_json::from_str::<CreateModelVersionRequest>(
            r#"{"version":"v2","copy":false}"#
        )
        .is_err());
    }
}
