use crate::modules::auth::credential::CredentialEnvelope;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterTenantRequest {
    pub name: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    pub email: String,
    pub display_name: String,
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterMemberRequest {
    pub token: String,
    pub email: String,
    pub display_name: String,
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
pub struct RegistrationInfoQuery {
    pub token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortalLoginRequest {
    pub email: String,
    pub credential: CredentialEnvelope,
}

#[derive(Serialize)]
pub struct RegisterResponse {
    pub tenant_id: Uuid,
    pub user_id: Uuid,
}

#[derive(Serialize)]
pub struct RegistrationInfoResponse {
    #[serde(rename = "type")]
    pub invitation_type: &'static str,
    pub tenant_name: String,
    pub email: String,
    pub expires_at: DateTime<Utc>,
    pub registration_enabled: bool,
}

#[derive(Serialize)]
pub struct PortalLoginUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub tenant_id: Uuid,
    pub tenant_name: String,
}

#[derive(Serialize)]
pub struct PortalLoginResponse {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub user: PortalLoginUser,
}

#[derive(Serialize)]
pub struct PortalMeUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub tenant_id: Uuid,
}

#[derive(Serialize)]
pub struct PortalMeTenant {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub status: String,
}

#[derive(Serialize)]
pub struct PortalMeResponse {
    pub user: PortalMeUser,
    pub tenant: PortalMeTenant,
}

pub struct AuthenticatedPortalUser {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub user_status: String,
    pub tenant_name: String,
    pub tenant_slug: String,
    pub tenant_status: String,
    pub session_id: Uuid,
    pub token_jti: String,
}
