use crate::modules::auth::credential::CredentialEnvelope;
use crate::modules::auth::password_expiry::PasswordExpiryView;
use crate::modules::auth::repository::AdminUser;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub identifier: String,
    pub credential: CredentialEnvelope,
}

#[derive(Deserialize)]
pub struct CredentialChallengeQuery {
    pub purpose: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
    pub user: LoginUser,
}

#[derive(Serialize)]
pub struct LoginUser {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub permissions: Vec<&'static str>,
    pub password_expiry: Option<PasswordExpiryView>,
}

#[derive(Serialize)]
pub struct SessionItem {
    pub id: Uuid,
    pub created_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub is_current: bool,
}

#[derive(Serialize)]
pub struct SessionListResponse {
    pub items: Vec<SessionItem>,
}

#[derive(Serialize)]
pub struct MeResponse {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub permissions: Vec<&'static str>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub password_expiry: Option<PasswordExpiryView>,
}

impl LoginResponse {
    pub fn new(
        access_token: String,
        expires_in: u64,
        user: &AdminUser,
        password_expiry: Option<PasswordExpiryView>,
    ) -> Self {
        Self {
            access_token,
            token_type: "Bearer",
            expires_in,
            user: LoginUser {
                id: user.id,
                username: user.username.clone(),
                email: user.email.clone(),
                display_name: user.display_name.clone(),
                role: user.role.clone(),
                permissions: crate::modules::auth::permissions::permission_names_for_role(
                    &user.role,
                ),
                password_expiry,
            },
        }
    }
}

impl MeResponse {
    pub fn new(user: &AdminUser, password_expiry: Option<PasswordExpiryView>) -> Self {
        Self {
            id: user.id,
            username: user.username.clone(),
            email: user.email.clone(),
            display_name: user.display_name.clone(),
            role: user.role.clone(),
            permissions: crate::modules::auth::permissions::permission_names_for_role(&user.role),
            status: user.status.clone(),
            created_at: user.created_at,
            password_expiry,
        }
    }
}
