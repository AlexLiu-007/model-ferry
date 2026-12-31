use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::auth::service::AuthenticatedAdmin;
use crate::modules::channels::crypto;
use crate::modules::common::DomainError;
use crate::modules::portal_auth::dto::AuthenticatedPortalUser;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::ROLE_OWNER;
use crate::modules::virtual_keys::dto::{
    CreateKeyRequest, KeyCreatedResponse, KeyDetailResponse, KeyListResponse, KeySecretResponse,
    UpdateKeyRequest,
};
use crate::modules::virtual_keys::repository::{self, KeySummary};
use crate::modules::virtual_keys::validation;
use crate::state::AppState;
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

pub const AUDIT_VIRTUAL_KEY_CREATED: &str = "virtual_key_created";
pub const AUDIT_VIRTUAL_KEY_UPDATED: &str = "virtual_key_updated";
pub const AUDIT_VIRTUAL_KEY_DELETED: &str = "virtual_key_deleted";
pub const AUDIT_VIRTUAL_KEY_APPROVED: &str = "virtual_key_approved";
pub const AUDIT_VIRTUAL_KEY_REJECTED: &str = "virtual_key_rejected";
pub const AUDIT_VIRTUAL_KEY_SECRET_REVEALED: &str = "virtual_key_secret_revealed";

const MAX_PAGE_SIZE: i64 = 100;
const ACTOR_PORTAL_USER: &str = "portal_user";
const ACTOR_ADMIN: &str = "admin";
const TARGET_TYPE: &str = "virtual_key";

pub struct VirtualKeysService {
    pool: PgPool,
    virtual_key_key: std::sync::Arc<[u8; crypto::KEY_BYTES]>,
}

