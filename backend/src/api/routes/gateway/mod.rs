use crate::state::AppState;
use axum::routing::{get, post};
use axum::Router;

mod auth;
mod heartbeat;
mod snapshot;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/snapshot", get(snapshot::get_snapshot))
        .route("/nodes/heartbeat", post(heartbeat::heartbeat))
}
