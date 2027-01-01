use crate::api::middleware::rate_limit::RateLimiter;
use crate::state::AppState;
use axum::Router;
use std::sync::Arc;
use std::time::Duration;

pub mod auth;
pub mod keys;
pub mod models;
pub mod recharge;
pub mod tenant;
pub mod usage;
pub mod wallet;

const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
const REGISTRATION_RATE_LIMIT: usize = 30;
const EMAIL_CODE_RATE_LIMIT: usize = 10;
const LOGIN_RATE_LIMIT: usize = 10;

pub fn router() -> Router<AppState> {
    let registration_limiter =
        Arc::new(RateLimiter::new(REGISTRATION_RATE_LIMIT, RATE_LIMIT_WINDOW));
    let email_code_limiter = Arc::new(RateLimiter::new(EMAIL_CODE_RATE_LIMIT, RATE_LIMIT_WINDOW));
    let login_limiter = Arc::new(RateLimiter::new(LOGIN_RATE_LIMIT, RATE_LIMIT_WINDOW));
    Router::new()
        .nest(
            "/auth",
            auth::router(registration_limiter, email_code_limiter, login_limiter),
        )
        .nest(
            "/notifications",
            crate::modules::notifications::portal_notification_router(),
        )
        .nest("/keys", keys::router())
        .nest("/models", models::router())
        .nest("/recharge-orders", recharge::router())
        .nest("/tenant", tenant::router())
        .nest("/usage", usage::router())
        .nest("/wallet", wallet::router())
}
