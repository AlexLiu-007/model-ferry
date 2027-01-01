use crate::modules::auth::credential::{
    self, ChallengeResponse, CredentialEnvelope, CredentialKeys, CredentialPurpose,
};
use crate::modules::auth::dto::{LoginResponse, MeResponse, SessionItem, SessionListResponse};
use crate::modules::auth::error::AuthError;
use crate::modules::auth::password::{
    hash_password, password_is_valid, verify_password, DUMMY_PASSWORD_HASH,
};
use crate::modules::auth::password_expiry;
use crate::modules::auth::policy;
use crate::modules::auth::repository::{self, AdminUser, AuditEntry, NewSession};
use crate::modules::auth::token::{admin_role_allowed, TokenIssuer};
use crate::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde::de::DeserializeOwned;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

const MAX_IDENTIFIER_CHARS: usize = 320;
pub const SUPER_ADMIN_ROLE: &str = "super_admin";
pub const INITIAL_ADMIN_DISPLAY_NAME: &str = "超级管理员";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialAdminDecision {
    SkipExisting,
    Create,
}

pub fn initial_admin_decision(users_exist: bool) -> InitialAdminDecision {
    if users_exist {
        InitialAdminDecision::SkipExisting
    } else {
        InitialAdminDecision::Create
    }
}

pub struct AuthenticatedAdmin {
    pub user: AdminUser,
    pub session_id: Uuid,
    pub token_jti: String,
}

impl AuthenticatedAdmin {
    pub fn is_super_admin(&self) -> bool {
        self.user.role == SUPER_ADMIN_ROLE
    }
}

pub struct AuthService {
    pool: PgPool,
    issuer: TokenIssuer,
    credentials: Arc<CredentialKeys>,
}

