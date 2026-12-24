use crate::modules::auth::dto::{LoginRequest, LoginResponse, MeResponse};
use crate::modules::auth::error::AuthError;
use crate::modules::auth::password::{hash_password, verify_password, DUMMY_PASSWORD_HASH};
use crate::modules::auth::repository::{self, AdminUser, AuditEntry, NewSession};
use crate::modules::auth::token::TokenIssuer;
use crate::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const MAX_IDENTIFIER_CHARS: usize = 320;
const MAX_PASSWORD_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedDecision {
    SkipNotConfigured,
    SkipExisting,
    Create,
}

pub fn seed_decision(configured: bool, users_exist: bool) -> SeedDecision {
    if !configured {
        SeedDecision::SkipNotConfigured
    } else if users_exist {
        SeedDecision::SkipExisting
    } else {
        SeedDecision::Create
    }
}

pub struct AuthenticatedAdmin {
    pub user: AdminUser,
    pub session_id: Uuid,
    pub token_jti: String,
}

pub struct AuthService {
    pool: PgPool,
    issuer: TokenIssuer,
}

impl AuthService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            issuer: TokenIssuer::new(
                state.config.jwt_secret.expose().to_owned(),
                state.config.jwt_ttl_seconds,
            ),
        }
    }

    pub async fn login(
        &self,
        request: LoginRequest,
        request_id: &str,
    ) -> Result<LoginResponse, AuthError> {
        let identifier = request.identifier.trim().to_owned();
        if identifier.is_empty()
            || identifier.chars().count() > MAX_IDENTIFIER_CHARS
            || request.password.is_empty()
            || request.password.len() > MAX_PASSWORD_BYTES
        {
            return Err(AuthError::InvalidRequest);
        }

        let user = repository::find_user_by_identifier(&self.pool, &identifier)
            .await
            .map_err(AuthError::internal)?;
        let Some(user) = user else {
            let _ =
                verify_password_blocking(request.password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(&identifier, None, "unknown_account", request_id)
                .await;
            return Err(AuthError::InvalidCredentials);
        };

        let password_valid =
            verify_password_blocking(request.password, user.password_hash.clone()).await?;
        if !password_valid {
            self.audit_login_failure(&identifier, Some(user.id), "bad_password", request_id)
                .await;
            return Err(AuthError::InvalidCredentials);
        }
        if user.status != "active" {
            self.audit_login_failure(&identifier, Some(user.id), "disabled", request_id)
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
        };
        repository::create_session_with_audit(&self.pool, &session, &audit)
            .await
            .map_err(AuthError::internal)?;

        Ok(LoginResponse::new(
            issued.token,
            self.issuer.ttl_seconds(),
            &user,
        ))
    }

    pub async fn authenticate(&self, token: &str) -> Result<AuthenticatedAdmin, AuthError> {
        let claims = self
            .issuer
            .validate(token)
            .map_err(|_| AuthError::Unauthorized)?;
        let subject = Uuid::parse_str(&claims.sub).map_err(|_| AuthError::Unauthorized)?;
        let session = repository::find_active_session(&self.pool, &claims.jti)
            .await
            .map_err(AuthError::internal)?
            .ok_or(AuthError::Unauthorized)?;
        if session.session_admin_user_id != subject || session.id != subject {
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
    ) -> Result<(), AuthError> {
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(admin.user.id),
            action: "logout",
            target_type: "admin_session",
            target_id: Some(admin.session_id.to_string()),
            detail: json!({ "username": admin.user.username }),
            request_id: Some(request_id),
        };
        let revoked = repository::revoke_session_with_audit(&self.pool, &admin.token_jti, &audit)
            .await
            .map_err(AuthError::internal)?;
        if !revoked {
            return Err(AuthError::Unauthorized);
        }
        Ok(())
    }

    pub fn me(&self, admin: &AuthenticatedAdmin) -> MeResponse {
        MeResponse::from(&admin.user)
    }

    async fn audit_login_failure(
        &self,
        identifier: &str,
        user_id: Option<Uuid>,
        reason: &str,
        request_id: &str,
    ) {
        let audit = AuditEntry {
            actor_type: "anonymous",
            actor_id: None,
            action: "login_failed",
            target_type: "admin_user",
            target_id: user_id.map(|id| id.to_string()),
            detail: json!({ "identifier": identifier, "reason": reason }),
            request_id: Some(request_id),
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

pub async fn seed_admin_if_needed(db: &DbPools, config: &Config) -> Result<(), AuthError> {
    let pool = db.writer();
    let seed = config.admin_seed();
    let configured = seed.is_some();
    let users_exist = if configured {
        repository::admin_users_exist(pool)
            .await
            .map_err(AuthError::internal)?
    } else {
        false
    };
    match seed_decision(configured, users_exist) {
        SeedDecision::SkipNotConfigured => {
            tracing::info!("admin seed skipped: ADMIN_SEED_* is not configured");
            Ok(())
        }
        SeedDecision::SkipExisting => {
            tracing::info!("admin seed skipped: admin_users already contains a user");
            Ok(())
        }
        SeedDecision::Create => {
            let seed = seed.ok_or_else(|| {
                AuthError::internal(std::io::Error::other("missing admin seed configuration"))
            })?;
            let password_hash = hash_password_blocking(seed.password.expose().to_owned()).await?;
            let created = repository::seed_admin_if_empty(
                pool,
                &seed.username,
                &seed.email,
                &seed.username,
                &password_hash,
            )
            .await
            .map_err(AuthError::internal)?;
            if created.is_some() {
                tracing::info!(username = %seed.username, "admin seed created");
            } else {
                tracing::info!("admin seed skipped: admin_users already contains a user");
            }
            Ok(())
        }
    }
}
