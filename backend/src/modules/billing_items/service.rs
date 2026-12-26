use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::billing_items::dto::{
    BillingItemListResponse, CreateBillingItemRequest, ListBillingItemsQuery,
    UpdateBillingItemRequest,
};
use crate::modules::billing_items::repository::{
    self, BillingItem, BillingItemUpdate, NewBillingItem,
};
use crate::modules::billing_items::validation;
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";

pub struct BillingItemsService {
    pool: PgPool,
}

impl BillingItemsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListBillingItemsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<BillingItemListResponse, DomainError> {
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
        let total = repository::count_items(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_items(
            &mut transaction,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(BillingItemListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<BillingItem, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_item(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateBillingItemRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<BillingItem, DomainError> {
        let name = request.name.trim().to_owned();
        let description = request.description.unwrap_or_default();
        let status = request
            .status
            .as_deref()
            .unwrap_or(DEFAULT_STATUS)
            .to_owned();
        if !validation::code_is_valid(&request.code)
            || !validation::name_is_valid(&name)
            || !validation::unit_is_valid(&request.unit)
            || !validation::category_is_valid(&request.category)
            || !validation::description_is_valid(&description)
            || !validation::status_is_valid(&status)
        {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::code_exists(&mut transaction, &request.code)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = match repository::insert_item(
            &mut transaction,
            &NewBillingItem {
                code: &request.code,
                name: &name,
                unit: &request.unit,
                category: &request.category,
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
            action: "billing_item.create",
            target_type: "billing_item",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "code": &created.code,
                "name": &created.name,
                "unit": &created.unit,
                "category": &created.category,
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
        item_id: Uuid,
        request: UpdateBillingItemRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<BillingItem, DomainError> {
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
        if let Some(unit) = &request.unit {
            if !validation::unit_is_valid(unit) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(category) = &request.category {
            if !validation::category_is_valid(category) {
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
        if !repository::lock_item(&mut transaction, item_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::update_item(
            &mut transaction,
            item_id,
            &BillingItemUpdate {
                name: name.as_deref(),
                unit: request.unit.as_deref(),
                category: request.category.as_deref(),
                description: request.description.as_deref(),
                status: request.status.as_deref(),
            },
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_item(&mut transaction, item_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.unit.is_some() {
            changed_fields.push("unit");
        }
        if request.category.is_some() {
            changed_fields.push("category");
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
            action: "billing_item.update",
            target_type: "billing_item",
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
        item_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_item(&mut transaction, item_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_item(&mut transaction, item_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let (mapping_refs, price_refs) =
            repository::reference_counts(&mut transaction, &current.code)
                .await
                .map_err(DomainError::internal)?;
        if mapping_refs > 0 || price_refs > 0 {
            return Err(DomainError::Conflict);
        }
        match repository::delete_item(&mut transaction, item_id).await {
            Ok(_) => {}
            Err(error) if is_foreign_key_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "billing_item.delete",
            target_type: "billing_item",
            target_id: Some(current.id.to_string()),
            detail: json!({"code": &current.code, "name": &current.name}),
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
