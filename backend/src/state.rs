use crate::api::middleware::request_id::RequestIdAllocator;
use crate::modules::auth::credential::{CredentialError, CredentialKeys};
use crate::modules::channels::crypto;
use crate::modules::gateway::dto::NodeHeartbeatRecord;
use mf_config::Config;
use mf_store::DbPools;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppState {
    pub db: DbPools,
    pub config: Arc<Config>,
    pub credentials: Arc<CredentialKeys>,
    pub channel_key: Arc<[u8; crypto::KEY_BYTES]>,
    /// 虚拟 Key 明文密文专用密钥（由 JWT_SECRET 域分离派生）。
    pub virtual_key_key: Arc<[u8; crypto::KEY_BYTES]>,
    /// `GATEWAY_INTERNAL_TOKEN`（未配置/空白时为 None，内部网关端点返回 503）。
    pub gateway_internal_token: Option<Arc<str>>,
    /// 内部网关节点心跳最新记录（node_id -> 记录），仅内存保存。
    pub gateway_nodes: Arc<Mutex<HashMap<String, NodeHeartbeatRecord>>>,
    pub request_ids: Arc<RequestIdAllocator>,
}

impl AppState {
    pub fn new(db: DbPools, config: Config) -> Result<Self, CredentialError> {
        let credentials = Arc::new(CredentialKeys::from_config(&config)?);
        let channel_key = Arc::new(
            crypto::channel_key_from_config(&config)
                .map_err(|error| CredentialError::Internal(Box::new(error)))?,
        );
        let virtual_key_key = Arc::new(crypto::virtual_key_key_from_config(&config));
        let gateway_internal_token = std::env::var("GATEWAY_INTERNAL_TOKEN")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(Arc::<str>::from);
        Ok(Self {
            db,
            config: Arc::new(config),
            credentials,
            channel_key,
            virtual_key_key,
            gateway_internal_token,
            gateway_nodes: Arc::new(Mutex::new(HashMap::new())),
            request_ids: Arc::new(RequestIdAllocator::from_env()),
        })
    }

    /// 测试/定制场景覆盖内部网关 token（None 或空白等价于未配置）。
    pub fn with_gateway_internal_token(mut self, token: Option<String>) -> Self {
        self.gateway_internal_token = token
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .map(Arc::<str>::from);
        self
    }
}
