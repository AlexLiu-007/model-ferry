use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::DomainError;
use crate::modules::protocols::{
    mapping_protocol_code, protocol_is_valid, standard_mapping_protocol_is_valid,
};
use crate::modules::usage_mappings::dto::{
    ApplyTemplateRequest, ApplyTemplateResponse, ListUsageMappingsQuery, TemplatesResponse,
    UpdateUsageMappingRequest, UpsertUsageMappingRequest, UsageMappingListResponse,
};
use crate::modules::usage_mappings::repository::{self, UsageMappingSummary};
use crate::modules::usage_mappings::templates;
use crate::modules::usage_mappings::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";

fn normalize_protocol_code(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && protocol_is_valid(trimmed)).then_some(trimmed)
}

/// 协议模板仅允许 7 个官方标准协议（REQ-048）；厂商协议走 `mapping_protocol_code` 回退。
fn normalize_standard_protocol_code(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && standard_mapping_protocol_is_valid(trimmed)).then_some(trimmed)
}

pub struct UsageMappingsService {
    pool: PgPool,
}

impl UsageMappingsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListUsageMappingsQuery,
        alias_id: Option<Uuid>,
        page: i64,
        page_size: i64,
    ) -> Result<UsageMappingListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let protocol_code = query
            .protocol_code
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(code) = protocol_code {
            if normalize_protocol_code(code).is_none() {
                return Err(DomainError::InvalidRequest);
            }
        }
        let item_code = query
            .item_code
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_mappings(
            &mut transaction,
            protocol_code,
            alias_id,
            item_code.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_mappings(
            &mut transaction,
            protocol_code,
            alias_id,
            item_code.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(UsageMappingListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<UsageMappingSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_mapping(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn upsert(
        &self,
        actor_id: Uuid,
        request: UpsertUsageMappingRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(UsageMappingSummary, bool), DomainError> {
        let protocol_code = match request.protocol_code.as_deref() {
            Some(raw) => Some(
                normalize_standard_protocol_code(raw)
                    .ok_or(DomainError::InvalidRequest)?
                    .to_owned(),
            ),
            None => None,
        };
        if protocol_code.is_some() == request.alias_id.is_some() {
            return Err(DomainError::InvalidRequest);
        }
        let status = request
            .status
            .as_deref()
            .unwrap_or(DEFAULT_STATUS)
            .to_owned();
        if !validation::status_is_valid(&status) || !validation::config_is_valid(&request.config) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::item_exists(&mut transaction, &request.item_code)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(alias_id) = request.alias_id {
            if !repository::alias_exists(&mut transaction, alias_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::InvalidRequest);
            }
        }
        let existing_id = repository::find_existing_scope_id(
            &mut transaction,
            protocol_code.as_deref(),
            request.alias_id,
            &request.item_code,
        )
        .await
        .map_err(DomainError::internal)?;
        let mapping_id = repository::upsert_mapping(
            &mut transaction,
            protocol_code.as_deref(),
            request.alias_id,
            &request.item_code,
            &request.config,
            &status,
            actor_id,
        )
        .await
        .map_err(DomainError::internal)?;
        let saved = repository::find_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let scope = if protocol_code.is_some() {
            "protocol"
        } else {
            "alias"
        };
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "usage_mapping.upsert",
            target_type: "usage_mapping",
            target_id: Some(saved.id.to_string()),
            detail: json!({
                "scope": scope,
                "protocol_code": &saved.protocol_code,
                "alias_id": saved.alias_id,
                "item_code": &saved.item_code,
                "status": &saved.status,
                "created": existing_id.is_none(),
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok((saved, existing_id.is_none()))
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        mapping_id: Uuid,
        request: UpdateUsageMappingRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<UsageMappingSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(config) = &request.config {
            if !validation::config_is_valid(config) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::update_mapping(
            &mut transaction,
            mapping_id,
            request.config.as_ref(),
            request.status.as_deref(),
            actor_id,
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.config.is_some() {
            changed_fields.push("config");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "usage_mapping.upsert",
            target_type: "usage_mapping",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "protocol_code": &updated.protocol_code,
                "alias_id": updated.alias_id,
                "item_code": &updated.item_code,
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
        mapping_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_mapping(&mut transaction, mapping_id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "usage_mapping.delete",
            target_type: "usage_mapping",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "protocol_code": &current.protocol_code,
                "alias_id": current.alias_id,
                "item_code": &current.item_code,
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

    pub fn templates(&self) -> TemplatesResponse {
        TemplatesResponse {
            protocols: templates::builtin_templates(),
        }
    }

    pub async fn apply_template(
        &self,
        actor_id: Uuid,
        request: ApplyTemplateRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ApplyTemplateResponse, DomainError> {
        let protocol_code = match request.protocol_code.as_deref() {
            Some(raw) => normalize_protocol_code(raw).ok_or(DomainError::InvalidRequest)?,
            None => return Err(DomainError::InvalidRequest),
        };
        // 厂商协议通过回退表解析到 7 标准协议模板；协议模板作用域统一写入标准协议。
        let template =
            templates::find_template(protocol_code).ok_or(DomainError::InvalidRequest)?;
        let mapped_protocol =
            mapping_protocol_code(protocol_code).ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if let Some(alias_id) = request.alias_id {
            if !repository::alias_exists(&mut transaction, alias_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::InvalidRequest);
            }
        }
        let scope_protocol = request.alias_id.is_none().then_some(mapped_protocol);
        let mut applied = 0usize;
        for template_item in &template.items {
            repository::upsert_mapping(
                &mut transaction,
                scope_protocol,
                request.alias_id,
                template_item.item_code,
                &template_item.config,
                DEFAULT_STATUS,
                actor_id,
            )
            .await
            .map_err(DomainError::internal)?;
            applied += 1;
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "usage_mapping.apply_template",
            target_type: "usage_mapping",
            target_id: request.alias_id.map(|id| id.to_string()),
            detail: json!({
                "protocol_code": template.protocol_code,
                "requested_protocol": protocol_code,
                "alias_id": request.alias_id,
                "applied": applied,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ApplyTemplateResponse {
            applied,
            protocol_code: template.protocol_code.to_owned(),
        })
    }
}
