use crate::modules::virtual_keys::repository::KeySummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

fn deserialize_optional_field<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateKeyRequest {
    pub name: String,
    #[serde(default)]
    pub assigned_user_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateKeyRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub assigned_user_id: Option<Option<Uuid>>,
}

impl UpdateKeyRequest {
    pub fn has_fields(&self) -> bool {
        self.name.is_some() || self.status.is_some() || self.assigned_user_id.is_some()
    }
}

#[derive(Deserialize)]
pub struct ListKeysQuery {
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Deserialize)]
pub struct AdminListKeysQuery {
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminUpdateKeyRequest {
    pub status: String,
}

#[derive(Serialize)]
pub struct KeyCreatedResponse {
    pub id: Uuid,
    pub name: String,
    pub key: String,
    pub key_prefix: String,
    pub status: String,
    pub tenant_id: Uuid,
    pub created_by: Uuid,
    pub assigned_user_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct KeyDetailResponse {
    pub key: KeySummary,
}

#[derive(Serialize)]
pub struct KeyListResponse {
    pub items: Vec<KeySummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_request_distinguishes_absent_and_null_assignment() {
        let absent: UpdateKeyRequest =
            serde_json::from_str(r#"{"status":"disabled"}"#).expect("absent assignment");
        assert_eq!(absent.assigned_user_id, None);
        assert!(absent.has_fields());
        assert!(absent.status.is_some());

        let cleared: UpdateKeyRequest =
            serde_json::from_str(r#"{"assigned_user_id":null}"#).expect("null assignment");
        assert_eq!(cleared.assigned_user_id, Some(None));

        let target = Uuid::new_v4();
        let assigned: UpdateKeyRequest =
            serde_json::from_str(&format!(r#"{{"assigned_user_id":"{target}"}}"#))
                .expect("assigned user");
        assert_eq!(assigned.assigned_user_id, Some(Some(target)));

        assert!(!serde_json::from_str::<UpdateKeyRequest>("{}")
            .expect("empty object")
            .has_fields());
        assert!(serde_json::from_str::<UpdateKeyRequest>(r#"{"unknown":1}"#).is_err());
    }
}
