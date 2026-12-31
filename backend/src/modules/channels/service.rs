use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::channels::auth;
use crate::modules::channels::crypto::{self, KEY_BYTES};
use crate::modules::channels::dto::{
    ChannelListResponse, ChannelTestResponse, CreateChannelRequest, ListChannelsQuery,
    UpdateChannelRequest,
};
use crate::modules::channels::keys::{insert_key, NewChannelKey};
use crate::modules::channels::repository::{self, ChannelSummary, ChannelUpdate, NewChannel};
use crate::modules::channels::validation;
use crate::modules::common::{is_foreign_key_violation, DomainError};
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use std::time::{Duration, Instant};
use uuid::Uuid;

const DEFAULT_STATUS: &str = "active";
const DEFAULT_WEIGHT: i64 = 1;
const INITIAL_KEY_LABEL: &str = "default";
const CHANNEL_TEST_TIMEOUT: Duration = Duration::from_secs(5);

pub const TEST_STATUS_OK: &str = "ok";
pub const TEST_STATUS_AUTH_FAILED: &str = "auth_failed";
pub const TEST_STATUS_UNREACHABLE: &str = "unreachable";
pub const TEST_STATUS_NO_KEY: &str = "no_key";

fn classify_http_status(status: u16) -> &'static str {
    if matches!(status, 401 | 403) {
        TEST_STATUS_AUTH_FAILED
    } else {
        TEST_STATUS_OK
    }
}

fn apply_test_auth(
    mut builder: reqwest::RequestBuilder,
    auth: &auth::AuthConfig,
    secret: Option<&str>,
) -> reqwest::RequestBuilder {
    if matches!(
        auth.auth_type.as_str(),
        auth::AUTH_TYPE_BEARER | auth::AUTH_TYPE_API_KEY_HEADER
    ) {
        if let Some(secret) = secret {
            let header = auth.auth_header_name.trim();
            let name = if header.is_empty() {
                auth::DEFAULT_BEARER_HEADER
            } else {
                header
            };
            let prefix = if auth.auth_type == auth::AUTH_TYPE_BEARER
                && header.is_empty()
                && auth.auth_value_prefix.is_empty()
            {
                auth::DEFAULT_BEARER_PREFIX
            } else {
                auth.auth_value_prefix.as_str()
            };
            builder = builder.header(name, format!("{prefix}{secret}"));
        }
    }
    for pair in &auth.extra_headers {
        builder = builder.header(pair.name.trim(), pair.value.as_str());
    }
    builder
}

fn models_list_url(base_url: &str) -> Result<String, String> {
    let mut url = reqwest::Url::parse(base_url.trim()).map_err(|_| "无效的 Base URL".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Base URL 必须以 http:// 或 https:// 开头".to_owned());
    }
    let path = url.path().trim_end_matches('/');
    let next_path = if path.is_empty() {
        "/models".to_owned()
    } else {
        format!("{path}/models")
    };
    url.set_path(&next_path);
    url.set_fragment(None);
    Ok(url.to_string())
}

