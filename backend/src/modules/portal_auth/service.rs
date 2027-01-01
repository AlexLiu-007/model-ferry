use crate::modules::auth::credential::{
    self, ChallengeResponse, CredentialEnvelope, CredentialKeys, CredentialPurpose, PasswordPayload,
};
use crate::modules::auth::dto::{SessionItem, SessionListResponse};
use crate::modules::auth::password::{
    hash_password, password_is_valid, verify_password, DUMMY_PASSWORD_HASH,
};
use crate::modules::auth::password_expiry;
use crate::modules::auth::policy;
use crate::modules::auth::repository::{insert_audit, insert_audit_on, AuditEntry};
use crate::modules::auth::token::{self, TokenIssuer};
use crate::modules::common::is_unique_violation;
use crate::modules::email_verification::code::{code_format_is_valid, VerifyOutcome};
use crate::modules::email_verification::dto::EmailCodePurpose;
use crate::modules::email_verification::repository as email_code_repository;
use crate::modules::portal_auth::dto::{
    AuthenticatedPortalUser, PortalLoginResponse, PortalLoginUser, PortalMeResponse,
    PortalMeTenant, PortalMeUser, PortalPublicConfigResponse, RegisterMemberRequest,
    RegisterResponse, RegisterTenantRequest, RegistrationInfoResponse,
    UpdatePortalTenantProfileRequest,
};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::repository::{self, NewPortalSession, PortalLoginRecord};
use crate::modules::portal_auth::validation;
use crate::modules::settings::{
    dto as settings_dto, repository as settings_repository, service as settings_service,
};
use crate::modules::tenant_invites::{
    repository as invite_repository, validation as invite_validation,
};
use crate::modules::tenants::validation as tenant_validation;
use crate::modules::tenants::{repository as tenant_repository, service as tenant_service};
use crate::modules::users::{repository as user_repository, validation as user_validation};
use crate::state::AppState;
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub const ROLE_OWNER: &str = "owner";
pub const ROLE_MEMBER: &str = "member";
pub const REGISTERED_VIA_PORTAL_SIGNUP: &str = "portal_signup";
pub const REGISTERED_VIA_MEMBER_INVITE: &str = "member_invite";
pub const DEFAULT_TENANT_NAME: &str = "未命名租户";

pub struct PortalAuthService {
    pool: PgPool,
    issuer: TokenIssuer,
    credentials: Arc<CredentialKeys>,
}

impl PortalAuthService {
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

    /// 注册开关固定读 primary（读己之写）；行缺失回退默认 true。
    async fn registration_enabled(&self) -> Result<bool, PortalError> {
        settings_service::get_bool(
            &self.pool,
            settings_dto::KEY_PORTAL_REGISTRATION_ENABLED,
            true,
        )
        .await
        .map_err(PortalError::internal)
    }

