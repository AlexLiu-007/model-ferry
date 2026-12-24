use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::tenants::dto::{CreateTenantRequest, TenantListResponse, UpdateTenantRequest};
use crate::modules::tenants::repository::{self, NewTenant, TenantSummary};
use crate::modules::tenants::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

pub async fn insert_tenant_with_wallet(
    connection: &mut PgConnection,
    name: &str,
    slug: &str,
    contact_email: Option<&str>,
    contact_phone: Option<&str>,
    remark: &str,
) -> Result<TenantSummary, DomainError> {
    let new_tenant = NewTenant {
        name,
        slug,
        contact_email,
        contact_phone,
        remark,
    };
    let created = match repository::insert_tenant(connection, &new_tenant).await {
        Ok(created) => created,
        Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
        Err(error) => return Err(DomainError::internal(error)),
    };
    repository::insert_wallet(connection, created.id)
        .await
        .map_err(DomainError::internal)?;
    Ok(created)
}

pub struct TenantsService {
    pool: PgPool,
}

impl TenantsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        page: i64,
        page_size: i64,
        keyword: Option<String>,
        status: Option<String>,
    ) -> Result<TenantListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(value) = status.as_deref() {
            if !validation::status_is_valid(value) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let keyword = keyword
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total =
            repository::count_tenants(&mut transaction, keyword.as_deref(), status.as_deref())
                .await
                .map_err(DomainError::internal)?;
        let items = repository::list_tenants(
            &mut transaction,
            keyword.as_deref(),
            status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(TenantListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<TenantSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_tenant(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateTenantRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantSummary, DomainError> {
        let remark = request.remark.unwrap_or_default();
        if !validation::name_is_valid(&request.name)
            || !validation::slug_is_valid(&request.slug)
            || !validation::contact_email_is_valid(request.contact_email.as_deref())
            || !validation::contact_phone_is_valid(request.contact_phone.as_deref())
            || !validation::remark_is_valid(&remark)
        {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if repository::slug_exists_for_other_tenant(&mut transaction, None, &request.slug)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = insert_tenant_with_wallet(
            &mut transaction,
            &request.name,
            &request.slug,
            request.contact_email.as_deref(),
            request.contact_phone.as_deref(),
            &remark,
        )
        .await?;
        let target_id = created.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_created",
            target_type: "tenant",
            target_id: Some(target_id),
            detail: json!({ "name": &created.name, "slug": &created.slug }),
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
        request: UpdateTenantRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<TenantSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(name) = &request.name {
            if !validation::name_is_valid(name) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(slug) = &request.slug {
            if !validation::slug_is_valid(slug) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if !validation::contact_email_is_valid(request.contact_email.as_deref())
            || !validation::contact_phone_is_valid(request.contact_phone.as_deref())
        {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(remark) = &request.remark {
            if !validation::remark_is_valid(remark) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        repository::find_tenant_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if let Some(slug) = &request.slug {
            if repository::slug_exists_for_other_tenant(&mut transaction, Some(target_id), slug)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        let update = repository::TenantUpdate {
            name: request.name.as_deref(),
            slug: request.slug.as_deref(),
            contact_email: request.contact_email.as_deref(),
            contact_phone: request.contact_phone.as_deref(),
            remark: request.remark.as_deref(),
            status: request.status.as_deref(),
        };
        let updated = match repository::update_tenant(&mut transaction, target_id, &update).await {
            Ok(updated) => updated,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let mut changed_fields = Vec::new();
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.slug.is_some() {
            changed_fields.push("slug");
        }
        if request.contact_email.is_some() {
            changed_fields.push("contact_email");
        }
        if request.contact_phone.is_some() {
            changed_fields.push("contact_phone");
        }
        if request.remark.is_some() {
            changed_fields.push("remark");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let target_id_string = updated.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_updated",
            target_type: "tenant",
            target_id: Some(target_id_string),
            detail: json!({ "name": &updated.name, "slug": &updated.slug, "changed_fields": changed_fields }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        let refreshed = repository::find_tenant(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .unwrap_or(updated);
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(refreshed)
    }

    pub async fn delete(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let target = repository::find_tenant_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if repository::tenant_has_dependencies(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        repository::delete_wallet(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        repository::delete_tenant(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        let target_id_string = target_id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_deleted",
            target_type: "tenant",
            target_id: Some(target_id_string),
            detail: json!({ "name": &target.name, "slug": &target.slug }),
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
