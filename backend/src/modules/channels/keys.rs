use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::channels::crypto::{self, KEY_BYTES};
use crate::modules::channels::dto::{
    ChannelKeyListResponse, CreateChannelKeyRequest, ListChannelKeysQuery, UpdateChannelKeyRequest,
};
use crate::modules::channels::repository;
use crate::modules::channels::validation;
use crate::modules::common::{is_unique_violation, DomainError};
use crate::state::AppState;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::{FromRow, PgConnection, PgPool};
use std::net::IpAddr;
use uuid::Uuid;

const DEFAULT_PRIORITY_GROUP: &str = "primary";
const DEFAULT_STATUS: &str = "active";
const DEFAULT_WEIGHT: i64 = 1;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct ChannelKeySummary {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub label: String,
    pub secret_last4: String,
    pub priority_group: String,
    pub weight: i32,
    pub status: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewChannelKey<'a> {
    pub channel_id: Uuid,
    pub label: &'a str,
    pub secret_ciphertext: &'a str,
    pub secret_last4: &'a str,
    pub priority_group: &'a str,
    pub weight: i32,
    pub status: &'a str,
    pub expires_at: Option<DateTime<Utc>>,
}

pub struct ChannelKeyUpdate<'a> {
    pub label: Option<&'a str>,
    pub secret_ciphertext: Option<&'a str>,
    pub secret_last4: Option<&'a str>,
    pub priority_group: Option<&'a str>,
    pub weight: Option<i32>,
    pub status: Option<&'a str>,
    pub expires_at: Option<Option<DateTime<Utc>>>,
}

const SUMMARY_COLUMNS: &str =
    "id, channel_id, label, secret_last4, priority_group, weight, status, \
     expires_at, created_at, updated_at";

pub async fn count_keys(
    connection: &mut PgConnection,
    channel_id: Uuid,
    status: Option<&str>,
    priority_group: Option<&str>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM channel_keys \
         WHERE channel_id = $1 \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR priority_group = $3)",
    )
    .bind(channel_id)
    .bind(status)
    .bind(priority_group)
    .fetch_one(connection)
    .await
}

