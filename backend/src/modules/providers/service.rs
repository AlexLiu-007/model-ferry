use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::channels::auth::{self, AuthConfig};
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::modules::providers::dto::{
    CreateProviderRequest, ListProvidersQuery, ProviderListResponse, UpdateProviderRequest,
};
use crate::modules::providers::repository::{self, NewProvider, ProviderSummary};
use crate::modules::providers::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";

pub struct ProvidersService {
    pool: PgPool,
}

impl ProvidersService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListProvidersQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ProviderListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(status) = query.status.as_deref() {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let keyword = query
            .keyword
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_providers(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_providers(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ProviderListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<ProviderSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_provider(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateProviderRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ProviderSummary, DomainError> {
        if !validation::code_is_valid(&request.code) || !validation::name_is_valid(&request.name) {
            return Err(DomainError::InvalidRequest);
        }
        let status = request
            .status
            .as_deref()
            .unwrap_or(DEFAULT_STATUS)
            .to_owned();
        if !validation::status_is_valid(&status) {
            return Err(DomainError::InvalidRequest);
        }
        let remark = request.remark.unwrap_or_default();
        if !validation::remark_is_valid(&remark) {
            return Err(DomainError::InvalidRequest);
        }
        let auth_config = request
            .auth_config
            .as_ref()
            .map(auth::validate)
            .transpose()
            .map_err(|_| DomainError::InvalidRequest)?
            .unwrap_or_else(AuthConfig::none);
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::code_exists(&mut transaction, &request.code)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = match repository::insert_provider(
            &mut transaction,
            &NewProvider {
                code: &request.code,
                name: &request.name,
                status: &status,
                remark: &remark,
                auth: &auth_config,
            },
        )
        .await
        {
            Ok(created) => created,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "provider_created",
            target_type: "provider",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "code": &created.code,
                "name": &created.name,
                "status": &created.status,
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
        target_id: Uuid,
        request: UpdateProviderRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ProviderSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(name) = &request.name {
            if !validation::name_is_valid(name) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(remark) = &request.remark {
            if !validation::remark_is_valid(remark) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let auth_config = request
            .auth_config
            .as_ref()
            .map(auth::validate)
            .transpose()
            .map_err(|_| DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_provider(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::update_provider(
            &mut transaction,
            target_id,
            &repository::ProviderUpdate {
                name: request.name.as_deref(),
                status: request.status.as_deref(),
                remark: request.remark.as_deref(),
                auth: auth_config.as_ref(),
            },
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_provider(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        if request.remark.is_some() {
            changed_fields.push("remark");
        }
        if auth_config.is_some() {
            changed_fields.push("auth_config");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "provider_updated",
            target_type: "provider",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "code": &updated.code,
                "name": &updated.name,
                "status": &updated.status,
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
        target_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_provider(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let provider = repository::find_provider(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if !validation::deletion_allowed(provider.channel_count) {
            return Err(DomainError::Conflict);
        }
        match repository::delete_provider(&mut transaction, target_id).await {
            Ok(_) => {}
            Err(error) if is_foreign_key_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "provider_deleted",
            target_type: "provider",
            target_id: Some(provider.id.to_string()),
            detail: json!({ "code": &provider.code, "name": &provider.name }),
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
