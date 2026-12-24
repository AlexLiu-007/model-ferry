use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::users::dto::{CreateUserRequest, UpdateUserRequest, UserListResponse};
use crate::modules::users::repository::{self, UserSummary};
use crate::modules::users::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub struct UsersService {
    pool: PgPool,
}

impl UsersService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        page: i64,
        page_size: i64,
        tenant_id: Option<Uuid>,
        status: Option<String>,
        keyword: Option<String>,
    ) -> Result<UserListResponse, DomainError> {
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
        let total = repository::count_users(
            &mut transaction,
            tenant_id,
            status.as_deref(),
            keyword.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_users(
            &mut transaction,
            tenant_id,
            status.as_deref(),
            keyword.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(UserListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<UserSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_user(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateUserRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<UserSummary, DomainError> {
        if !validation::email_is_valid(&request.email)
            || !validation::display_name_is_valid(&request.display_name)
        {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        repository::find_tenant_name(&mut transaction, request.tenant_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let created_id = match repository::insert_user(
            &mut transaction,
            request.tenant_id,
            &request.email,
            &request.display_name,
        )
        .await
        {
            Ok(Some(id)) => id,
            Ok(None) => return Err(DomainError::Conflict),
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let created = repository::find_user(&mut transaction, created_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let target_id = created.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "user_created",
            target_type: "user",
            target_id: Some(target_id),
            detail: json!({
                "email": &created.email,
                "tenant_id": &created.tenant_id,
                "display_name": &created.display_name,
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
        request: UpdateUserRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<UserSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(email) = &request.email {
            if !validation::email_is_valid(email) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(display_name) = &request.display_name {
            if !validation::display_name_is_valid(display_name) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        repository::find_user_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if let Some(email) = &request.email {
            if repository::email_exists_for_other_user(&mut transaction, target_id, email)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        match repository::update_user(
            &mut transaction,
            target_id,
            request.email.as_deref(),
            request.display_name.as_deref(),
            request.status.as_deref(),
        )
        .await
        {
            Ok(Some(_)) => {}
            Ok(None) => return Err(DomainError::NotFound),
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = repository::find_user(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.email.is_some() {
            changed_fields.push("email");
        }
        if request.display_name.is_some() {
            changed_fields.push("display_name");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let target_id_string = updated.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "user_updated",
            target_type: "user",
            target_id: Some(target_id_string),
            detail: json!({ "email": &updated.email, "changed_fields": changed_fields }),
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
        let target = repository::find_user_for_update(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if repository::user_referenced_by_ledger(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        repository::delete_user(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?;
        let target_id_string = target_id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "user_deleted",
            target_type: "user",
            target_id: Some(target_id_string),
            detail: json!({ "email": &target.email, "tenant_id": &target.tenant_id }),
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