pub async fn list_keys(
    connection: &mut PgConnection,
    channel_id: Uuid,
    status: Option<&str>,
    priority_group: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ChannelKeySummary>, sqlx::Error> {
    let query = format!(
        "SELECT {SUMMARY_COLUMNS} FROM channel_keys \
         WHERE channel_id = $1 \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR priority_group = $3) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $4 OFFSET $5"
    );
    sqlx::query_as::<_, ChannelKeySummary>(&query)
        .bind(channel_id)
        .bind(status)
        .bind(priority_group)
        .bind(limit)
        .bind(offset)
        .fetch_all(connection)
        .await
}

pub async fn find_key(
    connection: &mut PgConnection,
    channel_id: Uuid,
    key_id: Uuid,
) -> Result<Option<ChannelKeySummary>, sqlx::Error> {
    let query =
        format!("SELECT {SUMMARY_COLUMNS} FROM channel_keys WHERE channel_id = $1 AND id = $2");
    sqlx::query_as::<_, ChannelKeySummary>(&query)
        .bind(channel_id)
        .bind(key_id)
        .fetch_optional(connection)
        .await
}

pub async fn lock_key(
    connection: &mut PgConnection,
    channel_id: Uuid,
    key_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM channel_keys WHERE channel_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(channel_id)
    .bind(key_id)
    .fetch_optional(connection)
    .await
    .map(|row| row.is_some())
}

pub async fn label_exists_for_other_key(
    connection: &mut PgConnection,
    channel_id: Uuid,
    label: &str,
    exclude_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM channel_keys \
         WHERE channel_id = $1 AND lower(label) = lower($2) \
           AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(channel_id)
    .bind(label)
    .bind(exclude_id)
    .fetch_one(connection)
    .await
}

pub async fn insert_key(
    connection: &mut PgConnection,
    key: &NewChannelKey<'_>,
) -> Result<ChannelKeySummary, sqlx::Error> {
    let query = format!(
        "INSERT INTO channel_keys \
         (channel_id, label, secret_ciphertext, secret_last4, priority_group, weight, status, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING {SUMMARY_COLUMNS}"
    );
    sqlx::query_as::<_, ChannelKeySummary>(&query)
        .bind(key.channel_id)
        .bind(key.label)
        .bind(key.secret_ciphertext)
        .bind(key.secret_last4)
        .bind(key.priority_group)
        .bind(key.weight)
        .bind(key.status)
        .bind(key.expires_at)
        .fetch_one(connection)
        .await
}

pub async fn update_key(
    connection: &mut PgConnection,
    channel_id: Uuid,
    key_id: Uuid,
    update: &ChannelKeyUpdate<'_>,
) -> Result<(), sqlx::Error> {
    let has_expires_at = update.expires_at.is_some();
    let expires_at = update.expires_at.flatten();
    sqlx::query(
        "UPDATE channel_keys SET \
            label = COALESCE($3, label), \
            secret_ciphertext = COALESCE($4, secret_ciphertext), \
            secret_last4 = COALESCE($5, secret_last4), \
            priority_group = COALESCE($6, priority_group), \
            weight = COALESCE($7, weight), \
            status = COALESCE($8, status), \
            expires_at = CASE WHEN $9 THEN $10::timestamptz ELSE expires_at END, \
            updated_at = now() \
         WHERE channel_id = $1 AND id = $2",
    )
    .bind(channel_id)
    .bind(key_id)
    .bind(update.label)
    .bind(update.secret_ciphertext)
    .bind(update.secret_last4)
    .bind(update.priority_group)
    .bind(update.weight)
    .bind(update.status)
    .bind(has_expires_at)
    .bind(expires_at)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn delete_key(
    connection: &mut PgConnection,
    channel_id: Uuid,
    key_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM channel_keys WHERE channel_id = $1 AND id = $2")
        .bind(channel_id)
        .bind(key_id)
        .execute(connection)
        .await?;
    Ok(result.rows_affected() == 1)
}

pub struct ChannelKeysService {
    pool: PgPool,
    key: [u8; KEY_BYTES],
}

impl ChannelKeysService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
            key: *state.channel_key,
        }
    }

    pub async fn list(
        &self,
        channel_id: Uuid,
        query: ListChannelKeysQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ChannelKeyListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(status) = query.status.as_deref() {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(priority_group) = query.priority_group.as_deref() {
            if !validation::priority_group_is_valid(priority_group) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::channel_exists(&mut transaction, channel_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let total = count_keys(
            &mut transaction,
            channel_id,
            query.status.as_deref(),
            query.priority_group.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = list_keys(
            &mut transaction,
            channel_id,
            query.status.as_deref(),
            query.priority_group.as_deref(),
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ChannelKeyListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        channel_id: Uuid,
        request: CreateChannelKeyRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ChannelKeySummary, DomainError> {
        if !validation::label_is_valid(&request.label)
            || !validation::secret_is_valid(&request.secret)
        {
            return Err(DomainError::InvalidRequest);
        }
        let priority_group = request
            .priority_group
            .as_deref()
            .unwrap_or(DEFAULT_PRIORITY_GROUP)
            .to_owned();
        if !validation::priority_group_is_valid(&priority_group) {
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
        let secret = request.secret.trim();
        let ciphertext =
            crypto::encrypt_secret(&self.key, secret).map_err(DomainError::internal)?;
        let last4 = crypto::secret_last4(secret);
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_channel(&mut transaction, channel_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        if label_exists_for_other_key(&mut transaction, channel_id, &request.label, None)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let created = match insert_key(
            &mut transaction,
            &NewChannelKey {
                channel_id,
                label: &request.label,
                secret_ciphertext: &ciphertext,
                secret_last4: &last4,
                priority_group: &priority_group,
                weight: weight as i32,
                status: &status,
                expires_at: request.expires_at,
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
            action: "channel_key_created",
            target_type: "channel_key",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "channel_id": created.channel_id,
                "label": &created.label,
                "secret_last4": &created.secret_last4,
                "priority_group": &created.priority_group,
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
        channel_id: Uuid,
        key_id: Uuid,
        request: UpdateChannelKeyRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ChannelKeySummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(label) = &request.label {
            if !validation::label_is_valid(label) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(secret) = &request.secret {
            if !validation::secret_is_valid(secret) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(priority_group) = &request.priority_group {
            if !validation::priority_group_is_valid(priority_group) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(status) = &request.status {
            if !validation::status_is_valid(status) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(weight) = request.weight {
            if !validation::weight_is_valid(weight) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let secret = request
            .secret
            .as_deref()
            .map(str::trim)
            .map(|value| -> Result<String, DomainError> {
                crypto::encrypt_secret(&self.key, value).map_err(DomainError::internal)
            })
            .transpose()?;
        let last4 = request
            .secret
            .as_deref()
            .map(|value| crypto::secret_last4(value.trim()));
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !lock_key(&mut transaction, channel_id, key_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        if let Some(label) = &request.label {
            if label_exists_for_other_key(&mut transaction, channel_id, label, Some(key_id))
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::Conflict);
            }
        }
        let update = ChannelKeyUpdate {
            label: request.label.as_deref(),
            secret_ciphertext: secret.as_deref(),
            secret_last4: last4.as_deref(),
            priority_group: request.priority_group.as_deref(),
            weight: request.weight.map(|value| value as i32),
            status: request.status.as_deref(),
            expires_at: request.expires_at,
        };
        match update_key(&mut transaction, channel_id, key_id, &update).await {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        }
        let updated = find_key(&mut transaction, channel_id, key_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.label.is_some() {
            changed_fields.push("label");
        }
        if request.secret.is_some() {
            changed_fields.push("secret");
        }
        if request.priority_group.is_some() {
            changed_fields.push("priority_group");
        }
        if request.weight.is_some() {
            changed_fields.push("weight");
        }
        if request.status.is_some() {
            changed_fields.push("status");
        }
        if request.expires_at.is_some() {
            changed_fields.push("expires_at");
        }
        let mut detail = json!({
            "channel_id": updated.channel_id,
            "label": &updated.label,
            "status": &updated.status,
            "priority_group": &updated.priority_group,
            "secret_last4": &updated.secret_last4,
            "changed_fields": changed_fields,
        });
        if request.secret.is_some() {
            detail["secret_rotated"] = json!(true);
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "channel_key_updated",
            target_type: "channel_key",
            target_id: Some(updated.id.to_string()),
            detail,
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
        channel_id: Uuid,
        key_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !lock_key(&mut transaction, channel_id, key_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let key = find_key(&mut transaction, channel_id, key_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        delete_key(&mut transaction, channel_id, key_id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "channel_key_deleted",
            target_type: "channel_key",
            target_id: Some(key.id.to_string()),
            detail: json!({
                "channel_id": key.channel_id,
                "label": &key.label,
                "secret_last4": &key.secret_last4,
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
