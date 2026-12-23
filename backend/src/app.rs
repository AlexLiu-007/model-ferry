use crate::request_id::request_id_middleware;
use crate::routes::{livez, method_not_allowed, not_found, readyz};
use axum::middleware;
use axum::routing::get;
use axum::Router;
use mf_store::DbPools;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub(crate) pools: Arc<DbPools>,
}

impl AppState {
    pub fn new(pools: DbPools) -> Self {
        Self {
            pools: Arc::new(pools),
        }
    }
}

pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/livez", get(livez))
        .route("/readyz", get(readyz))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn(request_id_middleware))
        .with_state(state)
}