impl AuthService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            issuer: TokenIssuer::new(
                state.config.jwt_secret.expose().to_owned(),
                state.config.jwt_ttl_seconds,
            ),
            credentials: Arc::clone(&state.credentials),
        }
    }

    pub async fn credential_challenge(
        &self,
        purpose: CredentialPurpose,
    ) -> Result<ChallengeResponse, AuthError> {
        credential::issue_challenge(&self.pool, &self.credentials, purpose)
            .await
            .map_err(AuthError::from)
    }

    pub async fn decrypt_credential<T: DeserializeOwned>(
        &self,
        purpose: CredentialPurpose,
        envelope: &CredentialEnvelope,
    ) -> Result<T, AuthError> {
        credential::decrypt_request(&self.pool, &self.credentials, purpose, envelope)
            .await
            .map_err(AuthError::from)
    }

    pub async fn login(
        &self,
        identifier: String,
        password: String,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<LoginResponse, AuthError> {
        let identifier = identifier.trim().to_owned();
        if identifier.is_empty()
            || identifier.chars().count() > MAX_IDENTIFIER_CHARS
            || !password_is_valid(&password)
        {
            return Err(AuthError::InvalidRequest);
        }

        let user = repository::find_user_by_identifier(&self.pool, &identifier)
            .await
            .map_err(AuthError::internal)?;
        let Some(user) = user else {
            let _ = verify_password_blocking(password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(&identifier, None, "unknown_account", request_id, client_ip)
                .await;
            return Err(AuthError::InvalidCredentials);
        };

        if let Some(_locked_until) = repository::login_locked_until(&self.pool, user.id)
            .await
            .map_err(AuthError::internal)?
        {
            self.audit_login_failure(&identifier, Some(user.id), "locked", request_id, client_ip)
                .await;
            return Err(AuthError::TooManyAttempts);
        }

        let password_valid = verify_password_blocking(password, user.password_hash.clone()).await?;
        if !password_valid {
            let login_policy = policy::login_policy(&self.pool).await;
            repository::record_login_failure(
                &self.pool,
                user.id,
                login_policy.max_failed_login_attempts,
                login_policy.lockout_seconds,
            )
            .await
            .map_err(AuthError::internal)?;
            self.audit_login_failure(
                &identifier,
                Some(user.id),
                "bad_password",
                request_id,
                client_ip,
            )
            .await;
            return Err(AuthError::InvalidCredentials);
        }
        repository::clear_login_failures(&self.pool, user.id)
            .await
            .map_err(AuthError::internal)?;
        if user.status != "active" {
            self.audit_login_failure(
                &identifier,
                Some(user.id),
                "disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(AuthError::AccountDisabled);
        }

        let issued = self
            .issuer
            .issue(user.id, &user.role)
            .map_err(AuthError::internal)?;
        let session = NewSession {
            id: Uuid::new_v4(),
            admin_user_id: user.id,
            token_jti: issued.claims.jti.clone(),
            expires_at: issued.expires_at,
        };
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(user.id),
            action: "login_success",
            target_type: "admin_user",
            target_id: Some(user.id.to_string()),
            detail: json!({ "identifier": identifier }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        repository::create_session_with_audit(&self.pool, &session, &audit)
            .await
            .map_err(AuthError::internal)?;

        let password_expiry = password_expiry::view(
            user.password_expires_at,
            user.password_must_change,
            chrono::Utc::now(),
        );
        if let Some(view) = password_expiry.as_ref() {
            crate::modules::notifications::notify_password_expiry(
                &self.pool, "admin", user.id, view,
            )
            .await;
        }
        Ok(LoginResponse::new(
            issued.token,
            self.issuer.ttl_seconds(),
            &user,
            password_expiry,
        ))
    }

    pub async fn authenticate(&self, token: &str) -> Result<AuthenticatedAdmin, AuthError> {
        let claims = self
            .issuer
            .validate(token)
            .map_err(|_| AuthError::Unauthorized)?;
        if !admin_role_allowed(&claims.role) {
            return Err(AuthError::Unauthorized);
        }
        let subject = Uuid::parse_str(&claims.sub).map_err(|_| AuthError::Unauthorized)?;
        let session = repository::find_active_session(&self.pool, &claims.jti)
            .await
            .map_err(AuthError::internal)?
            .ok_or(AuthError::Unauthorized)?;
        if !admin_role_allowed(&session.role)
            || session.session_admin_user_id != subject
            || session.id != subject
        {
            return Err(AuthError::Unauthorized);
        }
        let session_id = session.session_id;
        Ok(AuthenticatedAdmin {
            user: session.into_user(),
            session_id,
            token_jti: claims.jti,
        })
    }

    pub async fn logout(
        &self,
        admin: &AuthenticatedAdmin,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), AuthError> {
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(admin.user.id),
            action: "logout",
            target_type: "admin_session",
            target_id: Some(admin.session_id.to_string()),
            detail: json!({ "username": admin.user.username }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        let revoked = repository::revoke_session_with_audit(&self.pool, &admin.token_jti, &audit)
            .await
            .map_err(AuthError::internal)?;
        if !revoked {
            return Err(AuthError::Unauthorized);
        }
        Ok(())
    }

    pub async fn list_sessions(
        &self,
        admin: &AuthenticatedAdmin,
    ) -> Result<SessionListResponse, AuthError> {
        let rows = repository::list_active_sessions(&self.pool, admin.user.id)
            .await
            .map_err(AuthError::internal)?;
        Ok(SessionListResponse {
            items: rows
                .into_iter()
                .map(|(id, created_at, expires_at, token_jti)| SessionItem {
                    id,
                    created_at,
                    expires_at,
                    is_current: token_jti.as_deref() == Some(admin.token_jti.as_str()),
                })
                .collect(),
        })
    }

    pub async fn revoke_session(
        &self,
        admin: &AuthenticatedAdmin,
        session_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), AuthError> {
        let revoked = repository::revoke_session_by_id(&self.pool, admin.user.id, session_id)
            .await
            .map_err(AuthError::internal)?;
        if !revoked {
            return Err(AuthError::Unauthorized);
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(admin.user.id),
            action: "session_revoked",
            target_type: "admin_session",
            target_id: Some(session_id.to_string()),
            detail: json!({ "self": session_id == admin.session_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        repository::insert_audit(&self.pool, &audit)
            .await
            .map_err(AuthError::internal)?;
        Ok(())
    }

    pub async fn revoke_other_sessions(
        &self,
        admin: &AuthenticatedAdmin,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<u64, AuthError> {
        let revoked =
            repository::revoke_other_sessions(&self.pool, admin.user.id, &admin.token_jti)
                .await
                .map_err(AuthError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(admin.user.id),
            action: "sessions_revoked",
            target_type: "admin_session",
            target_id: Some(admin.user.id.to_string()),
            detail: json!({ "revoked": revoked }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        repository::insert_audit(&self.pool, &audit)
            .await
            .map_err(AuthError::internal)?;
        Ok(revoked)
    }

    pub fn me(&self, admin: &AuthenticatedAdmin) -> MeResponse {
        let password_expiry = password_expiry::view(
            admin.user.password_expires_at,
            admin.user.password_must_change,
            chrono::Utc::now(),
        );
        MeResponse::new(&admin.user, password_expiry)
    }

    async fn audit_login_failure(
        &self,
        identifier: &str,
        user_id: Option<Uuid>,
        reason: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) {
        let audit = AuditEntry {
            actor_type: "anonymous",
            actor_id: None,
            action: "login_failed",
            target_type: "admin_user",
            target_id: user_id.map(|id| id.to_string()),
            detail: json!({ "identifier": identifier, "reason": reason }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        if let Err(error) = repository::insert_audit(&self.pool, &audit).await {
            tracing::error!(
                error = %mf_obs::redact_credentials(&error.to_string()),
                "failed to persist login failure audit"
            );
        }
    }
}

async fn verify_password_blocking(
    password: String,
    encoded_hash: String,
) -> Result<bool, AuthError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &encoded_hash))
        .await
        .map_err(AuthError::internal)?
        .map_err(AuthError::internal)
}

async fn hash_password_blocking(password: String) -> Result<String, AuthError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(AuthError::internal)?
        .map_err(AuthError::internal)
}

async fn enforce_initial_password_rotation(
    pool: &PgPool,
    config: &Config,
) -> Result<(), AuthError> {
    let initial = config.admin_initial();
    let Some(user) = repository::find_user_by_identifier(pool, &initial.username)
        .await
        .map_err(AuthError::internal)?
    else {
        return Ok(());
    };
    if user.password_must_change {
        return Ok(());
    }
    let still_default = verify_password_blocking(
        initial.password.expose().to_owned(),
        user.password_hash.clone(),
    )
    .await?;
    if still_default {
        repository::set_password_must_change(pool, user.id, true)
            .await
            .map_err(AuthError::internal)?;
        tracing::warn!(
            username = %initial.username,
            "super administrator still uses the initial password; password change is required on next login"
        );
    }
    Ok(())
}

pub async fn initialize_super_admin(db: &DbPools, config: &Config) -> Result<(), AuthError> {
    let pool = db.writer();
    let users_exist = repository::admin_users_exist(pool)
        .await
        .map_err(AuthError::internal)?;
    match initial_admin_decision(users_exist) {
        InitialAdminDecision::SkipExisting => {
            tracing::info!("super admin initialization skipped: admin_users is not empty");
            enforce_initial_password_rotation(pool, config).await?;
            Ok(())
        }
        InitialAdminDecision::Create => {
            let initial = config.admin_initial();
            let password_hash =
                hash_password_blocking(initial.password.expose().to_owned()).await?;
            let created = repository::initialize_super_admin_if_empty(
                pool,
                &initial.username,
                &initial.email,
                INITIAL_ADMIN_DISPLAY_NAME,
                SUPER_ADMIN_ROLE,
                &password_hash,
            )
            .await
            .map_err(AuthError::internal)?;
            if created.is_some() {
                tracing::warn!(
                    username = %initial.username,
                    "initial super administrator created; change the default password promptly"
                );
            } else {
                tracing::info!("super admin initialization skipped: admin_users is not empty");
            }
            Ok(())
        }
    }
}
