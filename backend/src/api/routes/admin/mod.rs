pub mod auth;

use crate::state::AppState;
use axum::Router;

pub use auth::AdminAuth;

pub fn router() -> Router<AppState> {
    Router::new().nest("/auth", auth::router())
}
