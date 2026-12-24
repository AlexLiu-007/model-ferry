use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::groups::dto::{
    CreateGroupRequest, GroupListResponse, ListGroupsQuery, UpdateGroupRequest,
};
use crate::modules::groups::repository::{self, GroupSummary, GroupUpdate, NewGroup};
use crate::modules::groups::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";

pub struct GroupsService {
    pool: PgPool,
}

impl GroupsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListGroupsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<GroupListResponse, DomainError> {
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
        let total = repository::count_groups(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_groups(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(GroupListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<GroupSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_group(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateGroupRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<GroupSummary, DomainError> {
        let name = request.name.trim().to_owned();
        if !validation::name_is_valid(&name)
            || !validation::multiplier_bp_is_valid(request.multiplier_bp)
        {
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
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::name_exists_for_other_group(&mut transaction, &name, None)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = match repository::insert_group(
            &mut transaction,
            &NewGroup {
                name: &name,
                multiplier_bp: request.multiplier_bp as i32,
                description: &description,
                status: &status,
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
            action: "group_created",
            target_type: "group",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "name": &created.name,
                "multiplier_bp": created.multiplier_bp,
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
        request: UpdateGroupRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<GroupSummary, DomainError> {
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
        if let Some(multiplier_bp) = request.multiplier_bp {
            if !validation::multiplier_bp_is_valid(multiplier_bp) {
                return Err(DomainError::InvalidRequest);
            }
        }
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
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_group(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        if let Some(name) = &name {
            if repository::name_exists_for_other_group(&mut transaction, name, Some(target_id))
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        match repository::update_group(
            &mut transaction,
            target_id,
            &GroupUpdate {
                name: name.as_deref(),
                multiplier_bp: request.multiplier_bp.map(|value| value as i32),
                description: request.description.as_deref(),
                status: request.status.as_deref(),
            },
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_group(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if name.is_some() {
            changed_fields.push("name");
        }
        if request.multiplier_bp.is_some() {
            changed_fields.push("multiplier_bp");
        }
        if request.description.is_some() {
            changed_fields.push("description");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "group_updated",
            target_type: "group",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "name": &updated.name,
                "multiplier_bp": updated.multiplier_bp,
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
        if !repository::lock_group(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_group(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_group(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "group_deleted",
            target_type: "group",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "name": &current.name,
                "multiplier_bp": current.multiplier_bp,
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
