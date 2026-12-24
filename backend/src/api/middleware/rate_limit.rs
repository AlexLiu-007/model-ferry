use crate::api::error::ApiError;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

const MAX_TRACKED_CLIENTS: usize = 65_536;

type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

pub struct RateLimiter {
    limit: usize,
    window: Duration,
    clock: Clock,
    buckets: Mutex<HashMap<Option<IpAddr>, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(limit: usize, window: Duration) -> Self {
        Self::with_clock(limit, window, Arc::new(Instant::now))
    }

    pub fn with_clock(limit: usize, window: Duration, clock: Clock) -> Self {
        Self {
            limit,
            window,
            clock,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, client: Option<IpAddr>) -> bool {
        let now = (self.clock)();
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !buckets.contains_key(&client) && buckets.len() >= MAX_TRACKED_CLIENTS {
            buckets.retain(|_, entries| {
                entries
                    .back()
                    .is_some_and(|latest| now.saturating_duration_since(*latest) < self.window)
            });
            if buckets.len() >= MAX_TRACKED_CLIENTS {
                return false;
            }
        }
        let entries = buckets.entry(client).or_default();
        while entries
            .front()
            .is_some_and(|oldest| now.saturating_duration_since(*oldest) >= self.window)
        {
            entries.pop_front();
        }
        if entries.len() >= self.limit {
            return false;
        }
        entries.push_back(now);
        true
    }
}

pub async fn rate_limit_middleware(
    State(limiter): State<Arc<RateLimiter>>,
    request: Request,
    next: Next,
) -> Response {
    let client = request
        .extensions()
        .get::<ClientIp>()
        .and_then(|client_ip| client_ip.0);
    if limiter.allow(client) {
        return next.run(request).await;
    }
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map(|request_id| request_id.0.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    ApiError::too_many_requests().into_response(&request_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(raw: &str) -> Option<IpAddr> {
        Some(raw.parse().expect("ip address"))
    }

    #[test]
    fn sliding_window_limits_each_client_and_recovers() {
        let now = Arc::new(Mutex::new(Instant::now()));
        let clock: Clock = {
            let now = Arc::clone(&now);
            Arc::new(move || *now.lock().expect("clock lock"))
        };
        let limiter = RateLimiter::with_clock(3, Duration::from_secs(60), clock);
        let client_a = ip("203.0.113.1");
        let client_b = ip("203.0.113.2");

        assert!(limiter.allow(client_a));
        assert!(limiter.allow(client_a));
        assert!(limiter.allow(client_a));
        assert!(!limiter.allow(client_a));
        assert!(limiter.allow(client_b));
        assert!(limiter.allow(None));

        {
            let mut guard = now.lock().expect("clock lock");
            *guard += Duration::from_secs(59);
        }
        assert!(!limiter.allow(client_a));

        {
            let mut guard = now.lock().expect("clock lock");
            *guard += Duration::from_secs(1);
        }
        assert!(limiter.allow(client_a));
        assert!(limiter.allow(client_a));
        assert!(limiter.allow(client_a));
        assert!(!limiter.allow(client_a));
    }
}