impl VirtualKeysService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            virtual_key_key: state.virtual_key_key.clone(),
        }
    }

    pub async fn create(
        &self,
        actor: &AuthenticatedPortalUser,
        request: CreateKeyRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<KeyCreatedResponse, PortalError> {
        let name = request.name.trim().to_owned();
        if !validation::name_is_valid(&name) {
            return Err(PortalError::InvalidRequest);
        }
        if !validation::can_assign(&actor.role) && request.assigned_user_id.is_some() {
            return Err(PortalError::InvalidRequest);
        }
        if !validation::can_assign(&actor.role)
            && (request.rpm_limit.is_some() || request.tpm_limit.is_some())
        {
            return Err(PortalError::InvalidRequest);
        }
        if let Some(limit) = request.rpm_limit {
            if !validation::rpm_limit_is_valid(limit) {
                return Err(PortalError::InvalidRequest);
            }
        }
        if let Some(limit) = request.tpm_limit {
            if !validation::tpm_limit_is_valid(limit) {
                return Err(PortalError::InvalidRequest);
            }
        }
        let normalized_allowed_models =
            validation::normalize_allowed_models(request.allowed_models.as_deref().unwrap_or(&[]))
                .ok_or(PortalError::InvalidRequest)?;
        let assigned_user_id = request.assigned_user_id;
        let rpm_limit = request.rpm_limit;
        let tpm_limit = request.tpm_limit;
        let approval_status = validation::initial_approval_status(&actor.role);
        let (secret, key_prefix, key_hash) = validation::generate_key();
        let key_ciphertext = crypto::encrypt_secret(&self.virtual_key_key, &secret)
            .map_err(PortalError::internal)?;

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        repository::lock_tenant(&mut transaction, actor.tenant_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        let existing = repository::count_keys(&mut transaction, actor.tenant_id, None, None, None)
            .await
            .map_err(PortalError::internal)?;
        if validation::key_limit_reached(existing) {
            return Err(PortalError::Conflict);
        }
        if let Some(user_id) = assigned_user_id {
            if !repository::user_belongs_to_tenant(&mut transaction, actor.tenant_id, user_id)
                .await
                .map_err(PortalError::internal)?
            {
                return Err(PortalError::InvalidRequest);
            }
        }
        let allowed_models =
            resolve_allowed_models(&mut transaction, &normalized_allowed_models).await?;
        let key = repository::insert_key(
            &mut transaction,
            actor.tenant_id,
            actor.user_id,
            assigned_user_id,
            &name,
            &key_hash,
            &key_prefix,
            Some(key_ciphertext.as_str()),
            &allowed_models,
            rpm_limit,
            tpm_limit,
            approval_status,
        )
        .await
        .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action: AUDIT_VIRTUAL_KEY_CREATED,
            target_type: TARGET_TYPE,
            target_id: Some(key.id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "name": &key.name,
                "key_prefix": &key.key_prefix,
                "assigned_user_id": key.assigned_user_id,
                "allowed_models": &key.allowed_models,
                "rpm_limit": key.rpm_limit,
                "tpm_limit": key.tpm_limit,
                "approval_status": &key.approval_status,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(KeyCreatedResponse {
            id: key.id,
            name: key.name,
            key: secret,
            key_prefix: key.key_prefix,
            status: key.status,
            approval_status: key.approval_status,
            reviewed_by: key.reviewed_by,
            reviewed_at: key.reviewed_at,
            tenant_id: key.tenant_id,
            created_by: key.created_by,
            assigned_user_id: key.assigned_user_id,
            allowed_models: key.allowed_models,
            rpm_limit: key.rpm_limit,
            tpm_limit: key.tpm_limit,
            created_at: key.created_at,
        })
    }

    pub async fn list(
        &self,
        actor: &AuthenticatedPortalUser,
        page: i64,
        page_size: i64,
        status: Option<String>,
        keyword: Option<String>,
    ) -> Result<KeyListResponse, PortalError> {
        let status = normalize_status(status).map_err(|_| PortalError::InvalidRequest)?;
        let offset = pagination_offset(page, page_size)?;
        let keyword_pattern = keyword_pattern(keyword);
        let viewer = viewer_id(&actor.role, actor.user_id);
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        let total = repository::count_keys(
            &mut connection,
            actor.tenant_id,
            status.as_deref(),
            keyword_pattern.as_deref(),
            viewer,
        )
        .await
        .map_err(PortalError::internal)?;
        let items = repository::list_keys(
            &mut connection,
            actor.tenant_id,
            status.as_deref(),
            keyword_pattern.as_deref(),
            viewer,
            page_size,
            offset,
        )
        .await
        .map_err(PortalError::internal)?;
        Ok(KeyListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn detail(
        &self,
        actor: &AuthenticatedPortalUser,
        key_id: Uuid,
    ) -> Result<KeyDetailResponse, PortalError> {
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        let key = repository::find_key_summary(&mut connection, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if !validation::visible_to(
            &actor.role,
            actor.user_id,
            key.created_by,
            key.assigned_user_id,
        ) {
            return Err(PortalError::NotFound);
        }
        Ok(KeyDetailResponse { key })
    }

    pub async fn reveal(
        &self,
        actor: &AuthenticatedPortalUser,
        key_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<KeySecretResponse, PortalError> {
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let key = repository::find_key_secret(&mut transaction, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if !validation::visible_to(
            &actor.role,
            actor.user_id,
            key.created_by,
            key.assigned_user_id,
        ) {
            return Err(PortalError::NotFound);
        }
        let ciphertext = key
            .key_ciphertext
            .as_deref()
            .filter(|value| !value.is_empty())
            .ok_or(PortalError::KeySecretUnavailable)?;
        let secret =
            crypto::decrypt_secret(&self.virtual_key_key, ciphertext).map_err(|error| {
                tracing::warn!(
                    key_id = %key_id,
                    error = %error,
                    "virtual key secret decryption failed"
                );
                PortalError::KeySecretUnavailable
            })?;
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action: AUDIT_VIRTUAL_KEY_SECRET_REVEALED,
            target_type: TARGET_TYPE,
            target_id: Some(key_id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "key_id": key_id,
                "name": &key.name,
                "key_prefix": &key.key_prefix,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(KeySecretResponse {
            id: key_id,
            key: secret,
        })
    }

    pub async fn update(
        &self,
        actor: &AuthenticatedPortalUser,
        key_id: Uuid,
        request: UpdateKeyRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<KeySummary, PortalError> {
        if !request.has_fields() {
            return Err(PortalError::InvalidRequest);
        }
        if let Some(name) = request.name.as_deref() {
            if !validation::name_is_valid(name) {
                return Err(PortalError::InvalidRequest);
            }
        }
        if let Some(status) = request.status.as_deref() {
            if !validation::status_is_valid(status) {
                return Err(PortalError::InvalidRequest);
            }
        }
        if !validation::can_assign(&actor.role) && request.assigned_user_id.is_some() {
            return Err(PortalError::Forbidden);
        }
        if !validation::can_assign(&actor.role)
            && (request.rpm_limit.is_some() || request.tpm_limit.is_some())
        {
            return Err(PortalError::Forbidden);
        }
        if let Some(Some(limit)) = request.rpm_limit {
            if !validation::rpm_limit_is_valid(limit) {
                return Err(PortalError::InvalidRequest);
            }
        }
        if let Some(Some(limit)) = request.tpm_limit {
            if !validation::tpm_limit_is_valid(limit) {
                return Err(PortalError::InvalidRequest);
            }
        }
        let normalized_allowed_models = match request.allowed_models.as_deref() {
            Some(models) => Some(
                validation::normalize_allowed_models(models).ok_or(PortalError::InvalidRequest)?,
            ),
            None => None,
        };

        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let key = repository::find_key_for_update(&mut transaction, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if !validation::visible_to(
            &actor.role,
            actor.user_id,
            key.created_by,
            key.assigned_user_id,
        ) {
            return Err(PortalError::NotFound);
        }
        if !validation::can_manage(&actor.role, actor.user_id, key.created_by) {
            return Err(PortalError::Forbidden);
        }
        if request.assigned_user_id.is_some() && key.created_by_role != ROLE_OWNER {
            return Err(PortalError::KeyAssignForbidden);
        }

        let assigned_user_id = match request.assigned_user_id {
            Some(target) => {
                if let Some(user_id) = target {
                    if !repository::user_belongs_to_tenant(
                        &mut transaction,
                        actor.tenant_id,
                        user_id,
                    )
                    .await
                    .map_err(PortalError::internal)?
                    {
                        return Err(PortalError::InvalidRequest);
                    }
                }
                target
            }
            None => key.assigned_user_id,
        };
        let name = request
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(key.name.as_str())
            .to_owned();
        let status = request.status.as_deref().unwrap_or(key.status.as_str());
        let disabled_at =
            validation::next_disabled_at(&key.status, status, key.disabled_at, Utc::now());
        let allowed_models = match &normalized_allowed_models {
            Some(normalized) => resolve_allowed_models(&mut transaction, normalized).await?,
            None => key.allowed_models.clone(),
        };
        let rpm_limit = match request.rpm_limit {
            None => key.rpm_limit,
            Some(value) => value,
        };
        let tpm_limit = match request.tpm_limit {
            None => key.tpm_limit,
            Some(value) => value,
        };
        let mut changed_fields = Vec::new();
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        if request.assigned_user_id.is_some() {
            changed_fields.push("assigned_user_id");
        }
        if request.allowed_models.is_some() {
            changed_fields.push("allowed_models");
        }
        if request.rpm_limit.is_some() {
            changed_fields.push("rpm_limit");
        }
        if request.tpm_limit.is_some() {
            changed_fields.push("tpm_limit");
        }
        repository::update_key(
            &mut transaction,
            key_id,
            &name,
            status,
            assigned_user_id,
            disabled_at,
            &allowed_models,
            rpm_limit,
            tpm_limit,
        )
        .await
        .map_err(PortalError::internal)?;
        let updated = repository::find_key_summary(&mut transaction, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        let mut detail = json!({
            "tenant_id": actor.tenant_id,
            "changed_fields": changed_fields,
            "name": &updated.name,
            "key_prefix": &updated.key_prefix,
            "status": &updated.status,
            "assigned_user_id": updated.assigned_user_id,
            "rpm_limit": updated.rpm_limit,
            "tpm_limit": updated.tpm_limit,
        });
        if request.allowed_models.is_some() {
            detail["allowed_models"] = json!(&updated.allowed_models);
        }
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action: AUDIT_VIRTUAL_KEY_UPDATED,
            target_type: TARGET_TYPE,
            target_id: Some(key_id.to_string()),
            detail,
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(updated)
    }

    pub async fn review(
        &self,
        actor: &AuthenticatedPortalUser,
        key_id: Uuid,
        decision: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<KeySummary, PortalError> {
        if actor.role != ROLE_OWNER {
            return Err(PortalError::Forbidden);
        }
        let action = match decision {
            validation::APPROVAL_APPROVED => AUDIT_VIRTUAL_KEY_APPROVED,
            validation::APPROVAL_REJECTED => AUDIT_VIRTUAL_KEY_REJECTED,
            _ => return Err(PortalError::InvalidRequest),
        };
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let key = repository::find_key_for_update(&mut transaction, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if !validation::can_review(&key.approval_status) {
            return Err(PortalError::Conflict);
        }
        repository::set_approval(
            &mut transaction,
            key_id,
            decision,
            actor.user_id,
            Utc::now(),
        )
        .await
        .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action,
            target_type: TARGET_TYPE,
            target_id: Some(key_id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "name": &key.name,
                "key_prefix": &key.key_prefix,
                "approval_status": decision,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        let mut connection = self.pool.acquire().await.map_err(PortalError::internal)?;
        repository::find_key_summary(&mut connection, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)
    }

    pub async fn delete(
        &self,
        actor: &AuthenticatedPortalUser,
        key_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), PortalError> {
        let mut transaction = self.pool.begin().await.map_err(PortalError::internal)?;
        let key = repository::find_key_for_update(&mut transaction, actor.tenant_id, key_id)
            .await
            .map_err(PortalError::internal)?
            .ok_or(PortalError::NotFound)?;
        if !validation::visible_to(
            &actor.role,
            actor.user_id,
            key.created_by,
            key.assigned_user_id,
        ) {
            return Err(PortalError::NotFound);
        }
        if !validation::can_manage(&actor.role, actor.user_id, key.created_by) {
            return Err(PortalError::Forbidden);
        }
        repository::delete_key(&mut transaction, key_id)
            .await
            .map_err(PortalError::internal)?;
        let audit = AuditEntry {
            actor_type: ACTOR_PORTAL_USER,
            actor_id: Some(actor.user_id),
            action: AUDIT_VIRTUAL_KEY_DELETED,
            target_type: TARGET_TYPE,
            target_id: Some(key_id.to_string()),
            detail: json!({
                "tenant_id": actor.tenant_id,
                "name": &key.name,
                "key_prefix": &key.key_prefix,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(PortalError::internal)?;
        transaction.commit().await.map_err(PortalError::internal)?;
        Ok(())
    }

    pub async fn admin_list(
        &self,
        tenant_id: Uuid,
        page: i64,
        page_size: i64,
        status: Option<String>,
    ) -> Result<KeyListResponse, DomainError> {
        let status = normalize_status(status)?;
        let offset = pagination_offset(page, page_size).map_err(map_portal_error)?;
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        if !repository::tenant_exists(&mut connection, tenant_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let total =
            repository::count_keys(&mut connection, tenant_id, status.as_deref(), None, None)
                .await
                .map_err(DomainError::internal)?;
        let items = repository::list_keys(
            &mut connection,
            tenant_id,
            status.as_deref(),
            None,
            None,
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        Ok(KeyListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn admin_update(
        &self,
        admin: &AuthenticatedAdmin,
        tenant_id: Uuid,
        key_id: Uuid,
        status: &str,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<KeySummary, DomainError> {
        if !validation::status_is_valid(status) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let key = repository::find_key_for_update(&mut transaction, tenant_id, key_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let disabled_at =
            validation::next_disabled_at(&key.status, status, key.disabled_at, Utc::now());
        repository::update_key(
            &mut transaction,
            key_id,
            &key.name,
            status,
            key.assigned_user_id,
            disabled_at,
            &key.allowed_models,
            key.rpm_limit,
            key.tpm_limit,
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_key_summary(&mut transaction, tenant_id, key_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: ACTOR_ADMIN,
            actor_id: Some(admin.user.id),
            action: AUDIT_VIRTUAL_KEY_UPDATED,
            target_type: TARGET_TYPE,
            target_id: Some(key_id.to_string()),
            detail: admin_update_detail(tenant_id, &updated),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(updated)
    }
}

async fn resolve_allowed_models(
    connection: &mut PgConnection,
    normalized: &[String],
) -> Result<Vec<String>, PortalError> {
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let lower_names: Vec<String> = normalized.iter().map(|name| name.to_lowercase()).collect();
    let active = repository::active_model_names(connection, &lower_names)
        .await
        .map_err(PortalError::internal)?;
    validation::canonicalize_allowed_models(normalized, &active).ok_or(PortalError::InvalidRequest)
}

fn admin_update_detail(tenant_id: Uuid, updated: &KeySummary) -> Value {
    json!({
        "tenant_id": tenant_id,
        "changed_fields": ["status"],
        "operator": ACTOR_ADMIN,
        "name": &updated.name,
        "key_prefix": &updated.key_prefix,
        "status": &updated.status,
        "assigned_user_id": updated.assigned_user_id,
    })
}

fn viewer_id(role: &str, user_id: Uuid) -> Option<Uuid> {
    (role != crate::modules::portal_auth::service::ROLE_OWNER).then_some(user_id)
}

fn normalize_status(status: Option<String>) -> Result<Option<String>, DomainError> {
    match status.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) if validation::status_is_valid(value) => Ok(Some(value.to_owned())),
        Some(_) => Err(DomainError::InvalidRequest),
    }
}

fn pagination_offset(page: i64, page_size: i64) -> Result<i64, PortalError> {
    if page < 1 || !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return Err(PortalError::InvalidRequest);
    }
    (page - 1)
        .checked_mul(page_size)
        .ok_or(PortalError::InvalidRequest)
}

fn keyword_pattern(keyword: Option<String>) -> Option<String> {
    let trimmed = keyword?.trim().to_owned();
    if trimmed.is_empty() {
        return None;
    }
    let escaped = trimmed
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    Some(format!("%{escaped}%"))
}

fn map_portal_error(error: PortalError) -> DomainError {
    match error {
        PortalError::InvalidRequest => DomainError::InvalidRequest,
        PortalError::NotFound => DomainError::NotFound,
        PortalError::Conflict => DomainError::Conflict,
        other => DomainError::internal(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_pattern_escapes_like_wildcards() {
        assert_eq!(keyword_pattern(None), None);
        assert_eq!(keyword_pattern(Some("   ".to_owned())), None);
        assert_eq!(
            keyword_pattern(Some("prod".to_owned())),
            Some("%prod%".to_owned())
        );
        assert_eq!(
            keyword_pattern(Some("a_b%c\\d".to_owned())),
            Some("%a\\_b\\%c\\\\d%".to_owned())
        );
    }
}
