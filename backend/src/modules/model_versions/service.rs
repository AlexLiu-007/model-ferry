use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::model_versions::dto::{
    CreateModelVersionRequest, ModelVersionListResponse, UpdateModelVersionRequest,
};
use crate::modules::model_versions::repository::{self, ModelVersionSummary};
use crate::modules::model_versions::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub struct ModelVersionsService {
    pool: PgPool,
}

impl ModelVersionsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(&self, alias_id: Uuid) -> Result<ModelVersionListResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut connection, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let items = repository::list_versions(&mut connection, alias_id)
            .await
            .map_err(DomainError::internal)?;
        Ok(ModelVersionListResponse { items })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        alias_id: Uuid,
        request: CreateModelVersionRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelVersionSummary, DomainError> {
        let version =
            validation::normalize_version(&request.version).ok_or(DomainError::InvalidRequest)?;
        let description = request.description.unwrap_or_default();
        if !validation::description_is_valid(&description) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_alias(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        if repository::version_name_exists(&mut transaction, alias_id, &version, None)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let is_first_version = repository::count_versions(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?
            == 0;
        let copy_source_version_id = match request.copy_from_version_id {
            None => repository::active_version_id(&mut transaction, alias_id)
                .await
                .map_err(DomainError::internal)?,
            Some(None) => None,
            Some(Some(source_id)) => {
                if repository::find_version(&mut transaction, alias_id, source_id)
                    .await
                    .map_err(DomainError::internal)?
                    .is_none()
                {
                    return Err(DomainError::NotFound);
                }
                Some(source_id)
            }
        };
        let version_id = match repository::insert_version(
            &mut transaction,
            alias_id,
            &version,
            &description,
            actor_id,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let auto_activated = is_first_version;
        if auto_activated {
            repository::mark_active(&mut transaction, alias_id, version_id, actor_id)
                .await
                .map_err(DomainError::internal)?;
        }
        if let Some(source_id) = copy_source_version_id {
            repository::copy_route_targets(&mut transaction, alias_id, source_id, version_id)
                .await
                .map_err(DomainError::internal)?;
            repository::copy_price(&mut transaction, alias_id, source_id, version_id)
                .await
                .map_err(DomainError::internal)?;
        }
        let created = repository::find_version_summary(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_version.create",
            target_type: "model_version",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "alias_id": alias_id,
                "version_id": created.id,
                "version": &created.version,
                "description": &created.description,
                "copy_from_version_id": copy_source_version_id,
                "route_count": created.route_count,
                "price_summary": &created.price_summary,
                "auto_activated": auto_activated,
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

    pub async fn activate(
        &self,
        actor_id: Uuid,
        alias_id: Uuid,
        version_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelVersionSummary, DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_alias(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let target = repository::lock_version(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if target.status == "active" {
            let summary = repository::find_version_summary(&mut transaction, alias_id, version_id)
                .await
                .map_err(DomainError::internal)?
                .ok_or(DomainError::NotFound)?;
            transaction.commit().await.map_err(DomainError::internal)?;
            return Ok(summary);
        }
        let previous_active_id = repository::active_version_id(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?;
        repository::deactivate_other_versions(&mut transaction, alias_id, version_id, actor_id)
            .await
            .map_err(DomainError::internal)?;
        repository::mark_active(&mut transaction, alias_id, version_id, actor_id)
            .await
            .map_err(DomainError::internal)?;
        let updated = repository::find_version_summary(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_version.activate",
            target_type: "model_version",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "alias_id": alias_id,
                "version_id": updated.id,
                "version": &updated.version,
                "previous_active_version_id": previous_active_id,
                "activated_at": updated.activated_at,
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

    pub async fn update(
        &self,
        actor_id: Uuid,
        alias_id: Uuid,
        version_id: Uuid,
        request: UpdateModelVersionRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelVersionSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        let version = match request.version.as_deref() {
            Some(raw) => {
                Some(validation::normalize_version(raw).ok_or(DomainError::InvalidRequest)?)
            }
            None => None,
        };
        if let Some(description) = &request.description {
            if !validation::description_is_valid(description) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::lock_version(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .is_none()
        {
            return Err(DomainError::NotFound);
        }
        if let Some(version) = &version {
            if repository::version_name_exists(
                &mut transaction,
                alias_id,
                version,
                Some(version_id),
            )
            .await
            .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        match repository::update_version(
            &mut transaction,
            alias_id,
            version_id,
            version.as_deref(),
            request.description.as_deref(),
            actor_id,
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_version_summary(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if version.is_some() {
            changed_fields.push("version");
        }
        if request.description.is_some() {
            changed_fields.push("description");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_version.update",
            target_type: "model_version",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "alias_id": alias_id,
                "version_id": updated.id,
                "version": &updated.version,
                "description": &updated.description,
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
        alias_id: Uuid,
        version_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_alias(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let target = repository::lock_version(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let was_active = target.status == "active";
        let deleted_route_count =
            repository::delete_route_targets_for_version(&mut transaction, version_id)
                .await
                .map_err(DomainError::internal)?;
        let deleted_price_count =
            repository::delete_price_for_version(&mut transaction, version_id)
                .await
                .map_err(DomainError::internal)?;
        if !repository::delete_version(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let mut auto_activated: Option<ModelVersionSummary> = None;
        let mut auto_activated_version_id: Option<Uuid> = None;
        if was_active {
            if let Some(next) = repository::latest_remaining_version(&mut transaction, alias_id)
                .await
                .map_err(DomainError::internal)?
            {
                repository::mark_active(&mut transaction, alias_id, next.id, actor_id)
                    .await
                    .map_err(DomainError::internal)?;
                let activated =
                    repository::find_version_summary(&mut transaction, alias_id, next.id)
                        .await
                        .map_err(DomainError::internal)?
                        .ok_or(DomainError::NotFound)?;
                auto_activated_version_id = Some(activated.id);
                auto_activated = Some(activated);
            }
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_version.delete",
            target_type: "model_version",
            target_id: Some(target.id.to_string()),
            detail: json!({
                "alias_id": alias_id,
                "version_id": target.id,
                "version": &target.version,
                "was_active": was_active,
                "deleted_route_count": deleted_route_count,
                "deleted_price_count": deleted_price_count,
                "auto_activated_version_id": auto_activated_version_id,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        if let Some(activated) = &auto_activated {
            let activate_audit = AuditEntry {
                actor_type: "admin",
                actor_id: Some(actor_id),
                action: "model_version.activate",
                target_type: "model_version",
                target_id: Some(activated.id.to_string()),
                detail: json!({
                    "alias_id": alias_id,
                    "version_id": activated.id,
                    "version": &activated.version,
                    "previous_active_version_id": target.id,
                    "activated_at": activated.activated_at,
                    "auto_activated": true,
                    "trigger": "model_version.delete",
                }),
                request_id: Some(request_id),
                ip_address: client_ip,
            };
            insert_audit_on(&mut transaction, &activate_audit)
                .await
                .map_err(DomainError::internal)?;
        }
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }
}