fn elapsed_millis(started: Instant) -> i64 {
    i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX)
}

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
            keyword.as_deref(),
            query.status.as_deref(),
        )
        .await
        .map_err(DomainError::internal)?;
        let items = repository::list_channels(
            &mut transaction,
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
        let Some(channel) = repository::find_channel(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
        else {
            return Err(DomainError::NotFound);
        };
        let Some(ciphertext) = repository::find_active_channel_key_secret(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
        else {
            return Ok(ChannelTestResponse {
                channel_id: id,
                status: TEST_STATUS_NO_KEY,
                http_status: None,
                latency_ms: 0,
                message: "渠道无可用密钥".to_owned(),
            });
        };
        drop(connection);

        let secret = if channel.auth_config.auth_type == auth::AUTH_TYPE_SERVICE_ACCOUNT {
            None
        } else {
            match crypto::decrypt_secret(&self.key, &ciphertext) {
                Ok(secret) => Some(secret),
                Err(_) => {
                    return Ok(ChannelTestResponse {
                        channel_id: id,
                        status: TEST_STATUS_AUTH_FAILED,
                        http_status: None,
                        latency_ms: 0,
                        message: "渠道密钥解密失败".to_owned(),
                    });
                }
            }
        };
        let models_url = match models_list_url(&channel.base_url) {
            Ok(url) => url,
            Err(message) => {
                return Ok(ChannelTestResponse {
                    channel_id: id,
                    status: TEST_STATUS_UNREACHABLE,
                    http_status: None,
                    latency_ms: 0,
                    message,
                });
            }
        };
        let client = match reqwest::Client::builder()
            .timeout(CHANNEL_TEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::limited(1))
            .build()
        {
            Ok(client) => client,
            Err(_) => {
                return Ok(ChannelTestResponse {
                    channel_id: id,
                    status: TEST_STATUS_UNREACHABLE,
                    http_status: None,
                    latency_ms: 0,
                    message: "无法初始化 HTTP 客户端".to_owned(),
                });
            }
        };
        let started = Instant::now();
        let request = apply_test_auth(
            client.get(&models_url),
            &channel.auth_config,
            secret.as_deref(),
        );
        match request.send().await {
            Ok(response) => {
                let latency_ms = elapsed_millis(started);
                let http_status = response.status().as_u16();
                let status = classify_http_status(http_status);
                let mut message = if status == TEST_STATUS_AUTH_FAILED {
                    format!("HTTP {http_status} 认证失败")
                } else {
                    format!("HTTP {http_status} 上游 models 接口可达")
                };
                if channel.auth_config.auth_type == auth::AUTH_TYPE_SERVICE_ACCOUNT {
                    message.push_str("；service_account 仅验证网络可达，需通过模型请求验证认证");
                }
                Ok(ChannelTestResponse {
                    channel_id: id,
                    status,
                    http_status: Some(http_status),
                    latency_ms,
                    message,
                })
            }
            Err(error) => {
                let latency_ms = elapsed_millis(started);
                let message = if error.is_timeout() {
                    format!("请求超时（{}s）", CHANNEL_TEST_TIMEOUT.as_secs())
                } else {
                    format!("网络不可达：{error}")
                };
                Ok(ChannelTestResponse {
                    channel_id: id,
                    status: TEST_STATUS_UNREACHABLE,
                    http_status: None,
                    latency_ms,
                    message,
                })
            }
        }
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
        let cost_discount_bp = request
            .cost_discount_bp
            .unwrap_or(validation::DEFAULT_DISCOUNT_BP);
        if !validation::discount_bp_is_valid(cost_discount_bp) {
            return Err(DomainError::InvalidRequest);
        }
        let remark = request.remark.unwrap_or_default();
        if !validation::remark_is_valid(&remark) {
            return Err(DomainError::InvalidRequest);
        }
        let protocol_base_urls = request.protocol_base_urls.unwrap_or_else(|| json!({}));
        if !validation::protocol_base_urls_is_valid(&protocol_base_urls) {
            return Err(DomainError::InvalidRequest);
        }
        let auth_config = request
            .auth_config
            .as_ref()
            .map(auth::validate)
            .transpose()
            .map_err(|_| DomainError::InvalidRequest)?
            .unwrap_or_default();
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
        let channel_id = repository::insert_channel(
            &mut transaction,
            &NewChannel {
                name: &request.name,
                base_url: &request.base_url,
                protocol_base_urls: &protocol_base_urls,
                weight: weight as i32,
                cost_discount_bp: cost_discount_bp as i32,
                status: &status,
                remark: &remark,
                auth: &auth_config,
            },
        )
        .await
        .map_err(DomainError::internal)?;
        let initial_key = match initial_key {
            Some((ciphertext, last4)) => Some(
                insert_key(
                    &mut transaction,
                    &NewChannelKey {
                        channel_id,
                        label: INITIAL_KEY_LABEL,
                        secret_ciphertext: &ciphertext,
                        secret_last4: &last4,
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
                "name": &created.name,
                "base_url": &created.base_url,
                "protocol_base_urls": &created.protocol_base_urls,
                "status": &created.status,
                "cost_discount_bp": created.cost_discount_bp,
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
        if let Some(cost_discount_bp) = request.cost_discount_bp {
            if !validation::discount_bp_is_valid(cost_discount_bp) {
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
        if let Some(protocol_base_urls) = &request.protocol_base_urls {
            if !validation::protocol_base_urls_is_valid(protocol_base_urls) {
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
        repository::update_channel(
            &mut transaction,
            target_id,
            &ChannelUpdate {
                name: request.name.as_deref(),
                base_url: request.base_url.as_deref(),
                protocol_base_urls: request.protocol_base_urls.as_ref(),
                weight: request.weight.map(|value| value as i32),
                cost_discount_bp: request.cost_discount_bp.map(|value| value as i32),
                status: request.status.as_deref(),
                remark: request.remark.as_deref(),
                auth: auth_config.as_ref(),
            },
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_channel(&mut transaction, target_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.name.is_some() {
            changed_fields.push("name");
        }
        if request.base_url.is_some() {
            changed_fields.push("base_url");
        }
        if request.protocol_base_urls.is_some() {
            changed_fields.push("protocol_base_urls");
        }
        if request.weight.is_some() {
            changed_fields.push("weight");
        }
        if request.cost_discount_bp.is_some() {
            changed_fields.push("cost_discount_bp");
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
                "name": &updated.name,
                "base_url": &updated.base_url,
                "protocol_base_urls": &updated.protocol_base_urls,
                "status": &updated.status,
                "cost_discount_bp": updated.cost_discount_bp,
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
                "name": &current.name,
                "base_url": &current.base_url,
                "protocol_base_urls": &current.protocol_base_urls,
                "cost_discount_bp": current.cost_discount_bp,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_status_classification_matches_contract() {
        assert_eq!(classify_http_status(200), TEST_STATUS_OK);
        assert_eq!(classify_http_status(204), TEST_STATUS_OK);
        assert_eq!(classify_http_status(301), TEST_STATUS_OK);
        assert_eq!(classify_http_status(400), TEST_STATUS_OK);
        assert_eq!(classify_http_status(404), TEST_STATUS_OK);
        assert_eq!(classify_http_status(429), TEST_STATUS_OK);
        assert_eq!(classify_http_status(401), TEST_STATUS_AUTH_FAILED);
        assert_eq!(classify_http_status(403), TEST_STATUS_AUTH_FAILED);
    }

    #[test]
    fn models_list_url_appends_to_existing_base_path() {
        assert_eq!(
            models_list_url("https://api.deepseek.com").expect("root base"),
            "https://api.deepseek.com/models"
        );
        assert_eq!(
            models_list_url("https://api.example.com/v1/").expect("versioned base"),
            "https://api.example.com/v1/models"
        );
        assert_eq!(
            models_list_url("https://open-gateway.anspire.cn/v6").expect("gateway base"),
            "https://open-gateway.anspire.cn/v6/models"
        );
        assert!(models_list_url("ftp://api.example.com").is_err());
    }
}
