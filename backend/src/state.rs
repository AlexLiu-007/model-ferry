use crate::modules::auth::credential::{CredentialError, CredentialKeys};
use mf_config::Config;
use mf_store::DbPools;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db: DbPools,
    pub config: Arc<Config>,
    pub credentials: Arc<CredentialKeys>,
}

impl AppState {
    pub fn new(db: DbPools, config: Config) -> Result<Self, CredentialError> {
        let credentials = Arc::new(CredentialKeys::from_config(&config)?);
        Ok(Self {
            db,
            config: Arc::new(config),
            credentials,
        })
    }
}
