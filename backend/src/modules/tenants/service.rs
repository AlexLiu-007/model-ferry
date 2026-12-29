use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::tenants::dto::{
    CreateTenantRequest, DisabledUsersResponse, TenantListResponse, TenantTreeItem,
    TenantTreeResponse, UpdateTenantRequest,
};
use crate::modules::tenants::repository::{self, NewTenant, TenantSummary};
use crate::modules::tenants::validation;
use crate::modules::users::repository as users_repository;
use crate::state::AppState;
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TenantStatusChange {
    DisableCascade,
    EnableRestore,
    Unchanged,
}

pub fn classify_status_change(current: &str, next: Option<&str>) -> TenantStatusChange {
    match next {
        Some("disabled") if current != "disabled" => TenantStatusChange::DisableCascade,
        Some("active") if current == "disabled" => TenantStatusChange::EnableRestore,
        _ => TenantStatusChange::Unchanged,
    }
}

pub fn normalize_restore_ids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

pub fn users_restored_detail(user_ids: &[Uuid], restored: u64) -> Value {
    json!({
        "user_ids": user_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
        "restored": restored,
    })
}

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

    pub async fn list_tree(
        &self,
        page: i64,
        page_size: i64,
        keyword: Option<String>,
        status: Option<String>,
    ) -> Result<TenantTreeResponse, DomainError> {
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
        let tenants = repository::list_tenants(
            &mut transaction,
            keyword.as_deref(),
            status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        let tenant_ids: Vec<Uuid> = tenants.iter().map(|tenant| tenant.id).collect();
        let users = users_repository::list_users_for_tenants(&mut transaction, &tenant_ids)
            .await
            .map_err(DomainError::internal)?;
        let mut users_by_tenant: HashMap<Uuid, Vec<_>> = HashMap::with_capacity(tenants.len());
        for user in users {
            users_by_tenant
                .entry(user.tenant_id)
                .or_default()
                .push(user);
        }
        let items = tenants
            .into_iter()
            .map(|tenant| {
                let users = users_by_tenant.remove(&tenant.id).unwrap_or_default();
                TenantTreeItem { tenant, users }
            })
            .collect();
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(TenantTreeResponse {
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

    pub async fn disabled_users(
        &self,
        tenant_id: Uuid,
    ) -> Result<DisabledUsersResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_tenant(&mut connection, tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let items = repository::list_disabled_users(&mut connection, tenant_id)
            .await
            .map_err(DomainError::internal)?;
        Ok(DisabledUsersResponse { items })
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
        if let Some(Some(limit)) = request.rpm_limit {
            if !crate::modules::virtual_keys::validation::rpm_limit_is_valid(limit) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(Some(limit)) = request.tpm_limit {
            if !crate::modules::virtual_keys::validation::tpm_limit_is_valid(limit) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let current = repository::find_tenant_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let transition = classify_status_change(&current.status, request.status.as_deref());
        let restore_ids = request
            .restore_user_ids
            .as_deref()
            .map(normalize_restore_ids)
            .unwrap_or_default();
        if transition == TenantStatusChange::EnableRestore && !restore_ids.is_empty() {
            let matched =
                repository::count_tenant_users_by_ids(&mut transaction, target_id, &restore_ids)
                    .await
                    .map_err(DomainError::internal)?;
            if matched != restore_ids.len() as i64 {
                return Err(DomainError::InvalidRequest);
            }
        }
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
            rpm_limit: request.rpm_limit,
            tpm_limit: request.tpm_limit,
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
        if request.restore_user_ids.is_some() {
            changed_fields.push("restore_user_ids");
        }
        if request.rpm_limit.is_some() {
            changed_fields.push("rpm_limit");
        }
        if request.tpm_limit.is_some() {
            changed_fields.push("tpm_limit");
        }
        let target_id_string = updated.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "tenant_updated",
            target_type: "tenant",
            target_id: Some(target_id_string.clone()),
            detail: json!({ "name": &updated.name, "slug": &updated.slug, "changed_fields": changed_fields }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        match transition {
            TenantStatusChange::DisableCascade => {
                let cascaded_users = repository::disable_active_users(&mut transaction, target_id)
                    .await
                    .map_err(DomainError::internal)?;
                let cascade_audit = AuditEntry {
                    actor_type: "admin",
                    actor_id: Some(actor_id),
                    action: "tenant_disabled",
                    target_type: "tenant",
                    target_id: Some(target_id_string.clone()),
                    detail: json!({
                        "slug": &updated.slug,
                        "cascaded_users": cascaded_users,
                    }),
                    request_id: Some(request_id),
                    ip_address: client_ip,
                };
                insert_audit_on(&mut transaction, &cascade_audit)
                    .await
                    .map_err(DomainError::internal)?;
            }
            TenantStatusChange::EnableRestore => {
                let enable_audit = AuditEntry {
                    actor_type: "admin",
                    actor_id: Some(actor_id),
                    action: "tenant_enabled",
                    target_type: "tenant",
                    target_id: Some(target_id_string.clone()),
                    detail: json!({ "slug": &updated.slug }),
                    request_id: Some(request_id),
                    ip_address: client_ip,
                };
                insert_audit_on(&mut transaction, &enable_audit)
                    .await
                    .map_err(DomainError::internal)?;
                if !restore_ids.is_empty() {
                    let restored = repository::restore_disabled_users(
                        &mut transaction,
                        target_id,
                        &restore_ids,
                    )
                    .await
                    .map_err(DomainError::internal)?;
                    let restore_audit = AuditEntry {
                        actor_type: "admin",
                        actor_id: Some(actor_id),
                        action: "users_restored",
                        target_type: "tenant",
                        target_id: Some(target_id_string.clone()),
                        detail: users_restored_detail(&restore_ids, restored),
                        request_id: Some(request_id),
                        ip_address: client_ip,
                    };
                    insert_audit_on(&mut transaction, &restore_audit)
                        .await
                        .map_err(DomainError::internal)?;
                }
            }
            TenantStatusChange::Unchanged => {}
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_status_transitions() {
        assert_eq!(
            classify_status_change("active", Some("disabled")),
            TenantStatusChange::DisableCascade
        );
        assert_eq!(
            classify_status_change("disabled", Some("active")),
            TenantStatusChange::EnableRestore
        );
        assert_eq!(
            classify_status_change("disabled", Some("disabled")),
            TenantStatusChange::Unchanged
        );
        assert_eq!(
            classify_status_change("active", Some("active")),
            TenantStatusChange::Unchanged
        );
        assert_eq!(
            classify_status_change("disabled", None),
            TenantStatusChange::Unchanged
        );
    }

    #[test]
    fn normalizes_restore_ids_dedup_and_order() {
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        assert!(normalize_restore_ids(&[]).is_empty());
        assert_eq!(
            normalize_restore_ids(&[first, second, first, first, second]),
            vec![first, second]
        );
    }

    #[test]
    fn builds_users_restored_audit_detail() {
        let first = Uuid::from_u128(7);
        let second = Uuid::from_u128(9);
        assert_eq!(
            users_restored_detail(&[first, second], 1),
            json!({
                "user_ids": [first.to_string(), second.to_string()],
                "restored": 1,
            })
        );
    }

    #[test]
    fn update_request_has_fields_including_restore_ids() {
        let empty = UpdateTenantRequest {
            name: None,
            slug: None,
            contact_email: None,
            contact_phone: None,
            remark: None,
            status: None,
            restore_user_ids: None,
            rpm_limit: None,
            tpm_limit: None,
        };
        assert!(!empty.has_fields());

        let restore_only = UpdateTenantRequest {
            restore_user_ids: Some(vec![]),
            ..empty
        };
        assert!(restore_only.has_fields());
    }
}
