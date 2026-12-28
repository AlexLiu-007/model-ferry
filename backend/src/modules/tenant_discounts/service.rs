use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::tenant_discounts::dto::{
    CreateTenantDiscountBatchRequest, CreateTenantDiscountRequest, ListTenantDiscountsQuery,
    TenantDiscountListResponse, UpdateTenantDiscountRequest,
};
use crate::modules::tenant_discounts::repository::{
    self, NewTenantDiscount, TenantDiscountScope, TenantDiscountSummary,
};
use crate::modules::tenant_discounts::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

pub struct TenantDiscountsService {
    pool: PgPool,
}

impl TenantDiscountsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListTenantDiscountsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<TenantDiscountListResponse, DomainError> {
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
        let total = repository::count_tenant_discounts(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_tenant_discounts(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(TenantDiscountListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<TenantDiscountSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_tenant_discount(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateTenantDiscountRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantDiscountSummary, DomainError> {
        if !validation::discount_bp_is_valid(request.discount_bp) {
            return Err(DomainError::InvalidRequest);
        }
        let status = request
            .status
            .unwrap_or_else(|| validation::DEFAULT_STATUS.to_owned());
        if !validation::status_is_valid(&status) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        validate_scope(
            &mut transaction,
            request.tenant_id,
            request.alias_id,
            request.channel_id,
            request.channel_key_id,
        )
        .await?;
        let id = match repository::insert_tenant_discount(
            &mut transaction,
            &NewTenantDiscount {
                tenant_id: request.tenant_id,
                alias_id: request.alias_id,
                channel_id: request.channel_id,
                channel_key_id: request.channel_key_id,
                discount_bp: request.discount_bp as i32,
                status: status.clone(),
            },
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let created = repository::find_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_discount_created",
            target_type: "tenant_discount",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "tenant_id": created.tenant_id,
                "tenant_name": &created.tenant_name,
                "alias_id": created.alias_id,
                "model_name": &created.model_name,
                "channel_id": created.channel_id,
                "channel_key_id": created.channel_key_id,
                "discount_bp": created.discount_bp,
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

    pub async fn create_batch(
        &self,
        actor_id: Uuid,
        request: CreateTenantDiscountBatchRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<Vec<TenantDiscountSummary>, DomainError> {
        if request.alias_ids.is_empty() || !validation::discount_bp_is_valid(request.discount_bp) {
            return Err(DomainError::InvalidRequest);
        }
        let status = request
            .status
            .unwrap_or_else(|| validation::DEFAULT_STATUS.to_owned());
        if !validation::status_is_valid(&status) {
            return Err(DomainError::InvalidRequest);
        }
        let mut alias_ids = Vec::with_capacity(request.alias_ids.len());
        for alias_id in request.alias_ids {
            if !alias_ids.contains(&alias_id) {
                alias_ids.push(alias_id);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let mut created = Vec::with_capacity(alias_ids.len());
        for alias_id in &alias_ids {
            validate_scope(
                &mut transaction,
                request.tenant_id,
                *alias_id,
                request.channel_id,
                request.channel_key_id,
            )
            .await?;
            let id = match repository::insert_tenant_discount(
                &mut transaction,
                &NewTenantDiscount {
                    tenant_id: request.tenant_id,
                    alias_id: *alias_id,
                    channel_id: request.channel_id,
                    channel_key_id: request.channel_key_id,
                    discount_bp: request.discount_bp as i32,
                    status: status.clone(),
                },
            )
            .await
            {
                Ok(id) => id,
                Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
                Err(error) => return Err(DomainError::internal(error)),
            };
            let summary = repository::find_tenant_discount(&mut transaction, id)
                .await
                .map_err(DomainError::internal)?
                .ok_or(DomainError::NotFound)?;
            created.push(summary);
        }
        let tenant_name = created
            .first()
            .map(|item| item.tenant_name.clone())
            .unwrap_or_default();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_discount_batch_created",
            target_type: "tenant_discount",
            target_id: Some(request.tenant_id.to_string()),
            detail: json!({
                "tenant_id": request.tenant_id,
                "tenant_name": tenant_name,
                "alias_ids": alias_ids,
                "model_names": created.iter().map(|item| item.model_name.clone()).collect::<Vec<_>>(),
                "channel_id": request.channel_id,
                "channel_key_id": request.channel_key_id,
                "discount_bp": request.discount_bp,
                "status": status,
                "count": created.len(),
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
        request: UpdateTenantDiscountRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantDiscountSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(discount_bp) = request.discount_bp {
            if !validation::discount_bp_is_valid(discount_bp) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = request.status.as_deref() {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let tenant_id = request.tenant_id.unwrap_or(current.tenant_id);
        let alias_id = request.alias_id.unwrap_or(current.alias_id);
        let channel_id = match request.channel_id {
            Some(value) => value,
            None => current.channel_id,
        };
        let mut channel_key_id = match request.channel_key_id {
            Some(value) => value,
            None => current.channel_key_id,
        };
        if channel_id.is_none() {
            channel_key_id = None;
        }
        let discount_bp = request.discount_bp.unwrap_or(current.discount_bp as i64);
        let status = request
            .status
            .clone()
            .unwrap_or_else(|| current.status.clone());
        validate_scope(
            &mut transaction,
            tenant_id,
            alias_id,
            channel_id,
            channel_key_id,
        )
        .await?;
        match repository::update_tenant_discount(
            &mut transaction,
            id,
            &TenantDiscountScope {
                tenant_id,
                alias_id,
                channel_id,
                channel_key_id,
                discount_bp: discount_bp as i32,
                status: status.clone(),
            },
        )
        .await
        {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_tenant_discount(&mut transaction, id)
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
        if request.channel_id.is_some() {
            changed_fields.push("channel_id");
        }
        if request.channel_key_id.is_some() {
            changed_fields.push("channel_key_id");
        }
        if request.discount_bp.is_some() {
            changed_fields.push("discount_bp");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_discount_updated",
            target_type: "tenant_discount",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "tenant_id": updated.tenant_id,
                "tenant_name": &updated.tenant_name,
                "alias_id": updated.alias_id,
                "model_name": &updated.model_name,
                "channel_id": updated.channel_id,
                "channel_key_id": updated.channel_key_id,
                "discount_bp": updated.discount_bp,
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
        id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_tenant_discount(&mut transaction, id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_discount_deleted",
            target_type: "tenant_discount",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "tenant_id": current.tenant_id,
                "tenant_name": &current.tenant_name,
                "alias_id": current.alias_id,
                "model_name": &current.model_name,
                "channel_id": current.channel_id,
                "channel_key_id": current.channel_key_id,
                "discount_bp": current.discount_bp,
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
    alias_id: Uuid,
    channel_id: Option<Uuid>,
    channel_key_id: Option<Uuid>,
) -> Result<(), DomainError> {
    if !repository::tenant_exists(connection, tenant_id)
        .await
        .map_err(DomainError::internal)?
    {
        return Err(DomainError::InvalidRequest);
    }
    if !repository::alias_exists(connection, alias_id)
        .await
        .map_err(DomainError::internal)?
    {
        return Err(DomainError::InvalidRequest);
    }
    if channel_key_id.is_some() && channel_id.is_none() {
        return Err(DomainError::InvalidRequest);
    }
    if let Some(channel_id) = channel_id {
        if !repository::channel_exists(connection, channel_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(key_id) = channel_key_id {
            if !repository::channel_key_matches(connection, channel_id, key_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::InvalidRequest);
            }
        }
    }
    Ok(())
}
