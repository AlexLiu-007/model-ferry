use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::channels::auth;
use crate::modules::channels::crypto::{self, KEY_BYTES};
use crate::modules::channels::dto::{
    ChannelListResponse, ChannelTestResponse, CreateChannelRequest, ListChannelsQuery,
    UpdateChannelRequest, CHANNEL_TEST_MESSAGE,
};
use crate::modules::channels::keys::{insert_key, NewChannelKey};
use crate::modules::channels::repository::{self, ChannelSummary, ChannelUpdate, NewChannel};
use crate::modules::channels::validation;
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";
const DEFAULT_WEIGHT: i64 = 1;
const INITIAL_KEY_LABEL: &str = "default";
const INITIAL_KEY_PRIORITY_GROUP: &str = "primary";

pub struct ChannelsService {
    pool: PgPool,
    key: [u8; KEY_BYTES],
}

impl ChannelsService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            key: *state.channel_key,
        }
    }

    pub async fn list(
        &self,
        query: ListChannelsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ChannelListResponse, DomainError> {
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
        let total = repository::count_channels(
            &mut transaction,
            query.provider_id,
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_channels(
            &mut transaction,
            query.provider_id,
            keyword.as_deref(),
            query.status.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ChannelListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<ChannelSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_channel(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn test_channel(&self, id: Uuid) -> Result<ChannelTestResponse, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        if !repository::channel_exists(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        Ok(ChannelTestResponse {
            channel_id: id,
            status: "not_implemented",
            message: CHANNEL_TEST_MESSAGE,
        })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateChannelRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ChannelSummary, DomainError> {
        if !validation::name_is_valid(&request.name)
            || !validation::base_url_is_valid(&request.base_url)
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
        let weight = request.weight.unwrap_or(DEFAULT_WEIGHT);
        if !validation::weight_is_valid(weight) {
            return Err(DomainError::InvalidRequest);
        }
        let remark = request.remark.unwrap_or_default();
        if !validation::remark_is_valid(&remark) {
            return Err(DomainError::InvalidRequest);
        }
        let requested_auth = request
            .auth_config
            .as_ref()
            .map(auth::validate)
            .transpose()
            .map_err(|_| DomainError::InvalidRequest)?;
        let initial_key = match request.initial_secret.as_deref() {
            Some(secret) => {
                if !validation::secret_is_valid(secret) {
                    return Err(DomainError::InvalidRequest);
                }
                let secret = secret.trim();
                let ciphertext =
                    crypto::encrypt_secret(&self.key, secret).map_err(DomainError::internal)?;
                Some((ciphertext, crypto::secret_last4(secret)))
            }
            None => None,
        };
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::provider_exists(&mut transaction, request.provider_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        let auth_config = match requested_auth {
            Some(auth_config) => auth_config,
            None => repository::provider_auth(&mut transaction, request.provider_id)
                .await
                .map_err(DomainError::internal)?
                .ok_or(DomainError::InvalidRequest)?,
        };
        if repository::name_exists_for_other_channel(
            &mut transaction,
            request.provider_id,
            &request.name,
            None,
        )
        .await
        .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let channel_id = match repository::insert_channel(
            &mut transaction,
            &NewChannel {
                provider_id: request.provider_id,
                name: &request.name,
                base_url: &request.base_url,
                weight: weight as i32,
                status: &status,
                remark: &remark,
                auth: &auth_config,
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
        let initial_key = match initial_key {
            Some((ciphertext, last4)) => Some(
                insert_key(
                    &mut transaction,
                    &NewChannelKey {
                        channel_id,
                        label: INITIAL_KEY_LABEL,
                        secret_ciphertext: &ciphertext,
                        secret_last4: &last4,
                        priority_group: INITIAL_KEY_PRIORITY_GROUP,
                        weight: 1,
                        status: DEFAULT_STATUS,
                        expires_at: None,
                    },
                )
                .await
                .map_err(DomainError::internal)?,
            ),
            None => None,
        };
        let created = repository::find_channel(&mut transaction, channel_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "channel_created",
            target_type: "channel",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "provider_id": created.provider_id,
                "name": &created.name,
                "base_url": &created.base_url,
                "status": &created.status,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        if let Some(created_key) = &initial_key {
            let key_audit = AuditEntry {
                actor_type: "admin",
                actor_id: Some(actor_id),
                action: "channel_key_created",
                target_type: "channel_key",
                target_id: Some(created_key.id.to_string()),
                detail: json!({
                    "channel_id": created_key.channel_id,
                    "label": &created_key.label,
                    "secret_last4": &created_key.secret_last4,
                    "priority_group": &created_key.priority_group,
                }),
                request_id: Some(request_id),
                ip_address: client_ip,
            };
            insert_audit_on(&mut transaction, &key_audit)
                .await
                .map_err(DomainError::internal)?;
        }
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(created)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        target_id: Uuid,
        request: UpdateChannelRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ChannelSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(name) = &request.name {
            if !validation::name_is_valid(name) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(base_url) = &request.base_url {
            if !validation::base_url_is_valid(base_url) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(weight) = request.weight {
            if !validation::weight_is_valid(weight) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(remark) = &request.remark {
            if !validation::remark_is_valid(remark) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let auth_config = request
            .auth_config
            .as_ref()
            .map(auth::validate)
            .transpose()
            .map_err(|_| DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let effective_provider_id = request.provider_id.unwrap_or(current.provider_id);
        if effective_provider_id != current.provider_id
            && !repository::provider_exists(&mut transaction, effective_provider_id)
                .await
                .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        let effective_name = request.name.as_deref().unwrap_or(&current.name);
        if repository::name_exists_for_other_channel(
            &mut transaction,
            effective_provider_id,
            effective_name,
            Some(target_id),
        )
        .await
        .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        match repository::update_channel(
            &mut transaction,
            target_id,
            &ChannelUpdate {
                provider_id: request.provider_id,
                name: request.name.as_deref(),
                base_url: request.base_url.as_deref(),
                weight: request.weight.map(|value| value as i32),
                status: request.status.as_deref(),
                remark: request.remark.as_deref(),
                auth: auth_config.as_ref(),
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
        let updated = repository::find_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.provider_id.is_some() {
            changed_fields.push("provider_id");
        }
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.base_url.is_some() {
            changed_fields.push("base_url");
        }
        if request.weight.is_some() {
            changed_fields.push("weight");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        if request.remark.is_some() {
            changed_fields.push("remark");
        }
        if auth_config.is_some() {
            changed_fields.push("auth_config");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "channel_updated",
            target_type: "channel",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "provider_id": updated.provider_id,
                "name": &updated.name,
                "base_url": &updated.base_url,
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
        if !repository::lock_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if !validation::deletion_allowed(current.key_count) {
            return Err(DomainError::Conflict);
        }
        match repository::delete_channel(&mut transaction, target_id).await {
            Ok(_) => {}
            Err(error) if is_foreign_key_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "channel_deleted",
            target_type: "channel",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "provider_id": current.provider_id,
                "name": &current.name,
                "base_url": &current.base_url,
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
