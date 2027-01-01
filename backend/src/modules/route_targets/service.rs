use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::modules::model_versions::repository as version_repository;
use crate::modules::protocols::DEFAULT_PROTOCOL;
use crate::modules::route_targets::dto::{
    BatchReplaceRouteTargetsRequest, CreateRouteTargetRequest, ListRouteTargetsQuery,
    RouteTargetGlobalListResponse, RouteTargetListResponse, UpdateRouteTargetRequest,
};
use crate::modules::route_targets::repository::{
    self, NewRouteTarget, RouteTargetSummary, RouteTargetUpdate,
};
use crate::modules::route_targets::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_PRIORITY: i64 = 100;
const DEFAULT_WEIGHT: i64 = 1;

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
        let protocols = match request.protocols.as_deref() {
            Some(values) => {
                validation::normalize_protocols(values).ok_or(DomainError::InvalidRequest)?
            }
            None => vec![DEFAULT_PROTOCOL.to_owned()],
        };
        let normalize_targets = request.normalize_targets.unwrap_or_default();
        if !validation::normalize_targets_are_valid(&normalize_targets, &protocols) {
            return Err(DomainError::InvalidRequest);
        }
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
                is_canary: request.is_canary.unwrap_or(false),
                protocols: &protocols,
                normalize_targets: &normalize_targets,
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
                "is_canary": created.is_canary,
                "protocols": &created.protocols,
                "normalize_targets": &created.normalize_targets,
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
        let protocols = match request.protocols.as_deref() {
            Some(values) => {
                Some(validation::normalize_protocols(values).ok_or(DomainError::InvalidRequest)?)
            }
            None => None,
        };
        let normalize_targets = request.normalize_targets;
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
        let effective_protocols = protocols.as_deref().unwrap_or(&current.protocols);
        let effective_normalize_targets = normalize_targets
            .as_ref()
            .unwrap_or(&current.normalize_targets);
        if !validation::normalize_targets_are_valid(
            effective_normalize_targets,
            effective_protocols,
        ) {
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
                is_canary: request.is_canary,
                protocols: protocols.as_deref(),
                normalize_targets: normalize_targets.as_ref(),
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
        if protocols.is_some() {
            changed_fields.push("protocols");
        }
        if normalize_targets.is_some() {
            changed_fields.push("normalize_targets");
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
                "is_canary": updated.is_canary,
                "protocols": &updated.protocols,
                "normalize_targets": &updated.normalize_targets,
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

    pub async fn batch_replace(
        &self,
        actor_id: Uuid,
        alias_id: Uuid,
        request: BatchReplaceRouteTargetsRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<RouteTargetListResponse, DomainError> {
        struct PreparedTarget {
            id: Option<Uuid>,
            channel_id: Uuid,
            upstream_model: String,
            priority: i32,
            weight: i32,
            is_canary: bool,
            protocols: Vec<String>,
            normalize_targets: BTreeMap<String, String>,
        }

        let mut prepared: Vec<PreparedTarget> = Vec::with_capacity(request.targets.len());
        let mut seen_ids: HashSet<Uuid> = HashSet::new();
        let mut seen_unique: HashSet<(Uuid, String)> = HashSet::new();
        for target in request.targets {
            if let Some(id) = target.id {
                if !seen_ids.insert(id) {
                    return Err(DomainError::InvalidRequest);
                }
            }
            let upstream_model = target.upstream_model.trim().to_owned();
            if !validation::upstream_model_is_valid(&upstream_model) {
                return Err(DomainError::InvalidRequest);
            }
            if !validation::priority_is_valid(target.priority)
                || !validation::weight_is_valid(target.weight)
            {
                return Err(DomainError::InvalidRequest);
            }
            let protocols = validation::normalize_protocols(&target.protocols)
                .ok_or(DomainError::InvalidRequest)?;
            let normalize_targets = target.normalize_targets.unwrap_or_default();
            if !validation::normalize_targets_are_valid(&normalize_targets, &protocols) {
                return Err(DomainError::InvalidRequest);
            }
            if !seen_unique.insert((target.channel_id, upstream_model.to_lowercase())) {
                return Err(DomainError::Conflict);
            }
            prepared.push(PreparedTarget {
                id: target.id,
                channel_id: target.channel_id,
                upstream_model,
                priority: target.priority as i32,
                weight: target.weight as i32,
                is_canary: target.is_canary,
                protocols,
                normalize_targets,
            });
        }

        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut transaction, alias_id)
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
        repository::lock_route_targets(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?;
        let existing = repository::list_route_targets(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?;
        let existing_map: HashMap<Uuid, RouteTargetSummary> = existing
            .into_iter()
            .map(|target| (target.id, target))
            .collect();
        for target in &prepared {
            if let Some(id) = target.id {
                if !existing_map.contains_key(&id) {
                    return Err(DomainError::NotFound);
                }
            }
        }
        for target in &prepared {
            if !repository::channel_exists(&mut transaction, target.channel_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::InvalidRequest);
            }
        }

        let kept_ids: HashSet<Uuid> = prepared.iter().filter_map(|target| target.id).collect();
        let mut deleted_ids: Vec<Uuid> = existing_map
            .keys()
            .filter(|id| !kept_ids.contains(id))
            .copied()
            .collect();
        deleted_ids.sort();
        for id in &deleted_ids {
            repository::delete_route_target(&mut transaction, alias_id, *id)
                .await
                .map_err(DomainError::internal)?;
        }

        let mut created_ids: Vec<Uuid> = Vec::new();
        let mut updated_ids: Vec<Uuid> = Vec::new();
        for target in &prepared {
            match target.id {
                Some(id) => {
                    match repository::update_route_target(
                        &mut transaction,
                        alias_id,
                        id,
                        &RouteTargetUpdate {
                            channel_id: Some(target.channel_id),
                            upstream_model: Some(&target.upstream_model),
                            priority: Some(target.priority),
                            weight: Some(target.weight),
                            is_canary: Some(target.is_canary),
                            protocols: Some(&target.protocols),
                            normalize_targets: Some(&target.normalize_targets),
                        },
                    )
                    .await
                    {
                        Ok(()) => {}
                        Err(error) if is_unique_violation(&error) => {
                            return Err(DomainError::Conflict)
                        }
                        Err(error) if is_foreign_key_violation(&error) => {
                            return Err(DomainError::InvalidRequest)
                        }
                        Err(error) => return Err(DomainError::internal(error)),
                    }
                    updated_ids.push(id);
                }
                None => {
                    let id = match repository::insert_route_target(
                        &mut transaction,
                        &NewRouteTarget {
                            alias_id,
                            version_id,
                            channel_id: target.channel_id,
                            upstream_model: &target.upstream_model,
                            priority: target.priority,
                            weight: target.weight,
                            is_canary: target.is_canary,
                            protocols: &target.protocols,
                            normalize_targets: &target.normalize_targets,
                        },
                    )
                    .await
                    {
                        Ok(id) => id,
                        Err(error) if is_unique_violation(&error) => {
                            return Err(DomainError::Conflict)
                        }
                        Err(error) if is_foreign_key_violation(&error) => {
                            return Err(DomainError::InvalidRequest)
                        }
                        Err(error) => return Err(DomainError::internal(error)),
                    };
                    created_ids.push(id);
                }
            }
        }

        let items = repository::list_route_targets(&mut transaction, alias_id, version_id)
            .await
            .map_err(DomainError::internal)?;
        let version = items
            .first()
            .map(|item| item.version.clone())
            .or_else(|| {
                existing_map
                    .values()
                    .next()
                    .map(|target| target.version.clone())
            })
            .unwrap_or_default();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "route_target_batch_replaced",
            target_type: "route_target",
            target_id: Some(alias_id.to_string()),
            detail: json!({
                "alias_id": alias_id,
                "version_id": version_id,
                "version": version,
                "created_ids": created_ids,
                "updated_ids": updated_ids,
                "deleted_ids": deleted_ids,
                "total": items.len(),
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(RouteTargetListResponse { items })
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
                "normalize_targets": &current.normalize_targets,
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