    /// 门户公共配置（无鉴权）：平台名称、注册/邀请开关与充值收款信息；行缺失或类型非法回退默认值。
    pub async fn public_config(&self) -> Result<PortalPublicConfigResponse, PortalError> {
        let rows = settings_repository::list_from_pool(&self.pool)
            .await
            .map_err(PortalError::internal)?;
        let bool_value = |key: &str, default: bool| {
            rows.iter()
                .find(|row| row.key == key)
                .and_then(|row| row.value.as_bool())
                .unwrap_or(default)
        };
        let text_value = |key: &str| {
            rows.iter()
                .find(|row| row.key == key)
                .and_then(|row| row.value.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let platform_name = {
            let stored = text_value(settings_dto::KEY_PLATFORM_NAME);
            if stored.trim().is_empty() {
                settings_dto::DEFAULT_PLATFORM_NAME.to_owned()
            } else {
                stored
            }
        };
        Ok(PortalPublicConfigResponse {
            platform_name,
            registration_enabled: bool_value(settings_dto::KEY_PORTAL_REGISTRATION_ENABLED, true),
            invite_enabled: bool_value(settings_dto::KEY_PORTAL_INVITE_ENABLED, true),
            recharge_account_name: text_value(settings_dto::KEY_RECHARGE_ACCOUNT_NAME),
            recharge_bank_name: text_value(settings_dto::KEY_RECHARGE_BANK_NAME),
            recharge_account_number: text_value(settings_dto::KEY_RECHARGE_ACCOUNT_NUMBER),
            recharge_instructions: text_value(settings_dto::KEY_RECHARGE_INSTRUCTIONS),
        })
    }

    async fn ensure_registration_enabled(&self) -> Result<(), PortalError> {
        if self.registration_enabled().await? {
            Ok(())
        } else {
            Err(PortalError::RegistrationDisabled)
        }
    }

    pub async fn credential_challenge(
        &self,
        purpose: CredentialPurpose,
    ) -> Result<ChallengeResponse, PortalError> {
        credential::issue_challenge(&self.pool, &self.credentials, purpose)
            .await
            .map_err(PortalError::from)
    }

    pub async fn decrypt_credential<T: DeserializeOwned>(
        &self,
        purpose: CredentialPurpose,
        envelope: &CredentialEnvelope,
    ) -> Result<T, PortalError> {
        credential::decrypt_request(&self.pool, &self.credentials, purpose, envelope)
            .await
            .map_err(PortalError::from)
    }

    pub async fn register_tenant(
        &self,
        request: RegisterTenantRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RegisterResponse, PortalError> {
        self.ensure_registration_enabled().await?;
        let provided_name = request
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != DEFAULT_TENANT_NAME);
        let name = provided_name.unwrap_or(DEFAULT_TENANT_NAME);
        let slug_input = request
            .slug
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let contact_email = request
            .contact_email
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let contact_phone = request
            .contact_phone
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if !validation::tenant_registration_fields_valid(
            name,
            slug_input,
            contact_email,
            contact_phone,
            &request.email,
            &request.display_name,
        ) {
            return Err(PortalError::InvalidRequest);
        }
        if !code_format_is_valid(&request.email_code) {
            return Err(PortalError::InvalidVerificationCode);
        }
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::TenantRegister, &request.credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(payload.password).await?;

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        if user_repository::email_exists(&mut transaction, &request.email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let slug = match slug_input {
            Some(slug) => {
                if tenant_repository::slug_exists_for_other_tenant(&mut transaction, None, slug)
                    .await
                    .map_err(PortalError::internal)?
                {
                    return Err(PortalError::Conflict);
                }
                slug.to_owned()
            }
            None => {
                let mut chosen = None;
                for candidate in validation::auto_slug_candidates() {
                    if !tenant_repository::slug_exists_for_other_tenant(
                        &mut transaction,
                        None,
                        &candidate,
                    )
                    .await
                    .map_err(PortalError::internal)?
                    {
                        chosen = Some(candidate);
                        break;
                    }
                }
                chosen.ok_or(PortalError::Conflict)?
            }
        };
        let verified = email_code_repository::verify_code(
            &mut transaction,
            EmailCodePurpose::TenantRegister.as_str(),
            &request.email,
            None,
            &request.email_code,
        )
        .await
        .map_err(PortalError::internal)?;
        if verified != VerifyOutcome::Matched {
            transaction.commit().await.map_err(PortalError::internal)?;
            return Err(PortalError::InvalidVerificationCode);
        }
        let tenant_name = provided_name.unwrap_or(slug.as_str());
        let tenant = tenant_service::insert_tenant_with_wallet(
            &mut transaction,
            tenant_name,
            &slug,
            contact_email,
            contact_phone,
            "",
        )
        .await
        .map_err(PortalError::from)?;
        let user_id = match user_repository::insert_portal_user(
            &mut transaction,
            tenant.id,
            &request.email,
            &request.display_name,
            &password_hash,
            ROLE_OWNER,
            REGISTERED_VIA_PORTAL_SIGNUP,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(PortalError::Conflict),
            Err(error) => return Err(PortalError::internal(error)),
        };
        let tenant_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "tenant_registered",
            target_type: "tenant",
            target_id: Some(tenant.id.to_string()),
            detail: json!({ "name": &tenant.name, "slug": &tenant.slug }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &tenant_audit)
            .await
            .map_err(PortalError::internal)?;
        let user_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "portal_user_registered",
            target_type: "user",
            target_id: Some(user_id.to_string()),
            detail: json!({
                "email": &request.email,
                "role": ROLE_OWNER,
                "tenant_id": tenant.id,
                "registered_via": REGISTERED_VIA_PORTAL_SIGNUP,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &user_audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(RegisterResponse {
            tenant_id: tenant.id,
            user_id,
        })
    }

    pub async fn registration_info(
        &self,
        token: &str,
    ) -> Result<RegistrationInfoResponse, PortalError> {
        let registration_enabled = self.registration_enabled().await?;
        let token_hash =
            invite_validation::hash_invite_token(token).ok_or(PortalError::InvalidRequest)?;
        let invite = invite_repository::find_by_token_hash(&self.pool, &token_hash)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::InvalidRequest)?;
        if !invite_validation::invite_usable(&invite.status, invite.expires_at, Utc::now()) {
            return Err(PortalError::InvalidRequest);
        }
        if invite.tenant_status != "active" {
            return Err(PortalError::Forbidden);
        }
        Ok(RegistrationInfoResponse {
            invitation_type: "member_invite",
            tenant_name: invite.tenant_name,
            email: invite.email,
            expires_at: invite.expires_at,
            registration_enabled,
        })
    }

    pub async fn register_member(
        &self,
        request: RegisterMemberRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RegisterResponse, PortalError> {
        self.ensure_registration_enabled().await?;
        if !validation::member_registration_fields_valid(&request.email, &request.display_name) {
            return Err(PortalError::InvalidRequest);
        }
        if !code_format_is_valid(&request.email_code) {
            return Err(PortalError::InvalidVerificationCode);
        }
        let token_hash = invite_validation::hash_invite_token(&request.token)
            .ok_or(PortalError::InvalidRequest)?;
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::MemberRegister, &request.credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(payload.password).await?;

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let invite = invite_repository::lock_by_token_hash(&mut transaction, &token_hash)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::InvalidRequest)?;
        if !invite_validation::invite_usable(&invite.status, invite.expires_at, Utc::now())
            || !invite_validation::invite_email_matches(&invite.email, &request.email)
        {
            return Err(PortalError::InvalidRequest);
        }
        if invite.tenant_status != "active" {
            return Err(PortalError::Forbidden);
        }
        if user_repository::email_exists(&mut transaction, &request.email)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let verified = email_code_repository::verify_code(
            &mut transaction,
            EmailCodePurpose::MemberRegister.as_str(),
            &request.email,
            Some(invite.id),
            &request.email_code,
        )
        .await
        .map_err(PortalError::internal)?;
        if verified != VerifyOutcome::Matched {
            transaction.commit().await.map_err(PortalError::internal)?;
            return Err(PortalError::InvalidVerificationCode);
        }
        let user_id = match user_repository::insert_portal_user(
            &mut transaction,
            invite.tenant_id,
            &request.email,
            &request.display_name,
            &password_hash,
            ROLE_MEMBER,
            REGISTERED_VIA_MEMBER_INVITE,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(PortalError::Conflict),
            Err(error) => return Err(PortalError::internal(error)),
        };
        if !invite_repository::accept_invite(&mut transaction, invite.id, user_id)
            .await
            .map_err(PortalError::internal)?
        {
            return Err(PortalError::InvalidRequest);
        }
        let user_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "portal_user_registered",
            target_type: "user",
            target_id: Some(user_id.to_string()),
            detail: json!({
                "email": &request.email,
                "role": ROLE_MEMBER,
                "tenant_id": invite.tenant_id,
                "registered_via": REGISTERED_VIA_MEMBER_INVITE,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &user_audit)
            .await
            .map_err(PortalError::internal)?;
        let invite_audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user_id),
            action: "member_invite_accepted",
            target_type: "member_invite",
            target_id: Some(invite.id.to_string()),
            detail: json!({ "email": &request.email, "tenant_id": invite.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &invite_audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(RegisterResponse {
            tenant_id: invite.tenant_id,
            user_id,
        })
    }

    pub async fn login(
        &self,
        email: &str,
        credential: &CredentialEnvelope,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<PortalLoginResponse, PortalError> {
        let email = email.trim();
        if !user_validation::email_is_valid(email) {
            return Err(PortalError::InvalidRequest);
        }
        let payload: PasswordPayload = self
            .decrypt_credential(CredentialPurpose::PortalLogin, credential)
            .await?;
        if !password_is_valid(&payload.password) {
            return Err(PortalError::InvalidRequest);
        }
        let record = repository::find_user_by_email(&self.pool, email)
            .await
            .map_err(PortalError::internal)?;
        let Some(record) = record else {
            let _ =
                verify_password_blocking(payload.password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(email, None, None, "unknown_account", request_id, client_ip)
                .await;
            return Err(PortalError::InvalidCredentials);
        };
        if let Some(_locked_until) = repository::login_locked_until(&self.pool, record.id)
            .await
            .map_err(PortalError::internal)?
        {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "locked",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::TooManyRequests);
        }
        let Some(password_hash) = record.password_hash.clone() else {
            let _ =
                verify_password_blocking(payload.password, DUMMY_PASSWORD_HASH.to_owned()).await;
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "no_password",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::InvalidCredentials);
        };
        if !verify_password_blocking(payload.password, password_hash).await? {
            let login_policy = policy::login_policy(&self.pool).await;
            repository::record_login_failure(
                &self.pool,
                record.id,
                login_policy.max_failed_login_attempts,
                login_policy.lockout_seconds,
            )
            .await
            .map_err(PortalError::internal)?;
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "bad_password",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::InvalidCredentials);
        }
        repository::clear_login_failures(&self.pool, record.id)
            .await
            .map_err(PortalError::internal)?;
        if record.removed_at.is_some() {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "removed",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::AccountDisabled);
        }
        if record.status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::AccountDisabled);
        }
        if record.tenant_status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "tenant_disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::Forbidden);
        }

        self.issue_login_session(record, "password", request_id, client_ip)
            .await
    }

    pub async fn login_with_email_code(
        &self,
        email: &str,
        email_code: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<PortalLoginResponse, PortalError> {
        let email = email.trim();
        if !user_validation::email_is_valid(email) {
            return Err(PortalError::InvalidRequest);
        }
        if !code_format_is_valid(email_code) {
            self.audit_login_failure(email, None, None, "bad_email_code", request_id, client_ip)
                .await;
            return Err(PortalError::InvalidVerificationCode);
        }
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let verified = email_code_repository::verify_code(
            &mut transaction,
            EmailCodePurpose::PortalLogin.as_str(),
            email,
            None,
            email_code,
        )
        .await
        .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        if verified != VerifyOutcome::Matched {
            self.audit_login_failure(email, None, None, "bad_email_code", request_id, client_ip)
                .await;
            return Err(PortalError::InvalidVerificationCode);
        }
        let record = repository::find_user_by_email(&self.pool, email)
            .await
            .map_err(PortalError::internal)?
            .ok_or_else(|| PortalError::InvalidCredentials)?;
        if record.removed_at.is_some() {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "removed",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::AccountDisabled);
        }
        if record.status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::AccountDisabled);
        }
        if record.tenant_status != "active" {
            self.audit_login_failure(
                email,
                Some(record.id),
                Some(record.tenant_id),
                "tenant_disabled",
                request_id,
                client_ip,
            )
            .await;
            return Err(PortalError::Forbidden);
        }
        self.issue_login_session(record, "email_code", request_id, client_ip)
            .await
    }

    async fn issue_login_session(
        &self,
        record: PortalLoginRecord,
        login_method: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<PortalLoginResponse, PortalError> {
        let password_expiry = password_expiry::view(
            record.password_expires_at,
            record.password_must_change,
            Utc::now(),
        );
        if let Some(view) = password_expiry.as_ref() {
            crate::modules::notifications::notify_password_expiry(
                &self.pool, "portal", record.id, view,
            )
            .await;
        }
        crate::modules::notifications::notify_low_balance(&self.pool, record.id, record.tenant_id)
            .await;
        crate::modules::notifications::notify_key_quota(&self.pool, record.id, record.tenant_id)
            .await;
        let issued = self
            .issuer
            .issue(record.id, &record.role)
            .map_err(PortalError::internal)?;
        let session_id = Uuid::new_v4();
        let session = NewPortalSession {
            id: session_id,
            user_id: record.id,
            token_jti: issued.claims.jti.clone(),
            expires_at: issued.expires_at,
        };
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(record.id),
            action: "portal_login_success",
            target_type: "portal_session",
            target_id: Some(session_id.to_string()),
            detail: json!({
                "email": &record.email,
                "tenant_id": record.tenant_id,
                "role": &record.role,
                "login_method": login_method,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        repository::create_session_with_audit(&self.pool, &session, &audit)
            .await
            .map_err(PortalError::internal)?;
        let permissions = crate::modules::portal_permissions::for_role(&record.role);
        Ok(PortalLoginResponse {
            token: issued.token,
            expires_at: issued.expires_at,
            user: PortalLoginUser {
                id: record.id,
                email: record.email,
                display_name: record.display_name,
                role: record.role,
                tenant_id: record.tenant_id,
                tenant_name: record.tenant_name,
                password_expiry,
                permissions,
            },
        })
    }

    pub async fn authenticate(&self, token: &str) -> Result<AuthenticatedPortalUser, PortalError> {
        let user = self.authenticate_session(token).await?;
        if let Some(error) = session_status_error(&user.user_status, &user.tenant_status) {
            return Err(error);
        }
        Ok(user)
    }

    pub async fn authenticate_session(
        &self,
        token: &str,
    ) -> Result<AuthenticatedPortalUser, PortalError> {
        let claims = self
            .issuer
            .validate(token)
            .map_err(|_| PortalError::Unauthorized)?;
        if !token::portal_role_allowed(&claims.role) {
            return Err(PortalError::Unauthorized);
        }
        let subject = Uuid::parse_str(&claims.sub).map_err(|_| PortalError::Unauthorized)?;
        let session = repository::find_session(&self.pool, &claims.jti, subject)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::Unauthorized)?;
        if session.removed_at.is_some() {
            return Err(PortalError::AccountDisabled);
        }
        if !token::portal_role_allowed(&session.role) {
            return Err(PortalError::Unauthorized);
        }
        Ok(AuthenticatedPortalUser {
            user_id: session.user_id,
            tenant_id: session.tenant_id,
            email: session.email,
            display_name: session.display_name,
            role: session.role,
            user_status: session.user_status,
            tenant_name: session.tenant_name,
            tenant_slug: session.tenant_slug,
            tenant_status: session.tenant_status,
            tenant_contact_email: session.tenant_contact_email,
            tenant_contact_phone: session.tenant_contact_phone,
            tenant_rpm_limit: session.tenant_rpm_limit,
            tenant_tpm_limit: session.tenant_tpm_limit,
            password_expires_at: session.password_expires_at,
            password_must_change: session.password_must_change,
            session_id: session.session_id,
            token_jti: session.token_jti,
        })
    }

    pub fn me(&self, user: &AuthenticatedPortalUser) -> PortalMeResponse {
        let password_expiry = password_expiry::view(
            user.password_expires_at,
            user.password_must_change,
            Utc::now(),
        );
        PortalMeResponse {
            user: PortalMeUser {
                id: user.user_id,
                email: user.email.clone(),
                display_name: user.display_name.clone(),
                role: user.role.clone(),
                tenant_id: user.tenant_id,
                password_expiry,
                permissions: crate::modules::portal_permissions::for_role(&user.role),
            },
            tenant: PortalMeTenant {
                id: user.tenant_id,
                name: user.tenant_name.clone(),
                slug: user.tenant_slug.clone(),
                status: user.tenant_status.clone(),
                contact_email: user.tenant_contact_email.clone(),
                contact_phone: user.tenant_contact_phone.clone(),
                rpm_limit: user.tenant_rpm_limit,
                tpm_limit: user.tenant_tpm_limit,
            },
        }
    }

    pub async fn update_tenant_profile(
        &self,
        user: &AuthenticatedPortalUser,
        request: UpdatePortalTenantProfileRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<PortalMeTenant, PortalError> {
        if user.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        let name = request.name.trim();
        let slug = request.slug.trim();
        let contact_email = normalize_optional(request.contact_email);
        let contact_phone = normalize_optional(request.contact_phone);
        if !tenant_validation::name_is_valid(name)
            || !tenant_validation::slug_is_valid(slug)
            || !tenant_validation::contact_email_is_valid(contact_email.as_deref())
            || !tenant_validation::contact_phone_is_valid(contact_phone.as_deref())
        {
            return Err(PortalError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let current = repository::find_tenant_profile_for_update(&mut transaction, user.tenant_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if tenant_repository::slug_exists_for_other_tenant(
            &mut transaction,
            Some(user.tenant_id),
            slug,
        )
        .await
        .map_err(PortalError::internal)?
        {
            return Err(PortalError::Conflict);
        }
        let updated = match repository::update_tenant_profile(
            &mut transaction,
            user.tenant_id,
            name,
            slug,
            contact_email.as_deref(),
            contact_phone.as_deref(),
        )
        .await
        {
            Ok(updated) => updated,
            Err(error) if is_unique_violation(&error) => return Err(PortalError::Conflict),
            Err(error) => return Err(PortalError::internal(error)),
        };
        let mut changed = Vec::new();
        if current.name != updated.name {
            changed.push("name");
        }
        if current.slug != updated.slug {
            changed.push("slug");
        }
        if current.contact_email != updated.contact_email {
            changed.push("contact_email");
        }
        if current.contact_phone != updated.contact_phone {
            changed.push("contact_phone");
        }
        if !changed.is_empty() {
            let audit = AuditEntry {
                actor_type: "portal_user",
                actor_id: Some(user.user_id),
                action: "tenant_profile_updated",
                target_type: "tenant",
                target_id: Some(user.tenant_id.to_string()),
                detail: json!({ "changed": changed }),
                request_id: Some(request_id),
                ip_address: client_ip,
            };
            insert_audit_on(&mut transaction, &audit)
                .await
                .map_err(PortalError::internal)?;
        }
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(PortalMeTenant {
            id: updated.id,
            name: updated.name,
            slug: updated.slug,
            status: updated.status,
            contact_email: updated.contact_email,
            contact_phone: updated.contact_phone,
            rpm_limit: user.tenant_rpm_limit,
            tpm_limit: user.tenant_tpm_limit,
        })
    }

    pub async fn change_password(
        &self,
        user: &AuthenticatedPortalUser,
        current_password: String,
        new_password: String,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        if current_password.is_empty()
            || new_password == current_password
            || new_password.chars().count() < 8
            || !password_is_valid(&new_password)
        {
            return Err(PortalError::InvalidRequest);
        }
        let Some(password_hash) = repository::find_user_password_hash(&self.pool, user.user_id)
            .await
            .map_err(PortalError::internal)?
        else {
            return Err(PortalError::InvalidRequest);
        };
        if !verify_password_blocking(current_password, password_hash).await? {
            return Err(PortalError::InvalidRequest);
        }
        let password_policy = policy::load(&self.pool)
            .await
            .map_err(PortalError::internal)?;
        if policy::password_reused(
            &self.pool,
            "portal",
            user.user_id,
            new_password.clone(),
            password_policy.password_history_count,
        )
        .await
        .map_err(PortalError::internal)?
        {
            return Err(PortalError::PasswordReused);
        }
        let password_hash = hash_password_blocking(new_password).await?;
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user.user_id),
            action: "portal_password_changed",
            target_type: "portal_user",
            target_id: Some(user.user_id.to_string()),
            detail: json!({
                "email": &user.email,
                "tenant_id": user.tenant_id,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        let updated = repository::update_password_with_audit(
            &self.pool,
            user.user_id,
            &password_hash,
            &audit,
        )
        .await
        .map_err(PortalError::internal)?;
        if !updated {
            return Err(PortalError::NotFound);
        }
        Ok(())
    }

    pub async fn list_sessions(
        &self,
        user: &AuthenticatedPortalUser,
    ) -> Result<SessionListResponse, PortalError> {
        let rows = repository::list_active_sessions(&self.pool, user.user_id)
            .await
            .map_err(PortalError::internal)?;
        Ok(SessionListResponse {
            items: rows
                .into_iter()
                .map(|(id, created_at, expires_at, token_jti)| SessionItem {
                    id,
                    created_at,
                    expires_at,
                    is_current: token_jti.as_deref() == Some(user.token_jti.as_str()),
                })
                .collect(),
        })
    }

    pub async fn revoke_session(
        &self,
        user: &AuthenticatedPortalUser,
        session_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        let revoked = repository::revoke_session_by_id(&self.pool, user.user_id, session_id)
            .await
            .map_err(PortalError::internal)?;
        if !revoked {
            return Err(PortalError::NotFound);
        }
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user.user_id),
            action: "portal_session_revoked",
            target_type: "portal_session",
            target_id: Some(session_id.to_string()),
            detail: json!({ "self": session_id == user.session_id, "tenant_id": user.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit(&self.pool, &audit)
            .await
            .map_err(PortalError::internal)?;
        Ok(())
    }

    pub async fn revoke_other_sessions(
        &self,
        user: &AuthenticatedPortalUser,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<u64, PortalError> {
        let revoked = repository::revoke_other_sessions(&self.pool, user.user_id, &user.token_jti)
            .await
            .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user.user_id),
            action: "portal_sessions_revoked",
            target_type: "portal_session",
            target_id: Some(user.user_id.to_string()),
            detail: json!({ "revoked": revoked, "tenant_id": user.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit(&self.pool, &audit)
            .await
            .map_err(PortalError::internal)?;
        Ok(revoked)
    }

    pub async fn logout(
        &self,
        user: &AuthenticatedPortalUser,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        let audit = AuditEntry {
            actor_type: "portal_user",
            actor_id: Some(user.user_id),
            action: "portal_logout",
            target_type: "portal_session",
            target_id: Some(user.session_id.to_string()),
            detail: json!({ "email": &user.email, "tenant_id": user.tenant_id }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        let revoked = repository::revoke_session_with_audit(&self.pool, &user.token_jti, &audit)
            .await
            .map_err(PortalError::internal)?;
        if !revoked {
            return Err(PortalError::Unauthorized);
        }
        Ok(())
    }

    async fn audit_login_failure(
        &self,
        email: &str,
        user_id: Option<Uuid>,
        tenant_id: Option<Uuid>,
        reason: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) {
        let audit = AuditEntry {
            actor_type: "anonymous",
            actor_id: None,
            action: "portal_login_failed",
            target_type: "user",
            target_id: user_id.map(|id| id.to_string()),
            detail: json!({ "email": email, "tenant_id": tenant_id, "reason": reason }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        if let Err(error) = insert_audit(&self.pool, &audit).await {
            tracing::error!(
                error = %mf_obs::redact_credentials(&error.to_string()),
                "failed to persist portal login failure audit"
            );
        }
    }
}

pub fn session_status_error(user_status: &str, tenant_status: &str) -> Option<PortalError> {
    if user_status != "active" {
        return Some(PortalError::AccountDisabled);
    }
    if tenant_status != "active" {
        return Some(PortalError::Forbidden);
    }
    None
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

async fn hash_password_blocking(password: String) -> Result<String, PortalError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(PortalError::internal)?
        .map_err(PortalError::internal)
}

async fn verify_password_blocking(
    password: String,
    encoded_hash: String,
) -> Result<bool, PortalError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &encoded_hash))
        .await
        .map_err(PortalError::internal)?
        .map_err(PortalError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_status_maps_disabled_entities_to_403() {
        assert!(session_status_error("active", "active").is_none());
        assert!(matches!(
            session_status_error("disabled", "active"),
            Some(PortalError::AccountDisabled)
        ));
        assert!(matches!(
            session_status_error("disabled", "disabled"),
            Some(PortalError::AccountDisabled)
        ));
        assert!(matches!(
            session_status_error("active", "disabled"),
            Some(PortalError::Forbidden)
        ));
    }
}
