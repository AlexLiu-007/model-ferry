use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::tenant_rate_limits::dto::{
    CreateTenantRateLimitRequest, ListTenantRateLimitsQuery, TenantRateLimitListResponse,
    UpdateTenantRateLimitRequest,
};
use crate::modules::tenant_rate_limits::repository::{self, TenantRateLimitItem};
use crate::modules::tenant_rate_limits::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

pub struct TenantRateLimitsService {
    pool: PgPool,
}

impl TenantRateLimitsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListTenantRateLimitsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<TenantRateLimitListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let keyword = query
            .keyword
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        let total = repository::count_tenant_rate_limits(&mut connection, keyword.as_deref())
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list_tenant_rate_limits(
            &mut connection,
            keyword.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        Ok(TenantRateLimitListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateTenantRateLimitRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantRateLimitItem, DomainError> {
        if !validation::limits_are_valid(request.rpm_limit, request.tpm_limit) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        validate_scope(&mut transaction, request.tenant_id, request.alias_id).await?;
        let id = match repository::insert_tenant_rate_limit(
            &mut transaction,
            request.tenant_id,
            request.alias_id,
            request.rpm_limit,
            request.tpm_limit,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let created = repository::find_tenant_rate_limit(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_rate_limit_created",
            target_type: "tenant_rate_limit",
            target_id: Some(id.to_string()),
            detail: json!({
                "id": id,
                "tenant_id": created.tenant_id,
                "tenant_name": &created.tenant_name,
                "alias_id": created.alias_id,
                "model_name": &created.model_name,
                "rpm_limit": created.rpm_limit,
                "tpm_limit": created.tpm_limit,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(created)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        id: Uuid,
        request: UpdateTenantRateLimitRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantRateLimitItem, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let current = repository::lock_tenant_rate_limit(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let tenant_id = request.tenant_id.unwrap_or(current.tenant_id);
        let alias_id = match request.alias_id {
            Some(value) => value,
            None => current.alias_id,
        };
        let rpm_limit = match request.rpm_limit {
            Some(value) => value,
            None => current.rpm_limit,
        };
        let tpm_limit = match request.tpm_limit {
            Some(value) => value,
            None => current.tpm_limit,
        };
        if !validation::limits_are_valid(rpm_limit, tpm_limit) {
            return Err(DomainError::InvalidRequest);
        }
        validate_scope(&mut transaction, tenant_id, alias_id).await?;
        match repository::update_tenant_rate_limit(
            &mut transaction,
            id,
            tenant_id,
            alias_id,
            rpm_limit,
            tpm_limit,
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_tenant_rate_limit(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.tenant_id.is_some() {
            changed_fields.push("tenant_id");
        }
        if request.alias_id.is_some() {
            changed_fields.push("alias_id");
        }
        if request.rpm_limit.is_some() {
            changed_fields.push("rpm_limit");
        }
        if request.tpm_limit.is_some() {
            changed_fields.push("tpm_limit");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_rate_limit_updated",
            target_type: "tenant_rate_limit",
            target_id: Some(id.to_string()),
            detail: json!({
                "id": id,
                "tenant_id": updated.tenant_id,
                "tenant_name": &updated.tenant_name,
                "alias_id": updated.alias_id,
                "model_name": &updated.model_name,
                "rpm_limit": updated.rpm_limit,
                "tpm_limit": updated.tpm_limit,
                "changed_fields": changed_fields,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(updated)
    }

    pub async fn delete(
        &self,
        actor_id: Uuid,
        id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let current = repository::lock_tenant_rate_limit(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_tenant_rate_limit(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_rate_limit_deleted",
            target_type: "tenant_rate_limit",
            target_id: Some(id.to_string()),
            detail: json!({
                "id": id,
                "tenant_id": current.tenant_id,
                "tenant_name": &current.tenant_name,
                "alias_id": current.alias_id,
                "model_name": &current.model_name,
                "rpm_limit": current.rpm_limit,
                "tpm_limit": current.tpm_limit,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }
}

async fn validate_scope(
    connection: &mut PgConnection,
    tenant_id: Uuid,
    alias_id: Option<Uuid>,
) -> Result<(), DomainError> {
    if !repository::tenant_exists(connection, tenant_id)
        .await
        .map_err(DomainError::internal)?
    {
        return Err(DomainError::InvalidRequest);
    }
    if let Some(alias_id) = alias_id {
        if !repository::alias_exists(connection, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
    }
    Ok(())
}
