use mf_config::Config;
use mf_store::DbPools;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db: DbPools,
    pub config: Arc<Config>,
}

impl AppState {
    pub fn new(db: DbPools, config: Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
        }
    }
}
