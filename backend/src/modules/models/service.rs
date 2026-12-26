use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::modules::models::dto::{
    CreateModelAliasRequest, ListModelAliasesQuery, ModelAliasListResponse,
    PortalModelListResponse, UpdateModelAliasRequest,
};
use crate::modules::models::repository::{
    self, ModelAliasSummary, ModelAliasUpdate, NewModelAlias,
};
use crate::modules::models::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";
const DEFAULT_MODALITY: &str = "text";

pub struct ModelsService {
    pool: PgPool,
}

impl ModelsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListModelAliasesQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ModelAliasListResponse, DomainError> {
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
        let total = repository::count_model_aliases(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_model_aliases(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ModelAliasListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn list_portal(&self) -> Result<PortalModelListResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        let items = repository::list_active_portal_models(&mut connection)
            .await
            .map_err(DomainError::internal)?;
        Ok(PortalModelListResponse { items })
    }

    pub async fn find(&self, id: Uuid) -> Result<ModelAliasSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_model_alias(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateModelAliasRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelAliasSummary, DomainError> {
        let name = request.name.trim().to_owned();
        if !validation::name_is_valid(&name) {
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
        let description = request.description.unwrap_or_default();
        if !validation::description_is_valid(&description) {
            return Err(DomainError::InvalidRequest);
        }
        let input_modalities = match request.input_modalities.as_deref() {
            Some(values) => {
                validation::normalize_modalities(values).ok_or(DomainError::InvalidRequest)?
            }
            None => vec![DEFAULT_MODALITY.to_owned()],
        };
        let output_modalities = match request.output_modalities.as_deref() {
            Some(values) => {
                validation::normalize_modalities(values).ok_or(DomainError::InvalidRequest)?
            }
            None => vec![DEFAULT_MODALITY.to_owned()],
        };
        if let Some(value) = request.max_context_tokens {
            if !validation::token_limit_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(value) = request.max_output_tokens {
            if !validation::token_limit_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if !validation::token_limits_are_valid(
            request.max_context_tokens,
            request.max_output_tokens,
        ) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let owned_by = repository::provider_name(&mut transaction, request.provider_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::ProviderNotFound)?;
        if repository::name_exists_for_other_alias(&mut transaction, &name, None)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = match repository::insert_model_alias(
            &mut transaction,
            &NewModelAlias {
                name: &name,
                provider_id: request.provider_id,
                owned_by: &owned_by,
                description: &description,
                status: &status,
                input_modalities: &input_modalities,
                output_modalities: &output_modalities,
                supports_structured_output: request.supports_structured_output,
                supports_tools: request.supports_tools,
                max_context_tokens: request.max_context_tokens,
                max_output_tokens: request.max_output_tokens,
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
            action: "model_alias_created",
            target_type: "model_alias",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "name": &created.name,
                "provider_id": created.provider_id,
                "provider_name": &created.provider_name,
                "owned_by": &created.owned_by,
                "status": &created.status,
                "input_modalities": &created.input_modalities,
                "output_modalities": &created.output_modalities,
                "supports_structured_output": created.supports_structured_output,
                "supports_tools": created.supports_tools,
                "max_context_tokens": created.max_context_tokens,
                "max_output_tokens": created.max_output_tokens,
                "is_listed": created.is_listed,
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
        request: UpdateModelAliasRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelAliasSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        let name = match request.name.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::name_is_valid(trimmed) {
                    return Err(DomainError::InvalidRequest);
                }
                Some(trimmed.to_owned())
            }
            None => None,
        };
        if let Some(description) = &request.description {
            if !validation::description_is_valid(description) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let input_modalities = match request.input_modalities.as_deref() {
            Some(values) => {
                Some(validation::normalize_modalities(values).ok_or(DomainError::InvalidRequest)?)
            }
            None => None,
        };
        let output_modalities = match request.output_modalities.as_deref() {
            Some(values) => {
                Some(validation::normalize_modalities(values).ok_or(DomainError::InvalidRequest)?)
            }
            None => None,
        };
        if let Some(value) = request.max_context_tokens.flatten() {
            if !validation::token_limit_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(value) = request.max_output_tokens.flatten() {
            if !validation::token_limit_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_model_alias(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_model_alias(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let effective_context = match request.max_context_tokens {
            Some(value) => value,
            None => current.max_context_tokens,
        };
        let effective_output = match request.max_output_tokens {
            Some(value) => value,
            None => current.max_output_tokens,
        };
        if !validation::token_limits_are_valid(effective_context, effective_output) {
            return Err(DomainError::InvalidRequest);
        }
        let owned_by = match request.provider_id {
            Some(provider_id) => Some(
                repository::provider_name(&mut transaction, provider_id)
                    .await
                    .map_err(DomainError::internal)?
                    .ok_or(DomainError::ProviderNotFound)?,
            ),
            None => None,
        };
        if let Some(name) = &name {
            if repository::name_exists_for_other_alias(&mut transaction, name, Some(target_id))
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        match repository::update_model_alias(
            &mut transaction,
            target_id,
            &ModelAliasUpdate {
                name: name.as_deref(),
                provider_id: request.provider_id,
                owned_by: owned_by.as_deref(),
                description: request.description.as_deref(),
                status: request.status.as_deref(),
                input_modalities: input_modalities.as_deref(),
                output_modalities: output_modalities.as_deref(),
                supports_structured_output: request.supports_structured_output,
                supports_tools: request.supports_tools,
                max_context_tokens: request.max_context_tokens,
                max_output_tokens: request.max_output_tokens,
            },
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_model_alias(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if name.is_some() {
            changed_fields.push("name");
        }
        if request.provider_id.is_some() {
            changed_fields.push("provider_id");
        }
        if request.description.is_some() {
            changed_fields.push("description");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        if input_modalities.is_some() {
            changed_fields.push("input_modalities");
        }
        if output_modalities.is_some() {
            changed_fields.push("output_modalities");
        }
        if request.supports_structured_output.is_some() {
            changed_fields.push("supports_structured_output");
        }
        if request.supports_tools.is_some() {
            changed_fields.push("supports_tools");
        }
        if request.max_context_tokens.is_some() {
            changed_fields.push("max_context_tokens");
        }
        if request.max_output_tokens.is_some() {
            changed_fields.push("max_output_tokens");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_alias_updated",
            target_type: "model_alias",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "name": &updated.name,
                "provider_id": updated.provider_id,
                "provider_name": &updated.provider_name,
                "owned_by": &updated.owned_by,
                "status": &updated.status,
                "input_modalities": &updated.input_modalities,
                "output_modalities": &updated.output_modalities,
                "supports_structured_output": updated.supports_structured_output,
                "supports_tools": updated.supports_tools,
                "max_context_tokens": updated.max_context_tokens,
                "max_output_tokens": updated.max_output_tokens,
                "is_listed": updated.is_listed,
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
        if !repository::lock_model_alias(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_model_alias(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let (target_count, price_count) = repository::reference_counts(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        if !validation::deletion_allowed(target_count, price_count) {
            return Err(DomainError::Conflict);
        }
        match repository::delete_model_alias(&mut transaction, target_id).await {
            Ok(_) => {}
            Err(error) if is_foreign_key_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_alias_deleted",
            target_type: "model_alias",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "name": &current.name,
                "provider_id": current.provider_id,
                "provider_name": &current.provider_name,
                "owned_by": &current.owned_by,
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
