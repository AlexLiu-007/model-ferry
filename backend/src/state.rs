use crate::modules::auth::credential::{CredentialError, CredentialKeys};
use crate::modules::channels::crypto;
use mf_config::Config;
use mf_store::DbPools;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db: DbPools,
    pub config: Arc<Config>,
    pub credentials: Arc<CredentialKeys>,
    pub channel_key: Arc<[u8; crypto::KEY_BYTES]>,
}

impl AppState {
    pub fn new(db: DbPools, config: Config) -> Result<Self, CredentialError> {
        let credentials = Arc::new(CredentialKeys::from_config(&config)?);
        let channel_key = Arc::new(
            crypto::channel_key_from_config(&config)
                .map_err(|error| CredentialError::Internal(Box::new(error)))?,
        );
        Ok(Self {
            db,
            config: Arc::new(config),
            credentials,
            channel_key,
        })
    }
}
