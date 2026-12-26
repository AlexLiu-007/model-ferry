use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::modules::model_versions::repository as version_repository;
use crate::modules::protocols::DEFAULT_PROTOCOL;
use crate::modules::route_targets::dto::{
    CreateRouteTargetRequest, ListRouteTargetsQuery, RouteTargetGlobalListResponse,
    RouteTargetListResponse, UpdateRouteTargetRequest,
};
use crate::modules::route_targets::repository::{
    self, NewRouteTarget, RouteTargetSummary, RouteTargetUpdate,
};
use crate::modules::route_targets::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_PRIORITY: i64 = 100;
const DEFAULT_WEIGHT: i64 = 1;
const DEFAULT_TRANSFORM: &str = "passthrough";

pub struct RouteTargetsService {
    pool: PgPool,
}

impl RouteTargetsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        alias_id: Uuid,
        version_id: Option<Uuid>,
    ) -> Result<RouteTargetListResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut connection, alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let resolved_version_id =
            version_repository::resolve_version_id(&mut connection, alias_id, version_id)
                .await
                .map_err(DomainError::internal)?
                .ok_or(DomainError::NotFound)?;
        let items = repository::list_route_targets(&mut connection, alias_id, resolved_version_id)
            .await
            .map_err(DomainError::internal)?;
        Ok(RouteTargetListResponse { items })
    }

    pub async fn list_global(
        &self,
        query: ListRouteTargetsQuery,
        alias_id: Option<Uuid>,
        channel_id: Option<Uuid>,
        version_id: Option<Uuid>,
        page: i64,
        page_size: i64,
    ) -> Result<RouteTargetGlobalListResponse, DomainError> {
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
        let total = repository::count_global_route_targets(
            &mut connection,
            alias_id,
            channel_id,
            version_id,
            keyword.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_global_route_targets(
            &mut connection,
            alias_id,
            channel_id,
            version_id,
            keyword.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        Ok(RouteTargetGlobalListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        alias_id: Uuid,
        request: CreateRouteTargetRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RouteTargetSummary, DomainError> {
        let upstream_model = request.upstream_model.trim().to_owned();
        if !validation::upstream_model_is_valid(&upstream_model) {
            return Err(DomainError::InvalidRequest);
        }
        let priority = request.priority.unwrap_or(DEFAULT_PRIORITY);
        if !validation::priority_is_valid(priority) {
            return Err(DomainError::InvalidRequest);
        }
        let weight = request.weight.unwrap_or(DEFAULT_WEIGHT);
        if !validation::weight_is_valid(weight) {
            return Err(DomainError::InvalidRequest);
        }
        let transform = request
            .transform
            .as_deref()
            .unwrap_or(DEFAULT_TRANSFORM)
            .to_owned();
        if !validation::transform_is_valid(&transform) {
            return Err(DomainError::InvalidRequest);
        }
        let capabilities =
            validation::normalize_capabilities(request.capabilities.as_deref().unwrap_or(&[]))
                .ok_or(DomainError::InvalidRequest)?;
        let protocols = match request.protocols.as_deref() {
            Some(values) => {
                validation::normalize_protocols(values).ok_or(DomainError::InvalidRequest)?
            }
            None => vec![DEFAULT_PROTOCOL.to_owned()],
        };
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut transaction, alias_id)
            .await
            .map_err(DomainError::internal)?
            || !repository::channel_exists(&mut transaction, request.channel_id)
                .await
                .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        let version_id = match version_repository::resolve_version_id(
            &mut transaction,
            alias_id,
            request.version_id,
        )
        .await
        .map_err(DomainError::internal)?
        {
            Some(version_id) => version_id,
            None if request.version_id.is_some() => return Err(DomainError::NotFound),
            None => return Err(DomainError::ModelVersionRequired),
        };
        if repository::duplicate_exists(
            &mut transaction,
            version_id,
            request.channel_id,
            &upstream_model,
            None,
        )
        .await
        .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let target_id = match repository::insert_route_target(
            &mut transaction,
            &NewRouteTarget {
                alias_id,
                version_id,
                channel_id: request.channel_id,
                upstream_model: &upstream_model,
                priority: priority as i32,
                weight: weight as i32,
                transform: &transform,
                capabilities: &capabilities,
                protocols: &protocols,
            },
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) if is_foreign_key_violation(&error) => {
                return Err(DomainError::InvalidRequest)
            }
            Err(error) => return Err(DomainError::internal(error)),
        };
        let created = repository::find_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "route_target_created",
            target_type: "route_target",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "alias_id": created.alias_id,
                "version_id": created.version_id,
                "version": &created.version,
                "channel_id": created.channel_id,
                "upstream_model": &created.upstream_model,
                "priority": created.priority,
                "weight": created.weight,
                "transform": &created.transform,
                "protocols": &created.protocols,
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
        alias_id: Uuid,
        target_id: Uuid,
        request: UpdateRouteTargetRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RouteTargetSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        let upstream_model = match request.upstream_model.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::upstream_model_is_valid(trimmed) {
                    return Err(DomainError::InvalidRequest);
                }
                Some(trimmed.to_owned())
            }
            None => None,
        };
        if let Some(priority) = request.priority {
            if !validation::priority_is_valid(priority) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(weight) = request.weight {
            if !validation::weight_is_valid(weight) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(transform) = &request.transform {
            if !validation::transform_is_valid(transform) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let capabilities = match request.capabilities.as_deref() {
            Some(values) => Some(
                validation::normalize_capabilities(values).ok_or(DomainError::InvalidRequest)?,
            ),
            None => None,
        };
        let protocols = match request.protocols.as_deref() {
            Some(values) => {
                Some(validation::normalize_protocols(values).ok_or(DomainError::InvalidRequest)?)
            }
            None => None,
        };
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let effective_channel_id = request.channel_id.unwrap_or(current.channel_id);
        if request.channel_id.is_some()
            && !repository::channel_exists(&mut transaction, effective_channel_id)
                .await
                .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        let effective_upstream = upstream_model.as_deref().unwrap_or(&current.upstream_model);
        if repository::duplicate_exists(
            &mut transaction,
            current.version_id,
            effective_channel_id,
            effective_upstream,
            Some(target_id),
        )
        .await
        .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        match repository::update_route_target(
            &mut transaction,
            alias_id,
            target_id,
            &RouteTargetUpdate {
                channel_id: request.channel_id,
                upstream_model: upstream_model.as_deref(),
                priority: request.priority.map(|value| value as i32),
                weight: request.weight.map(|value| value as i32),
                transform: request.transform.as_deref(),
                capabilities: capabilities.as_deref(),
                protocols: protocols.as_deref(),
            },
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) if is_foreign_key_violation(&error) => {
                return Err(DomainError::InvalidRequest)
            }
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.channel_id.is_some() {
            changed_fields.push("channel_id");
        }
        if upstream_model.is_some() {
            changed_fields.push("upstream_model");
        }
        if request.priority.is_some() {
            changed_fields.push("priority");
        }
        if request.weight.is_some() {
            changed_fields.push("weight");
        }
        if request.transform.is_some() {
            changed_fields.push("transform");
        }
        if capabilities.is_some() {
            changed_fields.push("capabilities");
        }
        if protocols.is_some() {
            changed_fields.push("protocols");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "route_target_updated",
            target_type: "route_target",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "alias_id": updated.alias_id,
                "version_id": updated.version_id,
                "version": &updated.version,
                "channel_id": updated.channel_id,
                "upstream_model": &updated.upstream_model,
                "priority": updated.priority,
                "weight": updated.weight,
                "transform": &updated.transform,
                "protocols": &updated.protocols,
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
        target_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_route_target(&mut transaction, alias_id, target_id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "route_target_deleted",
            target_type: "route_target",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "alias_id": current.alias_id,
                "version_id": current.version_id,
                "version": &current.version,
                "channel_id": current.channel_id,
                "upstream_model": &current.upstream_model,
                "protocols": &current.protocols,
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
