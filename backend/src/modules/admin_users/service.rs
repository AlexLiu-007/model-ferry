use crate::modules::admin_users::dto::{
    AdminUserListResponse, CreateAdminUserRequest, UpdateAdminUserRequest,
};
use crate::modules::admin_users::error::AdminUsersError;
use crate::modules::admin_users::repository::{self, AdminUserSummary, NewAdminUser};
use crate::modules::admin_users::validation;
use crate::modules::auth::credential::{
    self, CredentialEnvelope, CredentialKeys, CredentialPurpose,
};
use crate::modules::auth::password::{hash_password, verify_password};
use crate::modules::auth::policy;
use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::auth::service::AuthenticatedAdmin;
use crate::state::AppState;
use serde::de::DeserializeOwned;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::sync::Arc;
use uuid::Uuid;

pub struct AdminUsersService {
    pool: PgPool,
    credentials: Arc<CredentialKeys>,
}

impl AdminUsersService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            credentials: Arc::clone(&state.credentials),
        }
    }

    pub async fn decrypt_credential<T: DeserializeOwned>(
        &self,
        purpose: CredentialPurpose,
        envelope: &CredentialEnvelope,
    ) -> Result<T, AdminUsersError> {
        credential::decrypt_request(&self.pool, &self.credentials, purpose, envelope)
            .await
            .map_err(AdminUsersError::from)
    }

    pub async fn list(
        &self,
        page: i64,
        page_size: i64,
        keyword: Option<String>,
    ) -> Result<AdminUserListResponse, AdminUsersError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(AdminUsersError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(AdminUsersError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(AdminUsersError::internal)?;
        let keyword = keyword.as_deref();
        let total = repository::count_admin_users(&mut transaction, keyword)
            .await
            .map_err(AdminUsersError::internal)?;
        let items = repository::list_admin_users(&mut transaction, keyword, page_size, offset)
            .await
            .map_err(AdminUsersError::internal)?;
        transaction
            .commit()
            .await
            .map_err(AdminUsersError::internal)?;
        Ok(AdminUserListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateAdminUserRequest,
        password: String,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<AdminUserSummary, AdminUsersError> {
        let CreateAdminUserRequest {
            username,
            email,
            display_name,
            role,
            credential: _,
        } = request;
        if !validation::username_is_valid(&username)
            || validation::is_built_in_admin(&username)
            || !validation::email_is_valid(&email)
            || !validation::display_name_is_valid(&display_name)
            || !validation::password_is_valid(&password)
            || !validation::role_is_valid(&role)
        {
            return Err(AdminUsersError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(password).await?;
        let mut transaction = self.pool.begin().await.map_err(AdminUsersError::internal)?;
        if repository::username_or_email_exists(&mut transaction, &username, &email)
            .await
            .map_err(AdminUsersError::internal)?
        {
            return Err(AdminUsersError::Conflict);
        }
        let new_user = NewAdminUser {
            username: &username,
            email: &email,
            display_name: &display_name,
            role: &role,
            password_hash: &password_hash,
        };
        let created = match repository::insert_admin_user(&mut transaction, &new_user).await {
            Ok(created) => created,
            Err(error) if repository::is_unique_violation(&error) => {
                return Err(AdminUsersError::Conflict);
            }
            Err(error) => return Err(AdminUsersError::internal(error)),
        };
        let target_id = created.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "admin_user_created",
            target_type: "admin_user",
            target_id: Some(target_id),
            detail: json!({ "username": &created.username, "role": &created.role }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(AdminUsersError::internal)?;
        transaction
            .commit()
            .await
            .map_err(AdminUsersError::internal)?;
        Ok(created)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request: UpdateAdminUserRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<AdminUserSummary, AdminUsersError> {
        if !request.has_fields() {
            return Err(AdminUsersError::InvalidRequest);
        }
        if let Some(display_name) = &request.display_name {
            if !validation::display_name_is_valid(display_name) {
                return Err(AdminUsersError::InvalidRequest);
            }
        }
        if let Some(email) = &request.email {
            if !validation::email_is_valid(email) {
                return Err(AdminUsersError::InvalidRequest);
            }
        }
        if let Some(role) = &request.role {
            if !validation::role_is_valid(role) {
                return Err(AdminUsersError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(AdminUsersError::InvalidRequest);
            }
        }
        if validation::modifies_own_role_or_status(
            actor_id,
            target_id,
            request.role.as_deref(),
            request.status.as_deref(),
        ) {
            return Err(AdminUsersError::CannotModifySelf);
        }
        let mut transaction = self.pool.begin().await.map_err(AdminUsersError::internal)?;
        let target = repository::find_admin_user_for_update(&mut transaction, target_id)
            .await
            .map_err(AdminUsersError::internal)?
            .ok_or(AdminUsersError::NotFound)?;
        if validation::is_built_in_admin(&target.username) {
            return Err(AdminUsersError::NotFound);
        }
        if let Some(email) = &request.email {
            if repository::email_exists_for_other_user(&mut transaction, target_id, email)
                .await
                .map_err(AdminUsersError::internal)?
            {
                return Err(AdminUsersError::Conflict);
            }
        }
        let updated = match repository::update_admin_user(
            &mut transaction,
            target_id,
            request.display_name.as_deref(),
            request.email.as_deref(),
            request.role.as_deref(),
            request.status.as_deref(),
        )
        .await
        {
            Ok(updated) => updated,
            Err(error) if repository::is_unique_violation(&error) => {
                return Err(AdminUsersError::Conflict);
            }
            Err(error) => return Err(AdminUsersError::internal(error)),
        };
        if request.status.as_deref() == Some(validation::DISABLED_STATUS) {
            repository::revoke_all_sessions(&mut transaction, target_id)
                .await
                .map_err(AdminUsersError::internal)?;
        }
        let mut changed_fields = Vec::new();
        if request.display_name.is_some() {
            changed_fields.push("display_name");
        }
        if request.email.is_some() {
            changed_fields.push("email");
        }
        if request.role.is_some() {
            changed_fields.push("role");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        let target_id_string = updated.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "admin_user_updated",
            target_type: "admin_user",
            target_id: Some(target_id_string),
            detail: json!({
                "username": &updated.username,
                "changed_fields": changed_fields,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(AdminUsersError::internal)?;
        transaction
            .commit()
            .await
            .map_err(AdminUsersError::internal)?;
        Ok(updated)
    }

    pub async fn reset_password(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        new_password: String,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), AdminUsersError> {
        if !validation::password_is_valid(&new_password) {
            return Err(AdminUsersError::InvalidRequest);
        }
        let password_hash = hash_password_blocking(new_password).await?;
        let mut transaction = self.pool.begin().await.map_err(AdminUsersError::internal)?;
        let target = repository::find_admin_user_for_update(&mut transaction, target_id)
            .await
            .map_err(AdminUsersError::internal)?
            .ok_or(AdminUsersError::NotFound)?;
        if validation::is_built_in_admin(&target.username) {
            return Err(AdminUsersError::NotFound);
        }
        if !repository::update_password_hash(&mut transaction, target_id, &password_hash, true)
            .await
            .map_err(AdminUsersError::internal)?
        {
            return Err(AdminUsersError::NotFound);
        }
        repository::revoke_all_sessions(&mut transaction, target_id)
            .await
            .map_err(AdminUsersError::internal)?;
        let target_id_string = target_id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "admin_password_reset",
            target_type: "admin_user",
            target_id: Some(target_id_string),
            detail: json!({ "username": &target.username }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(AdminUsersError::internal)?;
        transaction
            .commit()
            .await
            .map_err(AdminUsersError::internal)?;
        Ok(())
    }

    pub async fn change_password(
        &self,
        admin: &AuthenticatedAdmin,
        current_password: String,
        new_password: String,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), AdminUsersError> {
        if !validation::password_change_is_valid(&current_password, &new_password) {
            return Err(AdminUsersError::InvalidRequest);
        }
        let current_valid =
            verify_password_blocking(current_password, admin.user.password_hash.clone()).await?;
        if !current_valid {
            return Err(AdminUsersError::InvalidRequest);
        }
        let password_policy = policy::load(&self.pool)
            .await
            .map_err(AdminUsersError::internal)?;
        if policy::password_reused(
            &self.pool,
            "admin",
            admin.user.id,
            new_password.clone(),
            password_policy.password_history_count,
        )
        .await
        .map_err(AdminUsersError::internal)?
        {
            return Err(AdminUsersError::PasswordReused);
        }
        let password_hash = hash_password_blocking(new_password).await?;
        let mut transaction = self.pool.begin().await.map_err(AdminUsersError::internal)?;
        if !repository::update_password_hash(&mut transaction, admin.user.id, &password_hash, false)
            .await
            .map_err(AdminUsersError::internal)?
        {
            return Err(AdminUsersError::NotFound);
        }
        repository::revoke_all_sessions(&mut transaction, admin.user.id)
            .await
            .map_err(AdminUsersError::internal)?;
        let target_id = admin.user.id.to_string();
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(admin.user.id),
            action: "admin_password_changed",
            target_type: "admin_user",
            target_id: Some(target_id),
            detail: json!({ "username": &admin.user.username }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(AdminUsersError::internal)?;
        transaction
            .commit()
            .await
            .map_err(AdminUsersError::internal)?;
        Ok(())
    }
}

async fn verify_password_blocking(
    password: String,
    encoded_hash: String,
) -> Result<bool, AdminUsersError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &encoded_hash))
        .await
        .map_err(AdminUsersError::internal)?
        .map_err(AdminUsersError::internal)
}

async fn hash_password_blocking(password: String) -> Result<String, AdminUsersError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(AdminUsersError::internal)?
        .map_err(AdminUsersError::internal)
}
