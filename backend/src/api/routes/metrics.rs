//! 管理端内部 Prometheus 指标：PostgreSQL 连接池/连接数与请求 ID Redis 容量。

use crate::state::AppState;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::fmt::Write as _;
use std::time::Duration;

const METRICS_QUERY_TIMEOUT: Duration = Duration::from_secs(2);

fn constant_time_eq(expected: &str, provided: &str) -> bool {
    let expected = expected.as_bytes();
    let provided = provided.as_bytes();
    if expected.len() != provided.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in expected.iter().zip(provided) {
        diff |= left ^ right;
    }
    diff == 0
}

fn authorized(expected: &str, headers: &HeaderMap) -> bool {
    if let Some(provided) = headers
        .get("x-metrics-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if constant_time_eq(expected, provided) {
            return true;
        }
    }
    if let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
    {
        if let Some((scheme, token)) = raw.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") && constant_time_eq(expected, token.trim()) {
                return true;
            }
        }
    }
    false
}

fn metrics_token() -> Option<String> {
    std::env::var("METRICS_TOKEN")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

pub async fn metrics(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(expected) = metrics_token() {
        if !authorized(&expected, &headers) {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                "metrics token required",
            )
                .into_response();
        }
    }

    let mut out = String::new();
    let writer = state.db.writer();
    let _ = writeln!(
        out,
        "# HELP mf_api_db_pool_connections Current PostgreSQL pool connections"
    );
    let _ = writeln!(out, "# TYPE mf_api_db_pool_connections gauge");
    let _ = writeln!(
        out,
        "mf_api_db_pool_connections{{pool=\"writer\",state=\"size\"}} {}",
        writer.size()
    );
    let _ = writeln!(
        out,
        "mf_api_db_pool_connections{{pool=\"writer\",state=\"idle\"}} {}",
        writer.num_idle()
    );

    let db_query = tokio::time::timeout(METRICS_QUERY_TIMEOUT, async {
        let max_connections: String =
            sqlx::query_scalar("SELECT current_setting('max_connections')")
                .fetch_one(writer)
                .await?;
        let states: Vec<(String, i64)> = sqlx::query_as(
            "SELECT COALESCE(state, 'unknown'), count(*)::bigint \
             FROM pg_stat_activity WHERE datname = current_database() \
             GROUP BY COALESCE(state, 'unknown')",
        )
        .fetch_all(writer)
        .await?;
        Ok::<(String, Vec<(String, i64)>), sqlx::Error>((max_connections, states))
    })
    .await;

    let _ = writeln!(
        out,
        "# HELP mf_api_db_up PostgreSQL dependency availability"
    );
    let _ = writeln!(out, "# TYPE mf_api_db_up gauge");
    let _ = writeln!(
        out,
        "# HELP mf_api_db_max_connections PostgreSQL max_connections"
    );
    let _ = writeln!(out, "# TYPE mf_api_db_max_connections gauge");
    let _ = writeln!(
        out,
        "# HELP mf_api_db_server_connections PostgreSQL server connections by state"
    );
    let _ = writeln!(out, "# TYPE mf_api_db_server_connections gauge");
    match db_query {
        Ok(Ok((max_connections, states))) => {
            let _ = writeln!(out, "mf_api_db_up 1");
            let _ = writeln!(
                out,
                "mf_api_db_max_connections {}",
                max_connections.trim().parse::<i64>().unwrap_or(0)
            );
            for (db_state, count) in states {
                let label = db_state.replace('"', "");
                let _ = writeln!(
                    out,
                    "mf_api_db_server_connections{{state=\"{label}\"}} {count}"
                );
            }
        }
        _ => {
            let _ = writeln!(out, "mf_api_db_up 0");
            tracing::warn!("mf-api metrics database query failed or timed out");
        }
    }

    let margin_query = tokio::time::timeout(METRICS_QUERY_TIMEOUT, async {
        let rows: Vec<(serde_json::Value, serde_json::Value)> = sqlx::query_as(
            "SELECT prices, cost_prices FROM model_price_items WHERE cost_mode = 'computed'",
        )
        .fetch_all(writer)
        .await?;
        let mut count = 0i64;
        for (prices, costs) in rows {
            let (Some(prices), Some(costs)) = (prices.as_object(), costs.as_object()) else {
                continue;
            };
            for (level, price) in prices {
                let Some(price) = price.as_i64() else {
                    continue;
                };
                if let Some(cost) = costs.get(level).and_then(serde_json::Value::as_i64) {
                    if cost > price {
                        count += 1;
                    }
                }
            }
        }
        Ok::<i64, sqlx::Error>(count)
    })
    .await;
    let _ = writeln!(
        out,
        "# HELP mf_api_negative_margin_price_items Computed price levels whose cost exceeds sale price"
    );
    let _ = writeln!(out, "# TYPE mf_api_negative_margin_price_items gauge");
    let _ = writeln!(
        out,
        "mf_api_negative_margin_price_items {}",
        match margin_query {
            Ok(Ok(count)) => count,
            _ => 0,
        }
    );

    let snapshot = state.request_ids.metrics_snapshot().await;
    let _ = writeln!(
        out,
        "# HELP mf_api_request_id_redis_up Request ID Redis availability"
    );
    let _ = writeln!(out, "# TYPE mf_api_request_id_redis_up gauge");
    let _ = writeln!(
        out,
        "mf_api_request_id_redis_up {}",
        u8::from(snapshot.redis_up)
    );
    let _ = writeln!(
        out,
        "# HELP mf_api_request_id_keys_total Redis current database key count"
    );
    let _ = writeln!(out, "# TYPE mf_api_request_id_keys_total gauge");
    let _ = writeln!(out, "mf_api_request_id_keys_total {}", snapshot.db_keys);
    let _ = writeln!(
        out,
        "# HELP mf_api_request_id_used_memory_bytes Redis used_memory"
    );
    let _ = writeln!(out, "# TYPE mf_api_request_id_used_memory_bytes gauge");
    let _ = writeln!(
        out,
        "mf_api_request_id_used_memory_bytes {}",
        snapshot.used_memory_bytes
    );
    let _ = writeln!(
        out,
        "# HELP mf_api_request_id_key_alert_threshold Configured Redis key alert threshold"
    );
    let _ = writeln!(out, "# TYPE mf_api_request_id_key_alert_threshold gauge");
    let _ = writeln!(
        out,
        "mf_api_request_id_key_alert_threshold {}",
        snapshot.alert_threshold
    );
    let _ = writeln!(
        out,
        "# HELP mf_api_request_id_capacity_exceeded Whether Redis key count exceeds threshold"
    );
    let _ = writeln!(out, "# TYPE mf_api_request_id_capacity_exceeded gauge");
    let _ = writeln!(
        out,
        "mf_api_request_id_capacity_exceeded {}",
        u8::from(snapshot.capacity_exceeded)
    );

    let mut response = Response::new(axum::body::Body::from(out));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}
